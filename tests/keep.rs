//! `--keep`: columns the tool doesn't recognize, copied unchanged under
//! their own names; identifier and date columns refused.

use cdq_pseudonym::{deidentify_with, keep_refusal, to_csv, Crosswalk, DeidError, Options};
use chrono::NaiveDate;
use serde_json::Value;

fn d(s: &str) -> NaiveDate {
    NaiveDate::parse_from_str(s, "%Y-%m-%d").unwrap()
}

const EXTRACT: &str = "\
MRN,First Name,event_type,event_date,event_code,Facility Type,visit.reason-code,admit_when,notes
SYN-0001,Testa,diagnosis,2025-01-10,E11.9,clinic,R07,2025-01-10,seen
SYN-0001,Testa,lab,2025-02-01,4548-4,,R50,,
SYN-0002,Sample,encounter,2025-03-01,99213,hospital,NA,,
";

fn run(keep: &[&str]) -> Result<(Value, cdq_pseudonym::Report, String), DeidError> {
    let mut key = Crosswalk::new();
    let out = deidentify_with(
        EXTRACT.as_bytes(),
        b',',
        &mut key,
        Some(d("2025-06-30")),
        d("2026-01-01"),
        Options {
            keep: keep.iter().map(|k| k.to_string()).collect(),
            ..Options::default()
        },
    )?;
    let csv = String::from_utf8(to_csv(&out.request).unwrap()).unwrap();
    Ok((out.request, out.report, csv))
}

#[test]
fn kept_columns_pass_through_on_each_event() {
    // Matched like other column names: case, spaces, dots and dashes.
    let (req, r, _) = run(&["facility_type", "VISIT REASON CODE"]).unwrap();
    assert_eq!(r.columns_kept, ["Facility Type", "visit.reason-code"]);
    for c in ["First Name", "admit_when", "notes"] {
        assert!(r.columns_dropped.iter().any(|x| x == c), "{c} not dropped");
    }
    assert!(!r
        .columns_dropped
        .iter()
        .any(|x| x == "Facility Type" || x == "visit.reason-code"));
    let e = &req["patients"][0]["events"];
    assert_eq!(e[0]["Facility Type"], "clinic");
    assert_eq!(e[0]["visit.reason-code"], "R07");
    assert_eq!(e[1]["Facility Type"], "");
    assert_eq!(e[1]["visit.reason-code"], "R50");
    // Unchanged: even "NA" is copied as written.
    let e2 = &req["patients"][1]["events"][0];
    assert_eq!(e2["Facility Type"], "hospital");
    assert_eq!(e2["visit.reason-code"], "NA");
    // Nothing else changes.
    assert_eq!(e[1]["day_offset"], 22);
    assert!(req["patients"][0].get("Facility Type").is_none());
    let text = req.to_string();
    assert!(!text.contains("SYN-000") && !text.contains("Testa") && !text.contains("seen"));
}

#[test]
fn kept_columns_are_extra_csv_columns() {
    let (_, _, csv) = run(&["visit-reason-code", "facility type"]).unwrap();
    let mut lines = csv.lines();
    let header = lines.next().unwrap();
    assert!(
        header.ends_with(",assigned_since_day_offset,visit.reason-code,Facility Type"),
        "{header}"
    );
    let rows: Vec<&str> = lines.collect();
    assert!(rows[0].ends_with(",R07,clinic"), "{}", rows[0]);
    assert!(rows[1].ends_with(",R50,"), "{}", rows[1]);
    assert!(rows[2].ends_with(",NA,hospital"), "{}", rows[2]);
}

#[test]
fn without_keep_nothing_changes() {
    let (req, r, csv) = run(&[]).unwrap();
    assert!(r.columns_kept.is_empty());
    assert!(r.columns_dropped.iter().any(|x| x == "Facility Type"));
    assert!(!req.to_string().contains("clinic") && !csv.contains("Facility"));
    assert!(csv
        .lines()
        .next()
        .unwrap()
        .ends_with(",assigned_since_day_offset"));
}

#[test]
fn identifier_and_date_columns_are_refused_by_name() {
    for name in [
        // Patient IDs and other identifiers.
        "mrn",
        "MRN",
        "patient_id",
        "Patient ID",
        "patient",
        "person_id",
        "id",
        "medical_record_number",
        "ssn",
        // Names.
        "name",
        "First Name",
        "last_name",
        "LastName",
        "surname",
        "patient_name",
        "provider_name",
        "Attending Physician Name",
        "provider",
        // Address, phone, e-mail, NPI.
        "address",
        "Home Address",
        "street",
        "city",
        "zip",
        "zip_code",
        "postal_code",
        "phone",
        "Home Phone",
        "mobile",
        "fax",
        "email",
        "e-mail",
        "npi",
        "attending_npi",
        "NPI Number",
        // Date of birth and dates.
        "dob",
        "date_of_birth",
        "birth_date",
        "event_date",
        "date",
        "service_date",
        "scheduled_date",
        "communication_date",
        "referral_date",
        "assigned_since",
        "enrollment_date",
        "admit_date",
        "Discharge Date",
        "admit_dt",
        "updated_timestamp",
    ] {
        assert!(keep_refusal(name).is_some(), "{name} not refused");
    }
}

#[test]
fn recognized_and_output_names_are_refused() {
    for name in [
        "event_code",
        "specialty",
        "result_value",
        "patient_age",
        "day_offset",
        "index_year",
        "as_of_day_offset",
        "events",
        "foo_day_offset",
    ] {
        assert!(keep_refusal(name).is_some(), "{name} not refused");
    }
    for name in [
        "facility_type",
        "visit_reason_code",
        "drug_name",
        "test name",
        "department_name",
        "ethnicity",
        "language",
        "state",
        "admission_source",
    ] {
        assert_eq!(keep_refusal(name), None, "{name} refused");
    }
}

#[test]
fn refusals_are_clear_errors() {
    let e = run(&["First Name"]).unwrap_err().to_string();
    assert_eq!(e, "can't keep the column \"First Name\": it holds names");
    let e = run(&["facility_type", "MRN"]).unwrap_err().to_string();
    assert!(
        e.starts_with("can't keep the column \"MRN\": it holds a patient identifier"),
        "{e}"
    );
    let e = run(&["event_date"]).unwrap_err().to_string();
    assert!(e.contains("it holds dates"), "{e}");
    let e = run(&["no_such_column"]).unwrap_err().to_string();
    assert_eq!(
        e,
        "can't keep the column \"no_such_column\": the extract has no column of that name"
    );
}

#[test]
fn a_column_holding_dates_is_refused_by_content() {
    let e = run(&["admit_when"]).unwrap_err().to_string();
    assert_eq!(
        e,
        "can't keep the column \"admit_when\": it holds dates (row 1 has one)"
    );
    // US dates and date-times too.
    for v in ["01/10/2025", "2025-01-10T08:30:00"] {
        let extract = format!("mrn,event_date,when\nSYN-1,2025-01-10,x\nSYN-1,2025-01-11,{v}\n");
        let err = deidentify_with(
            extract.as_bytes(),
            b',',
            &mut Crosswalk::new(),
            Some(d("2025-06-30")),
            d("2026-01-01"),
            Options {
                keep: vec!["when".into()],
                ..Options::default()
            },
        )
        .err()
        .expect("refused")
        .to_string();
        assert!(err.contains("row 2"), "{v}: {err}");
    }
}

#[test]
fn keep_names_are_deduplicated() {
    let (_, r, csv) = run(&["facility_type", "Facility Type", " ", "facility-type"]).unwrap();
    assert_eq!(r.columns_kept, ["Facility Type"]);
    assert_eq!(
        csv.lines().next().unwrap().matches("Facility Type").count(),
        1
    );
}

#[test]
fn command_takes_repeated_and_comma_separated_keep_and_warns() {
    let dir = std::env::temp_dir().join(format!("cdq-keep-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let input = dir.join("extract.csv");
    std::fs::write(&input, EXTRACT).unwrap();
    let run = |keep: &[&str], out: &str| {
        let key = dir.join(format!("{out}.key"));
        let _ = std::fs::remove_file(&key);
        let mut cmd = std::process::Command::new(env!("CARGO_BIN_EXE_cdq-pseudonym"));
        cmd.arg("deidentify")
            .arg(&input)
            .arg("--out")
            .arg(dir.join(out))
            .arg("--key")
            .arg(&key)
            .args(["--no-encrypt", "--as-of", "2025-06-30"]);
        for k in keep {
            cmd.args(["--keep", k]);
        }
        cmd.output().unwrap()
    };
    let o = run(&["facility type,visit-reason-code"], "a.csv");
    assert!(o.status.success(), "{}", String::from_utf8_lossy(&o.stderr));
    let err = String::from_utf8_lossy(&o.stderr);
    assert!(
        err.contains("Warning: columns kept as is: Facility Type, visit.reason-code.")
            && err.contains("make sure they hold no identifiers"),
        "{err}"
    );
    let o2 = run(&["facility type", "visit-reason-code"], "b.csv");
    assert!(o2.status.success());
    assert_eq!(
        std::fs::read_to_string(dir.join("a.csv"))
            .unwrap()
            .lines()
            .next(),
        std::fs::read_to_string(dir.join("b.csv"))
            .unwrap()
            .lines()
            .next()
    );
    let o3 = run(&["notes", "dob"], "c.json");
    assert!(!o3.status.success());
    assert!(String::from_utf8_lossy(&o3.stderr).contains("can't keep the column \"dob\""));
    assert!(!dir.join("c.json").exists());
    let o4 = run(&[], "d.json");
    assert!(!String::from_utf8_lossy(&o4.stderr).contains("Warning"));
    std::fs::remove_dir_all(&dir).unwrap();
}
