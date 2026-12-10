//! Re-matching CDQ's stand-in dates, order dates, the `referred_specialty`
//! alias and problem-list status.

use cdq_pseudonym::{deidentify, rematch_csv_with, to_csv, Crosswalk, RematchOptions};
use chrono::NaiveDate;
use serde_json::Value;

fn d(s: &str) -> NaiveDate {
    NaiveDate::parse_from_str(s, "%Y-%m-%d").unwrap()
}

fn run(extract: &str, as_of: &str) -> (Value, cdq_pseudonym::Report, Crosswalk, String) {
    let mut key = Crosswalk::new();
    let out = deidentify(
        extract.as_bytes(),
        b',',
        &mut key,
        Some(d(as_of)),
        d("2026-12-31"),
    )
    .unwrap();
    let csv = String::from_utf8(to_csv(&out.request).unwrap()).unwrap();
    (out.request, out.report, key, csv)
}

/// The tester's case: a file de-identified as of 2026-12-09, run by CDQ on
/// 2026-12-10, so every stand-in date is one day late. Re-matching gives
/// the MRN and both real dates back.
#[test]
fn rematch_restores_real_dates_from_cdq_stand_ins() {
    let extract = "\
mrn,event_type,event_date,event_code
SYN-0001,diagnosis,2026-03-01,E11.9
SYN-0001,lab,2026-06-20,4548-4
";
    let (req, _, key, _) = run(extract, "2026-12-09");
    let p = &req["patients"][0];
    let pid = p["patient_id"].as_str().unwrap();
    assert_eq!(key.by_mrn("SYN-0001").unwrap().as_of, Some(d("2026-12-09")));
    // CDQ: stand-in = run day + (offset - as_of_day_offset).
    let as_of_off = p["as_of_day_offset"].as_i64().unwrap();
    let run_day = d("2026-12-10");
    let stand_in = |real: &str| {
        let off = (d(real) - d("2026-03-01")).num_days();
        (run_day + chrono::TimeDelta::days(off - as_of_off)).to_string()
    };
    assert_eq!(stand_in("2026-06-20"), "2026-06-21");
    let result = format!(
        "patient_id,pathway_name,step_name,deviation_type,expected_date,actual_date,days_variance\n\
         {pid},Diabetes,HbA1c,late,{},{},20\n",
        stand_in("2026-06-01"),
        stand_in("2026-06-20"),
    );
    let (bytes, r) = rematch_csv_with(
        result.as_bytes(),
        &key,
        RematchOptions {
            run_date: Some(run_day),
            as_of: None,
        },
    )
    .unwrap();
    let out = String::from_utf8(bytes).unwrap();
    let mut rows = csv::Reader::from_reader(out.as_bytes());
    let h = rows.headers().unwrap().clone();
    let row = rows.records().next().unwrap().unwrap();
    let col = |n: &str| &row[h.iter().position(|x| x == n).unwrap()];
    assert_eq!(col("mrn"), "SYN-0001");
    assert_eq!(col("expected_date"), "2026-06-01");
    assert_eq!(col("actual_date"), "2026-06-20");
    assert_eq!(col("days_variance"), "20");
    assert_eq!(
        (r.matched, r.dates_restored, r.dates_not_restored),
        (1, 2, 0)
    );

    // Without a run day the stand-ins are left and counted.
    let (_, r) = rematch_csv_with(result.as_bytes(), &key, RematchOptions::default()).unwrap();
    assert_eq!((r.dates_restored, r.dates_not_restored), (0, 2));

    // An evaluation_date column (the run day) is used per row; text dates
    // in notes move too; --as-of overrides the crosswalk.
    let result = format!(
        "patient_id,evaluation_date,trigger_date,note\n\
         {pid},2026-12-12,2026-12-12,Booked surgery cancelled on 2026-12-02\n"
    );
    let (bytes, r) = rematch_csv_with(
        result.as_bytes(),
        &key,
        RematchOptions {
            run_date: None,
            as_of: Some(d("2026-12-01")),
        },
    )
    .unwrap();
    let out = String::from_utf8(bytes).unwrap();
    assert!(
        out.contains("2026-12-01,2026-12-01,Booked surgery cancelled on 2026-11-21"),
        "{out}"
    );
    assert_eq!(r.dates_restored, 2);
}

#[test]
fn order_date_becomes_an_offset_and_rematches() {
    let extract = "\
mrn,event_type,event_date,event_code,order_date
SYN-0001,lab,2025-01-20,4548-4,2025-01-10
SYN-0001,lab,2025-02-20,4548-4,
";
    let (req, r, key, csv) = run(extract, "2025-06-30");
    assert!(!r.columns_dropped.iter().any(|c| c == "order_date"));
    let e = &req["patients"][0]["events"];
    assert_eq!(e[0]["day_offset"], 10);
    assert_eq!(e[0]["order_day_offset"], 0);
    assert!(e[1].get("order_day_offset").is_none());
    assert!(csv.lines().next().unwrap().contains("order_day_offset"));
    assert!(!csv.contains("2025-01"));
    let (bytes, _) = rematch_csv_with(csv.as_bytes(), &key, RematchOptions::default()).unwrap();
    let out = String::from_utf8(bytes).unwrap();
    assert!(out
        .lines()
        .next()
        .unwrap()
        .contains("order_day_offset,order_date"));
    assert!(out.contains("2025-01-10"));
}

#[test]
fn referred_specialty_is_read_as_referred_to_specialty() {
    let extract = "\
mrn,event_type,event_date,referred_specialty
SYN-0001,referral,2025-01-20,Cardiology
";
    let (req, r, _, _) = run(extract, "2025-06-30");
    assert_eq!(
        req["patients"][0]["events"][0]["referred_to_specialty"],
        "Cardiology"
    );
    assert!(r.columns_dropped.is_empty());
}

#[test]
fn problem_status_routes_history_out_of_active_diagnoses() {
    let extract = "\
mrn,event_type,event_date,event_code,problem_status
SYN-0001,problem,2020-01-01,I10,active
SYN-0001,problem,2019-05-01,F11.20,resolved
SYN-0001,problem,2018-05-01,j45.909,Inactive
SYN-0001,problem,2018-06-01,E78.5,
SYN-0001,problem,2018-07-01,N18.3,provisional
SYN-0001,problem,2018-08-01,J45.909,historical
SYN-0002,problem,2021-01-01,E11.9,remission
SYN-0002,encounter,2025-01-01,99213,
";
    let (req, r, _, csv) = run(extract, "2025-06-30");
    let ctx = |i: usize| &req["patients"][i]["patient_context"];
    assert_eq!(
        ctx(0)["active_diagnoses"],
        serde_json::json!(["I10", "E78.5", "N18.3"])
    );
    assert_eq!(
        ctx(0)["history_diagnoses"],
        serde_json::json!(["F11.20", "J45.909"])
    );
    assert_eq!(ctx(1)["active_diagnoses"], serde_json::json!([]));
    assert_eq!(ctx(1)["history_diagnoses"], serde_json::json!(["E11.9"]));
    assert_eq!(
        (
            r.problems_active,
            r.problems_history,
            r.problems_status_unknown
        ),
        (1, 3, 2)
    );
    assert!(csv
        .lines()
        .next()
        .unwrap()
        .contains("active_diagnoses,history_diagnoses"));
    assert!(csv.contains("I10;E78.5;N18.3,F11.20;J45.909"));
}

#[test]
fn bare_status_counts_only_on_problem_rows() {
    // `status` on an encounter row is the visit's, not a problem's; the
    // problem-list column's codes keep no status and stay active.
    let extract = "\
mrn,event_type,event_date,event_code,status,problem_list
SYN-0001,encounter,2025-01-01,99213,cancelled,I10;E11.9
SYN-0001,problem_list,2024-01-01,Z87.891,resolved,
SYN-0001,problem_list,2024-02-01,J44.9,active,
";
    let (req, r, _, _) = run(extract, "2025-06-30");
    let ctx = &req["patients"][0]["patient_context"];
    assert_eq!(
        ctx["active_diagnoses"],
        serde_json::json!(["I10", "E11.9", "J44.9"])
    );
    assert_eq!(ctx["history_diagnoses"], serde_json::json!(["Z87.891"]));
    assert_eq!(
        (
            r.problems_active,
            r.problems_history,
            r.problems_status_unknown
        ),
        (1, 1, 2)
    );
}

#[test]
fn without_a_status_the_problem_list_is_unchanged() {
    let extract = "\
mrn,event_type,event_date,event_code,active_diagnoses
SYN-0001,encounter,2025-01-01,99213,i10; E11.9
SYN-0001,encounter,2025-02-01,99213,I10;E11.9
";
    let (req, r, _, _) = run(extract, "2025-06-30");
    let ctx = &req["patients"][0]["patient_context"];
    assert_eq!(ctx["active_diagnoses"], serde_json::json!(["I10", "E11.9"]));
    assert!(ctx.get("history_diagnoses").is_none());
    assert_eq!(r.problems_status_unknown, 2);
}
