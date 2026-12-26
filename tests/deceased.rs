//! `deceased`: read without `--keep`, as yes or no; a date of death is
//! never written.

use cdq_pseudonym::{deidentify_with, to_csv, Crosswalk, Options};
use chrono::NaiveDate;

fn d(s: &str) -> NaiveDate {
    NaiveDate::parse_from_str(s, "%Y-%m-%d").unwrap()
}

#[test]
fn deceased_is_yes_or_no_never_a_date() {
    for (header, keep) in [
        ("deceased", vec![]),
        ("Is Deceased", vec![]),
        ("patient_deceased", vec!["patient_deceased".to_string()]),
        ("deceased_flag", vec!["deceased".to_string()]),
    ] {
        // Yes on any row; no; a date of death; blank.
        let extract = format!(
            "mrn,event_type,event_date,{header}\n\
             SYN-1,visit,2025-01-10,no\nSYN-1,visit,2025-02-10,Yes\n\
             SYN-2,visit,2025-01-10,N\nSYN-3,visit,2025-01-10,2025-03-04\n\
             SYN-4,visit,2025-01-10,\n"
        );
        let out = deidentify_with(
            extract.as_bytes(),
            b',',
            &mut Crosswalk::new(),
            Some(d("2025-12-01")),
            d("2026-01-01"),
            Options {
                keep,
                ..Options::default()
            },
        )
        .unwrap();
        let died: Vec<bool> = out.request["patients"]
            .as_array()
            .unwrap()
            .iter()
            .map(|p| p["patient_context"]["deceased"] == true)
            .collect();
        assert_eq!(died, [true, false, false, false], "{header}");
        assert_eq!(out.report.deceased_dropped, 1);
        assert!(out.report.columns_dropped.is_empty(), "{header}");
        let csv = String::from_utf8(to_csv(&out.request).unwrap()).unwrap();
        let mut r = csv::Reader::from_reader(csv.as_bytes());
        let i = r
            .headers()
            .unwrap()
            .iter()
            .position(|h| h == "deceased")
            .unwrap();
        let cells: Vec<String> = r.records().map(|x| x.unwrap()[i].into()).collect();
        assert_eq!(cells, ["yes", "yes", "", "", ""]);
        assert!(!csv.contains("03-04") && !out.request.to_string().contains("03-04"));
    }
}
