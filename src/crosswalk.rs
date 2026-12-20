//! The crosswalk (key file): pseudonym → MRN and index date, and
//! appointment stand-in → appointment ID. It stays with the client and is
//! never sent to Preact.
//!
//! An appointment ID is replaced the same way: 128 random bits written as
//! `apt_` + 32 hex digits, the same appointment ID always getting the same
//! stand-in. Files written before appointment IDs (or with none) keep the
//! version 1 layout, a list of patients; with appointments the file is
//! version 2, `{"entries": [...], "appointments": [...]}`.
//!
//! A pseudonym is 128 bits from the operating system's CSPRNG, written as
//! `pid_` + 32 hex digits. It is not derived from the MRN or anything else
//! about the patient (45 CFR 164.514(c)): the only link between the two is
//! this file.
//!
//! On disk the file is JSON. Encrypted (the default) it holds an Argon2id
//! salt and parameters, a nonce and the AES-256-GCM ciphertext of the
//! entries; without a passphrase it holds the entries in the clear and must
//! be protected like the extract itself.

use std::collections::HashMap;

use aes_gcm::aead::{Aead, KeyInit};
use aes_gcm::{Aes256Gcm, Nonce};
use base64::engine::general_purpose::STANDARD as B64;
use base64::Engine;
use chrono::NaiveDate;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use zeroize::Zeroizing;

pub const FORMAT: &str = "cdq-crosswalk";

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Entry {
    /// The pseudonym sent to CDQ.
    pub id: String,
    /// The client's identifier (MRN), never sent.
    pub mrn: String,
    /// The date day offsets count from; kept so the same patient keeps the
    /// same frame across runs.
    pub index_date: NaiveDate,
    /// The evaluation date of the latest extract the patient was in
    /// (`as_of_day_offset` counts to it). CDQ shows an upload's dates as
    /// stand-ins counted back from the day it ran, and `rematch` needs this
    /// date to turn them back. Absent in files written before it was kept.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub as_of: Option<NaiveDate>,
    /// Evaluation dates of earlier extracts the patient was in, when they
    /// differ from `as_of`. With any, `rematch` can't tell which extract a
    /// result came from, and asks for `--as-of`.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub earlier_as_of: Vec<NaiveDate>,
}

impl Entry {
    /// The evaluation date this patient's results count back to, when the
    /// key file can say: one extract, or every extract on one date.
    pub fn sole_as_of(&self) -> Option<NaiveDate> {
        self.as_of.filter(|_| self.earlier_as_of.is_empty())
    }
}

/// One appointment: its stand-in and the client's appointment ID.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AppointmentEntry {
    /// The stand-in sent to CDQ (`apt_` + 32 hex digits).
    pub id: String,
    /// The client's appointment ID, never sent.
    pub appointment_id: String,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Crosswalk {
    entries: Vec<Entry>,
    by_mrn: HashMap<String, usize>,
    by_id: HashMap<String, usize>,
    appointments: Vec<AppointmentEntry>,
    apt_by_source: HashMap<String, usize>,
    apt_by_id: HashMap<String, usize>,
}

#[derive(Debug)]
pub enum KeyError {
    /// The file isn't a crosswalk.
    Format(String),
    /// Wrong passphrase, or the file was changed.
    Decrypt,
    /// The file is encrypted and no passphrase was given.
    NeedPassphrase,
    Random,
}

impl std::fmt::Display for KeyError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            KeyError::Format(m) => write!(f, "not a CDQ crosswalk file: {m}"),
            KeyError::Decrypt => write!(
                f,
                "the crosswalk couldn't be decrypted: wrong passphrase, or the file was changed"
            ),
            KeyError::NeedPassphrase => {
                write!(f, "the crosswalk is encrypted: give its passphrase")
            }
            KeyError::Random => write!(f, "the operating system's random number generator failed"),
        }
    }
}

impl std::error::Error for KeyError {}

/// 128 random bits from the OS CSPRNG as `pid_` + 32 hex digits.
pub fn new_pseudonym() -> Result<String, KeyError> {
    random_id("pid_")
}

/// 128 random bits from the OS CSPRNG as `apt_` + 32 hex digits: an
/// appointment ID's stand-in, the format CDQ's PHI gate accepts.
pub fn new_appointment_pseudonym() -> Result<String, KeyError> {
    random_id("apt_")
}

fn random_id(prefix: &str) -> Result<String, KeyError> {
    let mut b = [0u8; 16];
    getrandom::getrandom(&mut b).map_err(|_| KeyError::Random)?;
    let mut s = String::with_capacity(36);
    s.push_str(prefix);
    for x in b {
        s.push_str(&format!("{x:02x}"));
    }
    Ok(s)
}

impl Crosswalk {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn len(&self) -> usize {
        self.entries.len()
    }

    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }

    pub fn entries(&self) -> &[Entry] {
        &self.entries
    }

    fn push(&mut self, e: Entry) {
        self.by_mrn.insert(e.mrn.clone(), self.entries.len());
        self.by_id.insert(e.id.clone(), self.entries.len());
        self.entries.push(e);
    }

    /// The patient's entry, made with a fresh pseudonym and `index_date`
    /// the first time the MRN is seen. Returns it and whether it is new.
    pub fn get_or_insert(
        &mut self,
        mrn: &str,
        index_date: NaiveDate,
    ) -> Result<(&Entry, bool), KeyError> {
        if let Some(&i) = self.by_mrn.get(mrn) {
            return Ok((&self.entries[i], false));
        }
        let id = loop {
            let id = new_pseudonym()?;
            if !self.by_id.contains_key(&id) {
                break id;
            }
        };
        self.push(Entry {
            id,
            mrn: mrn.to_string(),
            index_date,
            as_of: None,
            earlier_as_of: Vec::new(),
        });
        Ok((self.entries.last().expect("just pushed"), true))
    }

    /// Record the evaluation date the patient's latest extract used.
    pub fn set_as_of(&mut self, mrn: &str, as_of: NaiveDate) {
        if let Some(&i) = self.by_mrn.get(mrn) {
            let e = &mut self.entries[i];
            if let Some(prev) = e.as_of.filter(|&p| p != as_of) {
                if !e.earlier_as_of.contains(&prev) {
                    e.earlier_as_of.push(prev);
                }
            }
            e.as_of = Some(as_of);
        }
    }

    pub fn appointments(&self) -> &[AppointmentEntry] {
        &self.appointments
    }

    fn push_appointment(&mut self, a: AppointmentEntry) {
        let n = self.appointments.len();
        self.apt_by_source.insert(a.appointment_id.clone(), n);
        self.apt_by_id.insert(a.id.clone(), n);
        self.appointments.push(a);
    }

    /// The appointment's stand-in, made the first time the appointment ID
    /// is seen. Returns it and whether it is new.
    pub fn appointment_or_insert(
        &mut self,
        appointment_id: &str,
    ) -> Result<(&AppointmentEntry, bool), KeyError> {
        if let Some(&i) = self.apt_by_source.get(appointment_id) {
            return Ok((&self.appointments[i], false));
        }
        let id = loop {
            let id = new_appointment_pseudonym()?;
            if !self.apt_by_id.contains_key(&id) {
                break id;
            }
        };
        self.push_appointment(AppointmentEntry {
            id,
            appointment_id: appointment_id.to_string(),
        });
        Ok((self.appointments.last().expect("just pushed"), true))
    }

    /// The appointment a stand-in stands for.
    pub fn appointment_by_id(&self, id: &str) -> Option<&AppointmentEntry> {
        self.apt_by_id.get(id).map(|&i| &self.appointments[i])
    }

    pub fn by_mrn(&self, mrn: &str) -> Option<&Entry> {
        self.by_mrn.get(mrn).map(|&i| &self.entries[i])
    }

    pub fn by_id(&self, id: &str) -> Option<&Entry> {
        self.by_id.get(id).map(|&i| &self.entries[i])
    }

    fn entries_json(&self) -> Value {
        json!(self.entries)
    }

    /// The file's version: 1 (patients only) unless it holds appointments.
    fn version(&self) -> u32 {
        if self.appointments.is_empty() {
            1
        } else {
            2
        }
    }

    /// What is stored (in the clear, or encrypted): the patient list
    /// (version 1), or patients and appointments (version 2).
    fn body_json(&self) -> Value {
        if self.appointments.is_empty() {
            self.entries_json()
        } else {
            json!({"entries": self.entries, "appointments": self.appointments})
        }
    }

    /// [`Self::body_json`] read back: a list (version 1) or an object.
    fn from_body(v: Value) -> Result<Self, KeyError> {
        match v {
            Value::Object(mut o) => {
                let mut c = Self::from_entries(o.remove("entries").unwrap_or(Value::Null))?;
                let apts: Vec<AppointmentEntry> =
                    serde_json::from_value(o.remove("appointments").unwrap_or(json!([])))
                        .map_err(|e| KeyError::Format(e.to_string()))?;
                for a in apts {
                    if c.apt_by_source.contains_key(&a.appointment_id)
                        || c.apt_by_id.contains_key(&a.id)
                    {
                        return Err(KeyError::Format("an appointment appears twice".into()));
                    }
                    c.push_appointment(a);
                }
                Ok(c)
            }
            v => Self::from_entries(v),
        }
    }

    fn from_entries(v: Value) -> Result<Self, KeyError> {
        let entries: Vec<Entry> =
            serde_json::from_value(v).map_err(|e| KeyError::Format(e.to_string()))?;
        let mut c = Crosswalk::new();
        for e in entries {
            if c.by_mrn.contains_key(&e.mrn) || c.by_id.contains_key(&e.id) {
                return Err(KeyError::Format("a patient appears twice".into()));
            }
            c.push(e);
        }
        Ok(c)
    }

    /// The file's bytes: encrypted with `passphrase` when given.
    pub fn to_bytes(&self, passphrase: Option<&str>) -> Result<Vec<u8>, KeyError> {
        let body = match passphrase {
            None if self.appointments.is_empty() => {
                json!({"format": FORMAT, "version": 1, "encryption": "none",
                       "entries": self.entries_json()})
            }
            None => json!({"format": FORMAT, "version": 2, "encryption": "none",
                           "entries": self.entries_json(), "appointments": self.appointments}),
            Some(pass) => {
                let plain = Zeroizing::new(serde_json::to_vec(&self.body_json()).expect("json"));
                let mut salt = [0u8; 16];
                let mut nonce = [0u8; 12];
                getrandom::getrandom(&mut salt).map_err(|_| KeyError::Random)?;
                getrandom::getrandom(&mut nonce).map_err(|_| KeyError::Random)?;
                let kdf = Kdf::default();
                let key = kdf.derive(pass, &salt)?;
                let cipher = Aes256Gcm::new_from_slice(&key[..]).expect("32-byte key");
                let ct = cipher
                    .encrypt(Nonce::from_slice(&nonce), plain.as_slice())
                    .map_err(|_| KeyError::Random)?;
                json!({"format": FORMAT, "version": self.version(), "encryption": "aes-256-gcm",
                       "kdf": {"name": "argon2id", "m_kib": kdf.m_kib, "t": kdf.t, "p": kdf.p,
                               "salt": B64.encode(salt)},
                       "nonce": B64.encode(nonce), "ciphertext": B64.encode(ct)})
            }
        };
        Ok(serde_json::to_vec_pretty(&body).expect("json"))
    }

    pub fn is_encrypted(bytes: &[u8]) -> bool {
        serde_json::from_slice::<Value>(bytes)
            .ok()
            .and_then(|v| {
                v.get("encryption")
                    .and_then(Value::as_str)
                    .map(|e| e != "none")
            })
            .unwrap_or(false)
    }

    pub fn from_bytes(bytes: &[u8], passphrase: Option<&str>) -> Result<Self, KeyError> {
        let v: Value =
            serde_json::from_slice(bytes).map_err(|e| KeyError::Format(e.to_string()))?;
        if v.get("format").and_then(Value::as_str) != Some(FORMAT) {
            return Err(KeyError::Format("missing format marker".into()));
        }
        match v.get("encryption").and_then(Value::as_str) {
            Some("none") => {
                let entries = v.get("entries").cloned().unwrap_or(Value::Null);
                Self::from_body(match v.get("appointments") {
                    Some(a) => json!({"entries": entries, "appointments": a}),
                    None => entries,
                })
            }
            Some("aes-256-gcm") => {
                let pass = passphrase.ok_or(KeyError::NeedPassphrase)?;
                let field = |k: &str| {
                    v.get(k)
                        .and_then(Value::as_str)
                        .and_then(|s| B64.decode(s).ok())
                        .ok_or_else(|| KeyError::Format(format!("missing {k}")))
                };
                let kdf_v = v
                    .get("kdf")
                    .ok_or_else(|| KeyError::Format("missing kdf".into()))?;
                let num = |k: &str| kdf_v.get(k).and_then(Value::as_u64).unwrap_or(0) as u32;
                let kdf = Kdf {
                    m_kib: num("m_kib"),
                    t: num("t"),
                    p: num("p"),
                };
                let salt = kdf_v
                    .get("salt")
                    .and_then(Value::as_str)
                    .and_then(|s| B64.decode(s).ok())
                    .ok_or_else(|| KeyError::Format("missing salt".into()))?;
                let nonce = field("nonce")?;
                if nonce.len() != 12 {
                    return Err(KeyError::Format("bad nonce".into()));
                }
                let key = kdf.derive(pass, &salt)?;
                let cipher = Aes256Gcm::new_from_slice(&key[..]).expect("32-byte key");
                let plain = Zeroizing::new(
                    cipher
                        .decrypt(Nonce::from_slice(&nonce), field("ciphertext")?.as_slice())
                        .map_err(|_| KeyError::Decrypt)?,
                );
                let body: Value =
                    serde_json::from_slice(&plain).map_err(|e| KeyError::Format(e.to_string()))?;
                Self::from_body(body)
            }
            _ => Err(KeyError::Format("unknown encryption".into())),
        }
    }
}

/// Argon2id parameters (OWASP's 2023 minimum is 19 MiB, t=2; these are
/// stronger).
struct Kdf {
    m_kib: u32,
    t: u32,
    p: u32,
}

impl Default for Kdf {
    fn default() -> Self {
        Kdf {
            m_kib: 64 * 1024,
            t: 3,
            p: 1,
        }
    }
}

impl Kdf {
    fn derive(&self, pass: &str, salt: &[u8]) -> Result<Zeroizing<[u8; 32]>, KeyError> {
        let params = argon2::Params::new(self.m_kib, self.t, self.p, Some(32))
            .map_err(|_| KeyError::Format("bad kdf parameters".into()))?;
        let a = argon2::Argon2::new(argon2::Algorithm::Argon2id, argon2::Version::V0x13, params);
        let mut key = Zeroizing::new([0u8; 32]);
        a.hash_password_into(pass.as_bytes(), salt, &mut key[..])
            .map_err(|_| KeyError::Format("bad kdf input".into()))?;
        Ok(key)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn d() -> NaiveDate {
        NaiveDate::from_ymd_opt(2025, 1, 1).unwrap()
    }

    #[test]
    fn pseudonyms_are_random_and_well_formed() {
        let a = new_pseudonym().unwrap();
        let b = new_pseudonym().unwrap();
        assert_ne!(a, b);
        assert_eq!(a.len(), 36);
        assert!(a.starts_with("pid_"));
        assert!(a[4..]
            .bytes()
            .all(|c| c.is_ascii_digit() || (b'a'..=b'f').contains(&c)));
    }

    #[test]
    fn the_same_mrn_keeps_its_pseudonym_and_index() {
        let mut c = Crosswalk::new();
        let (a, new_a) = c.get_or_insert("SYN-0001", d()).unwrap();
        let a = a.clone();
        assert!(new_a);
        let later = NaiveDate::from_ymd_opt(2026, 5, 5).unwrap();
        let (again, new_again) = c.get_or_insert("SYN-0001", later).unwrap();
        assert!(!new_again);
        assert_eq!(again, &a);
        // Two identical MRNs in two crosswalks get unrelated pseudonyms:
        // nothing about the MRN goes into the id.
        let mut other = Crosswalk::new();
        let (b, _) = other.get_or_insert("SYN-0001", d()).unwrap();
        assert_ne!(b.id, a.id);
    }

    #[test]
    fn appointments_keep_their_stand_in_and_round_trip() {
        let mut c = Crosswalk::new();
        c.get_or_insert("SYN-0001", d()).unwrap();
        let (a, new_a) = c.appointment_or_insert("APPT-77").unwrap();
        let a = a.clone();
        assert!(new_a);
        assert_eq!(a.id.len(), 36);
        assert!(a.id.starts_with("apt_"));
        assert!(a.id[4..]
            .bytes()
            .all(|x| x.is_ascii_digit() || (b'a'..=b'f').contains(&x)));
        let (again, new_again) = c.appointment_or_insert("APPT-77").unwrap();
        assert!(!new_again);
        assert_eq!(again, &a);
        assert_eq!(
            c.appointment_by_id(&a.id).unwrap().appointment_id,
            "APPT-77"
        );
        for pass in [None, Some("correct horse")] {
            let bytes = c.to_bytes(pass).unwrap();
            assert!(!String::from_utf8_lossy(&bytes).contains("APPT-77") || pass.is_none());
            assert_eq!(Crosswalk::from_bytes(&bytes, pass).unwrap(), c);
        }
        // Without appointments the file stays version 1.
        let mut v1 = Crosswalk::new();
        v1.get_or_insert("SYN-0002", d()).unwrap();
        let text = String::from_utf8(v1.to_bytes(None).unwrap()).unwrap();
        assert!(text.contains("\"version\": 1"));
    }

    #[test]
    fn encrypted_round_trip_and_wrong_passphrase() {
        let mut c = Crosswalk::new();
        c.get_or_insert("SYN-0001", d()).unwrap();
        c.get_or_insert("SYN-0002", d()).unwrap();
        let bytes = c.to_bytes(Some("correct horse")).unwrap();
        let text = String::from_utf8(bytes.clone()).unwrap();
        assert!(!text.contains("SYN-0001"), "MRN in clear");
        assert!(Crosswalk::is_encrypted(&bytes));
        assert_eq!(
            Crosswalk::from_bytes(&bytes, Some("correct horse")).unwrap(),
            c
        );
        assert!(matches!(
            Crosswalk::from_bytes(&bytes, Some("wrong")),
            Err(KeyError::Decrypt)
        ));
        assert!(matches!(
            Crosswalk::from_bytes(&bytes, None),
            Err(KeyError::NeedPassphrase)
        ));
        let plain = c.to_bytes(None).unwrap();
        assert!(!Crosswalk::is_encrypted(&plain));
        assert_eq!(Crosswalk::from_bytes(&plain, None).unwrap(), c);
    }
}
