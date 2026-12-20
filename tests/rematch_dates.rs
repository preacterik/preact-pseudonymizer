//! Re-matching puts CDQ's stand-in dates back: the worklist columns and
//! their text, only for patients in the crosswalk, refusing when the
//! evaluation date is unknown or ambiguous, and "day N" in JSON text.

use cdq_pseudonym::{deidentify, rematch_csv_with, rematch_json, Crosswalk, RematchOptions};
use chrono::NaiveDate;
use serde_json::json;

fn d(s: &str) -> NaiveDate {
    NaiveDate::parse_from_str(s, "%Y-%m-%d").unwrap()
}

const EXTRACT: &str = "\
mrn,event_type,event_date,event_code
SYN-0001,diagnosis,2026-03-01,E11.9
SYN-0001,lab,2026-06-20,4548-4
";

/// A key with SYN-0001 de-identified as of `as_of`; its pseudonym.
fn key_as_of(key: &mut Crosswalk, as_of: &str) -> String {
    let out = deidentify(
        EXTRACT.as_bytes(),
        b',',
        key,
        Some(d(as_of)),
        d("2026-12-31"),
    )
    .unwrap();
    out.request["patients"][0]["patient_id"]
        .as_str()
        .unwrap()
        .to_string()
}

fn opts(run: Option<&str>, as_of: Option<&str>) -> RematchOptions {
    RematchOptions {
        run_date: run.map(d),
        as_of: as_of.map(d),
    }
}

#[test]
fn worklist_dates_and_text_are_restored_for_crosswalk_patients_only() {
    let mut key = Crosswalk::new();
    let pid = key_as_of(&mut key, "2026-12-09");
    // Run on 2026-12-19: stand-ins are 10 days late. The other patient's
    // ID isn't in the crosswalk (an exact-date upload): left as it is.
    let csv = format!(
        "patient_id,what_to_do,due_date,last_done_date,note,evaluation_date\n\
         {pid},\"Order HbA1c: due 2026-12-15, last done 2026-06-30\",2026-12-15,2026-06-30,,2026-12-19\n\
         MRN-OTHER,\"Order HbA1c: due 2026-12-15\",2026-12-15,,,2026-12-19\n"
    );
    let (bytes, r) = rematch_csv_with(csv.as_bytes(), &key, opts(None, None)).unwrap();
    let out = String::from_utf8(bytes).unwrap();
    let lines: Vec<&str> = out.lines().collect();
    assert_eq!(
        lines[1],
        format!(
            "{pid},SYN-0001,\"Order HbA1c: due 2026-12-05, last done 2026-06-20\",2026-12-05,2026-06-20,,2026-12-09"
        )
    );
    assert_eq!(
        lines[2],
        "MRN-OTHER,,Order HbA1c: due 2026-12-15,2026-12-15,,,2026-12-19"
    );
    assert_eq!((r.dates_restored, r.dates_not_restored), (4, 0));
    assert_eq!(r.refusal(), None);

    // --as-of doesn't move a patient the crosswalk doesn't know.
    let (bytes, _) =
        rematch_csv_with(csv.as_bytes(), &key, opts(None, Some("2026-12-01"))).unwrap();
    assert!(String::from_utf8(bytes)
        .unwrap()
        .contains("MRN-OTHER,,Order HbA1c: due 2026-12-15,2026-12-15"));
}

#[test]
fn an_unknown_run_day_or_evaluation_date_is_refused() {
    let mut key = Crosswalk::new();
    let pid = key_as_of(&mut key, "2026-12-09");
    let csv = format!("patient_id,expected_date\n{pid},2026-12-15\n");
    // No run day.
    let (_, r) = rematch_csv_with(csv.as_bytes(), &key, opts(None, None)).unwrap();
    assert!(
        r.refusal().unwrap().contains("--run-date"),
        "{:?}",
        r.refusal()
    );

    // The same patient in a second extract as of another date: which one
    // CDQ ran is unknown, until --as-of says.
    key_as_of(&mut key, "2026-12-16");
    let e = key.by_mrn("SYN-0001").unwrap();
    assert_eq!(
        (e.as_of, e.earlier_as_of.clone()),
        (Some(d("2026-12-16")), vec![d("2026-12-09")])
    );
    let (_, r) = rematch_csv_with(csv.as_bytes(), &key, opts(Some("2026-12-19"), None)).unwrap();
    assert_eq!(r.dates_ambiguous, 1);
    assert!(r.refusal().unwrap().contains("--as-of"));
    let (bytes, r) = rematch_csv_with(
        csv.as_bytes(),
        &key,
        opts(Some("2026-12-19"), Some("2026-12-09")),
    )
    .unwrap();
    assert_eq!(r.refusal(), None);
    assert!(String::from_utf8(bytes).unwrap().contains(",2026-12-05"));

    // A key file written before the evaluation date was kept still loads;
    // its patients' dates need --as-of.
    let old = json!({"format": "cdq-crosswalk", "version": 1, "encryption": "none",
        "entries": [{"id": pid, "mrn": "SYN-0001", "index_date": "2026-03-01"}]});
    let old = Crosswalk::from_bytes(old.to_string().as_bytes(), None).unwrap();
    let (_, r) = rematch_csv_with(csv.as_bytes(), &old, opts(Some("2026-12-19"), None)).unwrap();
    assert!(r.refusal().unwrap().contains("older version"));
    let (_, r) = rematch_csv_with(
        csv.as_bytes(),
        &old,
        opts(Some("2026-12-19"), Some("2026-12-09")),
    )
    .unwrap();
    assert_eq!((r.dates_restored, r.refusal()), (1, None));
}

#[test]
fn day_n_in_json_text_becomes_a_date() {
    let mut key = Crosswalk::new();
    let pid = key_as_of(&mut key, "2026-12-09");
    // Index date 2026-03-01: day 111 is 2026-06-20.
    let mut v = json!({"recommendations": [{"patient_id": pid,
        "recommendation": "Rebook the visit booked for day 111",
        "note": "Result on day -3; every 90 days; a 30-day window; day 7a stays"}]});
    let r = rematch_json(&mut v, &key);
    let row = &v["recommendations"][0];
    assert_eq!(
        row["recommendation"],
        "Rebook the visit booked for 2026-06-20"
    );
    assert_eq!(
        row["note"],
        "Result on 2026-02-26; every 90 days; a 30-day window; day 7a stays"
    );
    assert_eq!(r.days_in_text_restored, 2);
}
