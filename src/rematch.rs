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
//!
//! CDQ's CSV downloads of a day-offset upload show each date as a stand-in:
//! CDQ places every patient's `as_of_day_offset` on the day it ran the file
//! and counts back from there, so a stand-in is the real date moved by
//! (run day − the extract's evaluation date). Those columns
//! ([`STAND_IN_DATE_COLUMNS`], and dates written inside
//! [`STAND_IN_TEXT_COLUMNS`]) are put back to real dates in place, given the
//! run day ([`RematchOptions::run_date`], or an `evaluation_date` column)
//! and the evaluation date the patient was de-identified with (kept in the
//! crosswalk, or [`RematchOptions::as_of`]). Only rows whose patient is
//! in the crosswalk are moved: their file was made by this tool, so CDQ ran
//! it with day offsets. A row with a patient ID the crosswalk doesn't know
//! (an exact-date upload, another key file) is left as it is.
//! When a stand-in can't be turned back (no run day, no evaluation date, or
//! a patient in extracts with different evaluation dates),
//! [`Rematched::refusal`] says why, and the command and the browser page
//! write nothing rather than guess.
//!
//! In a JSON response, CDQ writes a date inside text as "day N" (N days
//! from the patient's index date: `note`, `recommendation`, `implied_by`);
//! those become real dates too.

use chrono::{Days, NaiveDate, TimeDelta};
use serde_json::{Map, Value};

use crate::crosswalk::Crosswalk;

#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct Rematched {
    pub rows: u64,
    pub matched: u64,
    pub unknown: u64,
    /// Stand-in dates put back to real dates.
    pub dates_restored: u64,
    /// Stand-in dates left as they are: no run day, or no evaluation date
    /// for the patient (a crosswalk written before it was kept, without
    /// [`RematchOptions::as_of`]). Includes `dates_no_run_day` and
    /// `dates_ambiguous`.
    pub dates_not_restored: u64,
    /// Of those, on rows with no run day (no `evaluation_date` column and
    /// no [`RematchOptions::run_date`]).
    pub dates_no_run_day: u64,
    /// Of those, of patients the crosswalk has in extracts with different
    /// evaluation dates (see [`crate::Entry::earlier_as_of`]), without
    /// [`RematchOptions::as_of`].
    pub dates_ambiguous: u64,
    /// "day N" in JSON text turned into dates.
    pub days_in_text_restored: u64,
}

impl Rematched {
    /// Why the result can't be written with real dates, when it can't: the
    /// command and the browser page refuse rather than leave stand-ins in.
    pub fn refusal(&self) -> Option<String> {
        if self.dates_not_restored == 0 {
            return None;
        }
        let n = self.dates_not_restored;
        Some(if self.dates_no_run_day > 0 {
            format!(
                "{n} dates in this CDQ download are stand-ins counted back from the day CDQ ran it, \
                 and neither the file nor its name says which day that was: give the run day \
                 (--run-date YYYY-MM-DD)"
            )
        } else if self.dates_ambiguous > 0 {
            format!(
                "{n} dates belong to patients this key file has in extracts with different \
                 evaluation dates, so which extract these results came from is unknown: give the \
                 evaluation date the file CDQ ran was de-identified as of (--as-of YYYY-MM-DD)"
            )
        } else {
            format!(
                "{n} dates belong to patients whose evaluation date this key file doesn't keep \
                 (it was written by an older version of the tool): give the evaluation date the \
                 file was de-identified as of (--as-of YYYY-MM-DD)"
            )
        })
    }
}

/// What `rematch` needs to put CDQ's stand-in dates back.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub struct RematchOptions {
    /// The day CDQ ran the file: the day its stand-in dates count back
    /// from (in the download's file name, `cdq_deviations_2026-12-10_…`).
    /// An `evaluation_date` column, when the file has one, wins.
    pub run_date: Option<NaiveDate>,
    /// The evaluation date the file was de-identified with (`--as-of`), for
    /// every row; by default each patient's, from the crosswalk.
    pub as_of: Option<NaiveDate>,
}

/// CDQ download columns that hold one stand-in date each (deviations,
/// step statuses).
pub const STAND_IN_DATE_COLUMNS: &[&str] = &[
    "assigned_since",
    "expected_date",
    "actual_date",
    "expected_by_date",
    "window_open_date",
    "trigger_date",
    "booked_date",
    "cancelled_date",
    // Step statuses and the worklists.
    "last_done_date",
    "hedis_last_date",
    "due_date",
    "earliest_due_date",
];

/// CDQ download columns whose text may name stand-in dates ("Booked surgery
/// cancelled on 2026-12-01", "Done early: … on 2026-03-01").
pub const STAND_IN_TEXT_COLUMNS: &[&str] = &[
    "value",
    "note",
    "recommendation",
    "in_the_file",
    "care_under_way",
    // The worklists.
    "what_to_do",
    "top_actions",
];

/// The column CDQ may give the run day in, per row.
const EVALUATION_DATE: &str = "evaluation_date";

/// Does this CSV have stand-in date columns but no `evaluation_date` (so
/// re-matching needs [`RematchOptions::run_date`])?
pub fn csv_needs_run_date(input: &[u8]) -> bool {
    let mut rdr = csv::ReaderBuilder::new().flexible(true).from_reader(input);
    let Ok(h) = rdr.headers() else {
        return false;
    };
    let h: Vec<&str> = h.iter().map(|c| c.trim_start_matches('\u{feff}')).collect();
    !h.contains(&EVALUATION_DATE)
        && h.iter()
            .any(|c| STAND_IN_DATE_COLUMNS.contains(c) || STAND_IN_TEXT_COLUMNS.contains(c))
}

/// The run day in a CDQ download's file name: `cdq_deviations_2026-12-10_0932.csv`
/// (the browser page, local time) or `…_2026-12-10_1432UTC.csv` (the
/// server). The last `YYYY-MM-DD` followed by `_HHMM`.
pub fn run_date_from_file_name(name: &str) -> Option<NaiveDate> {
    let b = name.as_bytes();
    (0..b.len().saturating_sub(15)).rev().find_map(|i| {
        let t = name.get(i..i + 15)?;
        let (d, rest) = t.split_at(10);
        let ok = rest.as_bytes()[0] == b'_' && rest[1..].bytes().all(|c| c.is_ascii_digit());
        let date_shape = d.bytes().enumerate().all(|(k, c)| {
            if k == 4 || k == 7 {
                c == b'-'
            } else {
                c.is_ascii_digit()
            }
        });
        (ok && date_shape && (i == 0 || !b[i - 1].is_ascii_digit()))
            .then(|| NaiveDate::parse_from_str(d, "%Y-%m-%d").ok())
            .flatten()
    })
}

/// Every `YYYY-MM-DD` in `text` (not inside a longer run of digits) moved
/// by `shift`; returns the new text and how many dates were moved.
fn shift_dates_in(text: &str, shift: TimeDelta) -> (String, u64) {
    let b = text.as_bytes();
    let mut out = String::with_capacity(text.len());
    let mut n = 0;
    let mut i = 0;
    let mut last = 0;
    while i + 10 <= b.len() {
        let cand = &b[i..i + 10];
        let shape = cand.iter().enumerate().all(|(k, c)| {
            if k == 4 || k == 7 {
                *c == b'-'
            } else {
                c.is_ascii_digit()
            }
        });
        let bounded = (i == 0 || !b[i - 1].is_ascii_digit())
            && b.get(i + 10).is_none_or(|c| !c.is_ascii_digit());
        if shape && bounded {
            let d = std::str::from_utf8(cand)
                .ok()
                .and_then(|s| NaiveDate::parse_from_str(s, "%Y-%m-%d").ok())
                .and_then(|d| d.checked_add_signed(shift));
            if let Some(d) = d {
                out.push_str(&text[last..i]);
                out.push_str(&d.to_string());
                n += 1;
                i += 10;
                last = i;
                continue;
            }
        }
        i += 1;
    }
    out.push_str(&text[last..]);
    (out, n)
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
    for k in DAY_TEXT_FIELDS {
        if let Some(Value::String(t)) = o.get_mut(*k) {
            let (text, n) = days_in_text(t, index);
            *t = text;
            r.days_in_text_restored += n;
        }
    }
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

/// JSON fields where CDQ writes a date inside text as "day N".
const DAY_TEXT_FIELDS: &[&str] = &["note", "recommendation", "implied_by"];

/// Every "day N" in `text` (N whole days from `index`, maybe negative; not
/// part of a longer word or number) as a real date; returns the new text
/// and how many were turned.
fn days_in_text(text: &str, index: NaiveDate) -> (String, u64) {
    let b = text.as_bytes();
    let mut out = String::with_capacity(text.len());
    let (mut i, mut last, mut n) = (0, 0, 0);
    while let Some(k) = text[i..].find("day ") {
        let at = i + k;
        let start = at + 4;
        let mut end = start + usize::from(b.get(start) == Some(&b'-'));
        let digits = end;
        while b.get(end).is_some_and(u8::is_ascii_digit) {
            end += 1;
        }
        let word_before = at > 0 && b[at - 1].is_ascii_alphanumeric();
        let word_after = b.get(end).is_some_and(|c| c.is_ascii_alphanumeric());
        let date = (end > digits && !word_before && !word_after)
            .then(|| text[start..end].parse::<i64>().ok())
            .flatten()
            .and_then(|off| add(index, off));
        match date {
            Some(d) => {
                out.push_str(&text[last..at]);
                out.push_str(&d.to_string());
                n += 1;
                last = end;
                i = end;
            }
            None => i = at + 4,
        }
    }
    out.push_str(&text[last..]);
    (out, n)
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
    rematch_csv_with(input, key, RematchOptions::default())
}

/// [`rematch_csv`], also putting CDQ's stand-in dates back to real dates.
pub fn rematch_csv_with(
    input: &[u8],
    key: &Crosswalk,
    options: RematchOptions,
) -> Result<(Vec<u8>, Rematched), csv::Error> {
    let mut rdr = csv::ReaderBuilder::new().flexible(true).from_reader(input);
    let headers: Vec<String> = rdr
        .headers()?
        .iter()
        .map(|h| h.trim_start_matches('\u{feff}').to_string())
        .collect();
    let pid = headers.iter().position(|h| h == "patient_id");
    let eval_col = headers.iter().position(|h| h == EVALUATION_DATE);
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
        // Stand-in → real: + (evaluation date − run day). Only a patient
        // in the crosswalk: their file came from this tool, so CDQ ran it
        // with day offsets; anyone else's dates are left as they are.
        let run = eval_col
            .and_then(|i| rec.get(i))
            .and_then(|v| NaiveDate::parse_from_str(v.trim(), "%Y-%m-%d").ok())
            .or(options.run_date);
        let as_of = options.as_of.or_else(|| entry.and_then(|e| e.sole_as_of()));
        let ambiguous =
            options.as_of.is_none() && entry.is_some_and(|e| !e.earlier_as_of.is_empty());
        let shift = run
            .zip(as_of)
            .filter(|_| entry.is_some())
            .map(|(run, as_of)| as_of - run);
        let mut row = Vec::with_capacity(out_headers.len());
        for (i, h) in headers.iter().enumerate() {
            let cell = rec.get(i).unwrap_or("");
            let stand_in = STAND_IN_DATE_COLUMNS.contains(&h.as_str())
                || STAND_IN_TEXT_COLUMNS.contains(&h.as_str());
            if stand_in || (h == EVALUATION_DATE && eval_col == Some(i)) {
                let (text, n) = shift_dates_in(cell, shift.unwrap_or_default());
                if shift.is_some() {
                    row.push(text);
                    if stand_in {
                        r.dates_restored += n;
                    }
                } else {
                    row.push(cell.to_string());
                    if stand_in && entry.is_some() {
                        r.dates_not_restored += n;
                        if run.is_none() {
                            r.dates_no_run_day += n;
                        } else if ambiguous {
                            r.dates_ambiguous += n;
                        }
                    }
                }
            } else {
                row.push(cell.to_string());
            }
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn run_date_is_read_from_cdq_file_names() {
        let d = |s| NaiveDate::parse_from_str(s, "%Y-%m-%d").ok();
        assert_eq!(
            run_date_from_file_name("cdq_deviations_2026-12-10_0932.csv"),
            d("2026-12-10")
        );
        assert_eq!(
            run_date_from_file_name("/tmp/x/cdq_step_statuses_2026-12-09_2359UTC.csv"),
            d("2026-12-09")
        );
        assert_eq!(run_date_from_file_name("results.csv"), None);
        assert_eq!(run_date_from_file_name("cdq_2026-13-40_0101.csv"), None);
    }

    #[test]
    fn dates_inside_text_are_moved() {
        let (t, n) = shift_dates_in(
            "Booked surgery cancelled on 2026-12-10; ref 12026-12-100",
            TimeDelta::days(-1),
        );
        assert_eq!(
            t,
            "Booked surgery cancelled on 2026-12-09; ref 12026-12-100"
        );
        assert_eq!(n, 1);
    }
}
