//! Re-match CDQ results to MRNs with the crosswalk, locally.
//!
//! JSON (an API response): every object with a `patient_id` that is in the
//! crosswalk gets `mrn`, and each `<name>_day_offset` becomes `<name>_date`
//! (`value_day_offset` becomes `value_date`) from the patient's index date.
//! CSV (a CDQ download, or any table with a `patient_id` column): the same,
//! column by column; an `mrn` column is added after `patient_id`.
//! Pseudonyms not in the crosswalk are left as they are and counted.
//! An `appointment_id` stand-in in the crosswalk gets the original
//! appointment ID back, as `original_appointment_id` next to it.

use chrono::{Days, NaiveDate};
use serde_json::{Map, Value};

use crate::crosswalk::Crosswalk;

#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct Rematched {
    pub rows: u64,
    pub matched: u64,
    pub unknown: u64,
}

fn date_name(offset_key: &str) -> Option<String> {
    let stem = offset_key.strip_suffix("day_offset")?;
    Some(match stem {
        "" => "event_date".to_string(),
        s => format!("{s}date"),
    })
}

fn add(index: NaiveDate, off: i64) -> Option<NaiveDate> {
    if off >= 0 {
        index.checked_add_days(Days::new(off as u64))
    } else {
        index.checked_sub_days(Days::new(off.unsigned_abs()))
    }
}

/// The name of the column (or field) re-matching adds after
/// `appointment_id`.
pub const ORIGINAL_APPOINTMENT_ID: &str = "original_appointment_id";

/// An object's `appointment_id` stand-in: its original added after it.
fn appointment(o: &mut Map<String, Value>, key: &Crosswalk) {
    let Some(a) = o
        .get("appointment_id")
        .and_then(Value::as_str)
        .and_then(|id| key.appointment_by_id(id.trim()))
    else {
        return;
    };
    let original = Value::String(a.appointment_id.clone());
    let mut out = Map::with_capacity(o.len() + 1);
    for (k, v) in std::mem::take(o) {
        let is_apt = k == "appointment_id";
        out.insert(k, v);
        if is_apt {
            out.insert(ORIGINAL_APPOINTMENT_ID.into(), original.clone());
        }
    }
    *o = out;
}

fn row(o: &mut Map<String, Value>, key: &Crosswalk, r: &mut Rematched) {
    appointment(o, key);
    let Some(id) = o.get("patient_id").and_then(Value::as_str) else {
        return;
    };
    r.rows += 1;
    let Some(e) = key.by_id(id) else {
        r.unknown += 1;
        return;
    };
    r.matched += 1;
    let (mrn, index) = (e.mrn.clone(), e.index_date);
    let mut out = Map::with_capacity(o.len() + 4);
    for (k, v) in std::mem::take(o) {
        let is_pid = k == "patient_id";
        if let (Some(name), Some(off)) = (date_name(&k), v.as_i64()) {
            out.insert(k.clone(), v.clone());
            if let Some(d) = add(index, off) {
                out.insert(name, Value::String(d.to_string()));
            }
            continue;
        }
        out.insert(k, v);
        if is_pid {
            out.insert("mrn".into(), Value::String(mrn.clone()));
        }
    }
    *o = out;
}

fn walk(v: &mut Value, key: &Crosswalk, r: &mut Rematched) {
    match v {
        Value::Object(o) => {
            row(o, key, r);
            for (_, child) in o.iter_mut() {
                walk(child, key, r);
            }
        }
        Value::Array(a) => a.iter_mut().for_each(|x| walk(x, key, r)),
        _ => {}
    }
}

pub fn rematch_json(v: &mut Value, key: &Crosswalk) -> Rematched {
    let mut r = Rematched::default();
    walk(v, key, &mut r);
    r
}

pub fn rematch_csv(input: &[u8], key: &Crosswalk) -> Result<(Vec<u8>, Rematched), csv::Error> {
    let mut rdr = csv::ReaderBuilder::new().flexible(true).from_reader(input);
    let headers: Vec<String> = rdr.headers()?.iter().map(String::from).collect();
    let pid = headers.iter().position(|h| h == "patient_id");
    let mut out_headers = Vec::new();
    for h in &headers {
        out_headers.push(h.clone());
        if h == "patient_id" {
            out_headers.push("mrn".into());
        }
        if h == "appointment_id" {
            out_headers.push(ORIGINAL_APPOINTMENT_ID.into());
        }
        if let Some(n) = date_name(h) {
            out_headers.push(n);
        }
    }
    let mut w = csv::Writer::from_writer(Vec::new());
    w.write_record(&out_headers)?;
    let mut r = Rematched::default();
    for rec in rdr.records() {
        let rec = rec?;
        r.rows += 1;
        let entry = pid
            .and_then(|i| rec.get(i))
            .and_then(|id| key.by_id(id.trim()));
        match entry {
            Some(_) => r.matched += 1,
            None => r.unknown += 1,
        }
        let mut row = Vec::with_capacity(out_headers.len());
        for (i, h) in headers.iter().enumerate() {
            let cell = rec.get(i).unwrap_or("");
            row.push(cell.to_string());
            if h == "patient_id" {
                row.push(entry.map(|e| e.mrn.clone()).unwrap_or_default());
            }
            if h == "appointment_id" {
                row.push(
                    key.appointment_by_id(cell.trim())
                        .map(|a| a.appointment_id.clone())
                        .unwrap_or_default(),
                );
            }
            if date_name(h).is_some() {
                let d = entry
                    .zip(cell.trim().parse::<i64>().ok())
                    .and_then(|(e, off)| add(e.index_date, off))
                    .map(|d| d.to_string())
                    .unwrap_or_default();
                row.push(d);
            }
        }
        w.write_record(&row)?;
    }
    Ok((
        w.into_inner()
            .map_err(|e| csv::Error::from(e.into_error()))?,
        r,
    ))
}
