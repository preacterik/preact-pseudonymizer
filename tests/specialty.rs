//! Provider type, specialty, department and referred-to specialty: kept as
//! they are (they describe the clinician, not the patient), never taken
//! from a `provider` column, and left out on request.

use cdq_pseudonym::{deidentify, deidentify_with, to_csv, Crosswalk, Options};
use chrono::NaiveDate;
use serde_json::Value;

fn d(s: &str) -> NaiveDate {
    NaiveDate::parse_from_str(s, "%Y-%m-%d").unwrap()
}

const EXTRACT: &str = "\
mrn,event_type,event_date,event_code,provider,provider_type,specialty,department,referred_to_specialty,attending_npi
SYN-0001,encounter,2025-01-10,99213,Dr Synthetic Example,MD,207RC0000X,Cardiology Clinic,,1234567893
SYN-0001,referral,2025-01-12,,Dr Synthetic Example,NP,Internal Medicine,Primary Care,Cardiology,1234567893
SYN-0001,encounter,2025-02-01,99214,Testa Example,Testa Example NP,Dr Synthetic Cardiology,Suite 200 Building B,Dr Example,1234567893
SYN-0002,encounter,2025-03-01,99213,,PA-C,06,Behavioral Health,,
";

fn run(opts: Options) -> (Value, cdq_pseudonym::Report, String) {
    let mut key = Crosswalk::new();
    let out = deidentify_with(
        EXTRACT.as_bytes(),
        b',',
        &mut key,
        Some(d("2025-06-30")),
        d("2026-01-01"),
        opts,
    )
    .unwrap();
    let csv = String::from_utf8(to_csv(&out.request).unwrap()).unwrap();
    (out.request, out.report, csv)
}

#[test]
fn provider_columns_pass_through() {
    let (req, _, csv) = run(Options::default());
    let e = &req["patients"][0]["events"];
    assert_eq!(e[0]["provider_type"], "MD");
    assert_eq!(e[0]["specialty"], "207RC0000X");
    assert_eq!(e[0]["department"], "Cardiology Clinic");
    assert_eq!(e[1]["provider_type"], "NP");
    assert_eq!(e[1]["specialty"], "Internal Medicine");
    assert_eq!(e[1]["referred_to_specialty"], "Cardiology");
    let e2 = &req["patients"][1]["events"][0];
    assert_eq!(e2["provider_type"], "PA-C");
    assert_eq!(e2["specialty"], "06");
    assert_eq!(e2["department"], "Behavioral Health");
    assert!(csv.lines().next().unwrap().contains(
        "encounter_type,provider_type,specialty,department,referred_to_specialty,result_value"
    ));
    assert!(csv.contains(",MD,207RC0000X,Cardiology Clinic,,"));
}

#[test]
fn provider_name_and_npi_columns_are_dropped() {
    let (req, r, csv) = run(Options::default());
    let text = req.to_string() + &csv;
    // The `provider` column (names) and the NPI never come through.
    assert!(!text.contains("Dr Synthetic Example") && !text.contains("1234567893"));
    for c in ["provider", "attending_npi"] {
        assert!(r.columns_dropped.iter().any(|x| x == c), "{c} not dropped");
    }
    assert!(!text.contains("SYN-000"));
}

#[test]
fn provider_column_is_never_read_as_provider_type() {
    let extract = "mrn,event_type,event_date,event_code,provider\nSYN-0001,encounter,2025-01-10,99213,NP\nSYN-0001,encounter,2025-01-11,99213,Dr Synthetic Example\n";
    let mut key = Crosswalk::new();
    let out = deidentify(
        extract.as_bytes(),
        b',',
        &mut key,
        Some(d("2025-06-30")),
        d("2026-01-01"),
    )
    .unwrap();
    for e in out.request["patients"][0]["events"].as_array().unwrap() {
        assert!(e.get("provider_type").is_none(), "{e}");
    }
    assert!(out.report.columns_dropped.iter().any(|c| c == "provider"));
    let csv = String::from_utf8(to_csv(&out.request).unwrap()).unwrap();
    assert!(!csv.contains("provider_type") && !csv.contains("Synthetic"));
}

#[test]
fn drop_option_leaves_the_columns_out() {
    let (req, r, csv) = run(Options {
        drop_specialty_columns: true,
        ..Options::default()
    });
    for p in req["patients"].as_array().unwrap() {
        for e in p["events"].as_array().unwrap() {
            for k in [
                "provider_type",
                "specialty",
                "department",
                "referred_to_specialty",
            ] {
                assert!(e.get(k).is_none(), "{k} kept: {e}");
            }
        }
    }
    for c in [
        "provider",
        "provider_type",
        "specialty",
        "department",
        "referred_to_specialty",
        "attending_npi",
    ] {
        assert!(r.columns_dropped.iter().any(|x| x == c), "{c} not dropped");
    }
    let header = csv.lines().next().unwrap();
    for k in ["provider_type", "specialty", "department", "referred_to"] {
        assert!(!header.contains(k), "{k} in {header}");
    }
    for v in ["Cardiology", "207RC0000X", "MD", "PA-C"] {
        assert!(!csv.contains(v) && !req.to_string().contains(v), "{v} kept");
    }
}
