//! `days_supply` and `result_unit`: read without `--keep`, checked, never
//! shifted like a date; naming them in `--keep` changes nothing.

use cdq_pseudonym::{
    deidentify_with, keep_refusal, rematch_json, to_csv, Crosswalk, DeidError, Options, Report,
};
use chrono::NaiveDate;
use serde_json::{json, Value};

fn d(s: &str) -> NaiveDate {
    NaiveDate::parse_from_str(s, "%Y-%m-%d").unwrap()
}

fn run_with(
    extract: &str,
    keep: &[&str],
    key: &mut Crosswalk,
) -> Result<(Value, Report, String), DeidError> {
    let out = deidentify_with(
        extract.as_bytes(),
        b',',
        key,
        Some(d("2025-12-01")),
        d("2026-01-01"),
        Options {
            keep: keep.iter().map(|k| k.to_string()).collect(),
            ..Options::default()
        },
    )?;
    let csv = String::from_utf8(to_csv(&out.request).unwrap()).unwrap();
    Ok((out.request, out.report, csv))
}

fn run(extract: &str, keep: &[&str]) -> (Value, Report, String) {
    run_with(extract, keep, &mut Crosswalk::new()).unwrap()
}

const EXTRACT: &str = "\
mrn,event_type,event_date,event_code,result_value,result_unit,days_supply,order_date
SYN-1,medication,2025-01-10,860975,,,90,2025-01-08
SYN-1,medication,2025-04-10,860975,,,ask Dr Testa,
SYN-1,lab,2025-05-10,33762-6,950,pg/mL,,
SYN-1,lab,2025-06-10,33762-6,900,call Testa at 555-010-0100,,
";

/// The CSV output as (header, value) lookups.
fn csv_column(csv: &str, name: &str) -> Vec<String> {
    let mut r = csv::Reader::from_reader(csv.as_bytes());
    let i = r.headers().unwrap().iter().position(|h| h == name).unwrap();
    r.records().map(|x| x.unwrap()[i].to_string()).collect()
}

#[test]
fn both_are_kept_by_default_and_text_is_dropped() {
    let (req, r, csv) = run(EXTRACT, &[]);
    let e = &req["patients"][0]["events"];
    assert_eq!(e[0]["days_supply"], 90);
    assert!(e[1].get("days_supply").is_none());
    assert_eq!(e[2]["result_unit"], "pg/mL");
    assert!(e[3].get("result_unit").is_none());
    assert_eq!(csv_column(&csv, "days_supply"), ["90", "", "", ""]);
    assert_eq!(csv_column(&csv, "result_unit"), ["", "", "pg/mL", ""]);
    assert!(r.columns_dropped.is_empty(), "{:?}", r.columns_dropped);
    assert_eq!(r.days_supply_dropped, 1);
    let report = serde_json::to_string(&r).unwrap();
    for text in [req.to_string(), csv, report] {
        assert!(!text.contains("Testa") && !text.contains("555"), "{text}");
    }
}

/// `cdq_engine::model::days_supply`'s rule, and only the number is written:
/// digits past what a number holds could carry an ID.
#[test]
fn days_supply_is_a_whole_number_from_1_to_365() {
    let one = |cell: &str| {
        let x = format!("mrn,event_date,days_supply\nSYN-1,2025-01-10,\"{cell}\"\n");
        let (req, r, _) = run(&x, &[]);
        let v = req["patients"][0]["events"][0].get("days_supply").cloned();
        (v, r.days_supply_dropped)
    };
    for (cell, n) in [
        ("1", 1),
        ("365", 365),
        (" 90 ", 90),
        ("90.0", 90),
        ("030", 30),
        ("90.00000000000000000012345678", 90),
    ] {
        assert_eq!(one(cell), (Some(json!(n)), 0), "{cell}");
    }
    for cell in [
        "0",
        "366",
        "-30",
        "30.5",
        "thirty",
        "90 days",
        "1,000",
        "NaN",
        "inf",
        "2025-01-10",
        "01/10/2025",
        "123456789",
        "Testa",
    ] {
        assert_eq!(one(cell), (None, 1), "{cell}");
    }
    // Missing, not dropped.
    for cell in ["", " ", "NA", "N/A", "null"] {
        assert_eq!(one(cell), (None, 0), "{cell}");
    }
}

/// The names CDQ reads (crates/cdq-ingest/src/columns.rs).
#[test]
fn header_aliases() {
    for h in [
        "days_supply",
        "Days Supply",
        "DaysSupply",
        "Days-Supply",
        "supply_days",
        "days_supplied",
        "day_supply",
    ] {
        let (req, _, csv) = run(&format!("mrn,event_date,{h}\nSYN-1,2025-01-10,90\n"), &[h]);
        assert_eq!(req["patients"][0]["events"][0]["days_supply"], 90, "{h}");
        assert_eq!(csv_column(&csv, "days_supply"), ["90"], "{h}");
    }
    for h in [
        "result_unit",
        "Result Unit",
        "result_units",
        "lab.unit",
        "unit_of_measure",
        "UOM",
    ] {
        let (req, _, csv) = run(&format!("mrn,event_date,{h}\nSYN-1,2025-01-10,%\n"), &[h]);
        assert_eq!(req["patients"][0]["events"][0]["result_unit"], "%", "{h}");
        assert_eq!(csv_column(&csv, "result_unit"), ["%"], "{h}");
    }
    // The unit is never read as the result.
    let (req, _, _) = run(
        "mrn,event_date,result_unit,value\nSYN-1,2025-01-10,pg/mL,950\n",
        &[],
    );
    let e = &req["patients"][0]["events"][0];
    assert_eq!(e["result_value"], "950");
    assert_eq!(e["result_unit"], "pg/mL");
    // Often a hospital unit.
    let (_, r, _) = run("mrn,event_date,unit\nSYN-1,2025-01-10,ICU\n", &[]);
    assert_eq!(r.columns_dropped, ["unit"]);
}

#[test]
fn naming_them_in_keep_changes_nothing() {
    let plain = {
        let mut key = Crosswalk::new();
        let first = run_with(EXTRACT, &[], &mut key).unwrap();
        // The same key file, so the same pseudonyms.
        for keep in [
            &["days_supply", "result_unit"][..],
            &["Days Supply", "UOM"],
            &["supply_days"],
        ] {
            let again = run_with(EXTRACT, keep, &mut key).unwrap();
            assert_eq!(again.0, first.0, "{keep:?}");
            assert_eq!(again.2, first.2, "{keep:?}");
            assert!(again.1.columns_kept.is_empty(), "{keep:?}");
            assert_eq!(again.1.days_supply_dropped, 1, "{keep:?}");
        }
        first
    };
    assert!(plain.1.columns_kept.is_empty());
    // A second column of the same meaning isn't copied either.
    let two = "mrn,event_date,days_supply,supply_days\nSYN-1,2025-01-10,90,Testa\n";
    let (req, r, csv) = run(two, &["supply_days"]);
    assert_eq!(r.columns_dropped, ["supply_days"]);
    assert!(!req.to_string().contains("Testa") && !csv.contains("Testa"));
}

#[test]
fn keep_still_refuses_the_rest() {
    for name in ["days_supply", "Result Unit", "uom", "supply_days"] {
        assert_eq!(keep_refusal(name), None, "{name}");
    }
    for name in ["result_value", "event_code", "mrn", "order_date"] {
        assert!(keep_refusal(name).is_some(), "{name}");
    }
    // As for any column, one the extract doesn't have is an error.
    let e = run_with(
        "mrn,event_date\nSYN-1,2025-01-10\n",
        &["days_supply"],
        &mut Crosswalk::new(),
    )
    .unwrap_err();
    assert!(matches!(e, DeidError::KeepMissing(c) if c == "days_supply"));
}

#[test]
fn neither_is_shifted_with_the_dates() {
    let mut key = Crosswalk::new();
    let (mut req, _, _) = run_with(EXTRACT, &[], &mut key).unwrap();
    let e = &req["patients"][0]["events"];
    // Index date 2025-01-08 (the order).
    assert_eq!(e[0]["day_offset"], 2);
    assert_eq!(e[0]["order_day_offset"], 0);
    assert_eq!(e[0]["days_supply"], 90);
    assert_eq!(e[2]["day_offset"], 122);
    rematch_json(&mut req, &key);
    let p = &req["patients"][0];
    assert_eq!(p["mrn"], "SYN-1");
    assert_eq!(p["events"][0]["days_supply"], 90);
    assert_eq!(p["events"][2]["result_unit"], "pg/mL");
}

#[test]
fn the_command_counts_dropped_values_without_showing_them() {
    let dir = std::env::temp_dir().join(format!("cdq-days-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let input = dir.join("extract.csv");
    std::fs::write(&input, EXTRACT).unwrap();
    for keep in [&[][..], &["--keep", "days_supply,result_unit"]] {
        let o = std::process::Command::new(env!("CARGO_BIN_EXE_cdq-pseudonym"))
            .arg("deidentify")
            .arg(&input)
            .arg("--out")
            .arg(dir.join("out.json"))
            .arg("--key")
            .arg(dir.join("key"))
            .args(["--no-encrypt", "--as-of", "2025-12-01"])
            .args(keep)
            .output()
            .unwrap();
        let err = String::from_utf8_lossy(&o.stderr);
        assert!(o.status.success(), "{err}");
        assert!(
            err.contains(
                ", 1 days' supply values that aren't 1 to 365, 1 result units CDQ doesn't know, 0 deceased"
            ),
            "{err}"
        );
        assert!(!err.contains("Testa") && !err.contains("Warning"), "{err}");
    }
    std::fs::remove_dir_all(&dir).unwrap();
}

/// Only known units: a name, date or ID typed in the unit column is left
/// out and counted.
#[test]
fn result_unit_is_a_known_unit() {
    let one = |cell: &str| {
        let x = format!("mrn,event_date,result_value,result_unit\nSYN-1,2025-01-10,5,\"{cell}\"\n");
        let (req, r, _) = run(&x, &[]);
        let v = req["patients"][0]["events"][0].get("result_unit").cloned();
        (v, r.units_dropped)
    };
    for unit in [
        "%",
        "% predicted",
        "% of predicted",
        "%pred",
        "pct",
        "pg/mL",
        "ng/L",
        "mg/dL",
        "mg/100mL",
        "mL/min",
        "mL/min/1.73m2",
        "mL/min/1.73 m^2",
        "mm[Hg]",
        "mmHg",
        "kg/m2",
        "lbs",
        "ug/g",
        "µg/g",
        "μg/g",
        "mcg/g stool",
        "ug hb/g stool",
        "mg/g creat",
        "10*3/uL",
        "x10E3/uL",
        "10^9/L",
        "K/uL",
        "mIU/L",
        "uIU/mL",
        "IU/mL",
        "mmol/L",
        "mEq/L",
        "{INR}",
        "{score}",
        "s",
        "copies/mL",
        "ng/mL FEU",
    ] {
        assert_eq!(one(unit), (Some(json!(unit)), 0), "{unit}");
    }
    for text in [
        "Jane Doe",
        "Testa",
        "01/10/2025",
        "2025-01-10",
        "Jan 10 2025",
        "MRN 123456",
        "123456789",
        "10",
        "555-0100",
        "jane@example.org",
        "12 Main St",
        "mg 123456",
        "DOB 1960",
    ] {
        assert_eq!(one(text), (None, 1), "{text}");
    }
}
