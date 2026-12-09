//! End to end on synthetic data: de-identify, check nothing identifying is
//! left, reuse the crosswalk, re-match a CDQ-shaped response.

use cdq_pseudonym::{deidentify, rematch_csv, rematch_json, to_csv, Crosswalk};
use chrono::NaiveDate;
use serde_json::{json, Value};

fn d(s: &str) -> NaiveDate {
    NaiveDate::parse_from_str(s, "%Y-%m-%d").unwrap()
}

const EXTRACT: &str = "\
MRN,First Name,Last Name,DOB,Address,Phone,event_type,event_date,event_code,result_value,scheduled_date,communication_date,plan_type,sex,provider,notes,pathway_name,assigned_since
SYN-0001,Testa,Example,1931-06-15,1 Synthetic Way,555-010-0100,diagnosis,2025-01-10,E11.9,,,,medicare,F,Dr Synthetic,seen today,Chronic Diabetes Management,2025-01-10
SYN-0001,Testa,Example,1931-06-15,1 Synthetic Way,555-010-0100,lab,01/25/2025,4548-4,8.1,,2025-01-28,medicare,F,,,,
SYN-0001,Testa,Example,1931-06-15,1 Synthetic Way,555-010-0100,lab,2025-02-01,4548-4,call me at 555-010-0100 about this,,,medicare,F,,,,
SYN-0002,Sample,Person,1970-12-31,2 Synthetic Ave,555-010-0101,procedure,2025-03-01,27447,,2025-05-20,,commercial,M,,,,
SYN-0002,Sample,Person,1970-12-31,2 Synthetic Ave,555-010-0101,encounter,not a date,99213,,,,commercial,M,,,,
";

#[test]
fn extract_is_de_identified_and_rematched() {
    let mut key = Crosswalk::new();
    let out = deidentify(
        EXTRACT.as_bytes(),
        b',',
        &mut key,
        Some(d("2025-06-30")),
        d("2026-01-01"),
    )
    .unwrap();
    let text = serde_json::to_string(&out.request).unwrap()
        + &String::from_utf8(to_csv(&out.request).unwrap()).unwrap();
    for secret in [
        "SYN-000",
        "Testa",
        "Example",
        "Sample",
        "1931",
        "1970",
        "Synthetic",
        "555-010",
        "2025-",
        "01/25",
        "seen today",
    ] {
        assert!(!text.contains(secret), "{secret} left in the output");
    }
    let r = &out.report;
    assert_eq!((r.rows, r.patients, r.new_patients, r.events), (5, 2, 2, 4));
    assert_eq!((r.rows_bad_date, r.results_dropped), (1, 1));
    for c in [
        "First Name",
        "Last Name",
        "Address",
        "Phone",
        "provider",
        "notes",
    ] {
        assert!(r.columns_dropped.iter().any(|x| x == c), "{c} not dropped");
    }

    let p0 = &out.request["patients"][0];
    let id0 = p0["patient_id"].as_str().unwrap().to_string();
    assert_eq!(p0["index_year"], 2025);
    assert_eq!(p0["as_of_day_offset"], 171);
    assert_eq!(p0["patient_context"]["patient_age"], "90+");
    assert_eq!(p0["prior_assignments"][0]["assigned_since_day_offset"], 0);
    let ev = &p0["events"];
    assert_eq!(
        (
            ev[1]["day_offset"].clone(),
            ev[1]["communication_day_offset"].clone()
        ),
        (json!(15), json!(18))
    );
    assert!(ev[2].get("result_value").is_none(), "free-text result kept");
    let p1 = &out.request["patients"][1];
    assert_eq!(p1["patient_context"]["patient_age"], 54);
    assert_eq!(p1["events"][0]["scheduled_day_offset"], 80);

    // A later extract with the same crosswalk: same pseudonym, same index.
    let bytes = key.to_bytes(Some("synthetic test passphrase")).unwrap();
    let mut again = Crosswalk::from_bytes(&bytes, Some("synthetic test passphrase")).unwrap();
    let later = "mrn,event_type,event_date,event_code\nSYN-0001,lab,2025-09-01,4548-4\nSYN-0003,lab,2025-09-02,4548-4\n";
    let out2 = deidentify(later.as_bytes(), b',', &mut again, None, d("2026-01-01")).unwrap();
    assert_eq!(out2.request["patients"][0]["patient_id"], id0.as_str());
    assert_eq!(out2.request["patients"][0]["events"][0]["day_offset"], 234);
    assert_eq!(out2.report.new_patients, 1);
    assert_eq!(again.len(), 3);

    // CDQ's answer, re-matched locally.
    let mut response = json!({
        "as_of_date": null, "date_mode": "day_offset",
        "deviations": [{"patient_id": id0, "expected_day_offset": 90, "actual_day_offset": null, "days_variance": null}],
        "step_statuses": [{"patient_id": id0, "actual_day_offset": 15, "trigger_day_offset": 0},
                          {"patient_id": "pid_00000000000000000000000000000000", "actual_day_offset": 1}]
    });
    let m = rematch_json(&mut response, &again);
    assert_eq!((m.rows, m.matched, m.unknown), (3, 2, 1));
    let s = &response["step_statuses"][0];
    assert_eq!(s["mrn"], "SYN-0001");
    assert_eq!(s["actual_date"], "2025-01-25");
    assert_eq!(s["trigger_date"], "2025-01-10");
    assert_eq!(response["deviations"][0]["expected_date"], "2025-04-10");
    assert_eq!(response["step_statuses"][1].get("mrn"), None::<&Value>);

    let csv = format!(
        "patient_id,step_name,actual_day_offset,status\n{id0},HbA1c,15,COMPLETE\nother,X,,DUE\n"
    );
    let (bytes, m) = rematch_csv(csv.as_bytes(), &again).unwrap();
    let text = String::from_utf8(bytes).unwrap();
    assert_eq!(m.matched, 1);
    assert!(text.starts_with("patient_id,mrn,step_name,actual_day_offset,actual_date,status\n"));
    assert!(text.contains(&format!("{id0},SYN-0001,HbA1c,15,2025-01-25,COMPLETE")));
}

#[test]
fn appointment_ids_get_stand_ins_and_come_back() {
    let extract = "\
mrn,event_type,event_date,event_code,scheduled_date,Appt ID,appointment_status
SYN-0001,procedure,2025-01-05,27447,2025-03-01,APPT-1001,scheduled
SYN-0001,procedure,2025-01-20,27447,2025-03-15,APPT-1001,rescheduled
SYN-0001,encounter,2025-02-01,99213,,APPT-1002,completed
SYN-0002,procedure,2025-01-07,66984,2025-02-10,APPT-2001,cancelled
";
    let mut key = Crosswalk::new();
    let out = deidentify(
        extract.as_bytes(),
        b',',
        &mut key,
        Some(d("2025-06-30")),
        d("2026-01-01"),
    )
    .unwrap();
    assert_eq!(out.report.new_appointments, 3);
    let json = serde_json::to_string(&out.request).unwrap();
    let csv = String::from_utf8(to_csv(&out.request).unwrap()).unwrap();
    for text in [&json, &csv] {
        assert!(
            !text.contains("APPT-"),
            "an appointment ID left in the output"
        );
    }
    let ev = &out.request["patients"][0]["events"];
    let a0 = ev[0]["appointment_id"].as_str().unwrap();
    assert!(a0.starts_with("apt_") && a0.len() == 36);
    // The same appointment, the same stand-in; another, another.
    assert_eq!(ev[1]["appointment_id"], a0);
    assert_ne!(ev[2]["appointment_id"], a0);
    // Statuses pass through as written.
    assert_eq!(ev[1]["appointment_status"], "rescheduled");
    assert_eq!(
        out.request["patients"][1]["events"][0]["appointment_status"],
        "cancelled"
    );
    assert!(csv
        .lines()
        .next()
        .unwrap()
        .ends_with(",appointment_id,appointment_status"));

    // The key keeps the stand-ins: a later extract reuses them.
    let bytes = key.to_bytes(Some("synthetic test passphrase")).unwrap();
    assert!(!String::from_utf8_lossy(&bytes).contains("APPT-"));
    let mut again = Crosswalk::from_bytes(&bytes, Some("synthetic test passphrase")).unwrap();
    let later = "mrn,event_type,event_date,event_code,appointment_id\nSYN-0001,encounter,2025-02-01,99213,APPT-1002\n";
    let out2 = deidentify(later.as_bytes(), b',', &mut again, None, d("2026-01-01")).unwrap();
    assert_eq!(
        out2.request["patients"][0]["events"][0]["appointment_id"],
        ev[2]["appointment_id"]
    );
    assert_eq!(out2.report.new_appointments, 0);

    // Re-matching restores the original IDs, in JSON and CSV.
    let mut response = json!({"rows": [{"patient_id": out.request["patients"][0]["patient_id"],
                                          "appointment_id": a0}]});
    rematch_json(&mut response, &again);
    assert_eq!(response["rows"][0]["original_appointment_id"], "APPT-1001");
    assert_eq!(response["rows"][0]["mrn"], "SYN-0001");
    let (bytes, _) = rematch_csv(csv.as_bytes(), &again).unwrap();
    let back = String::from_utf8(bytes).unwrap();
    assert!(back.contains("appointment_id,original_appointment_id,appointment_status"));
    for orig in ["APPT-1001", "APPT-1002", "APPT-2001"] {
        assert!(back.contains(orig), "{orig} not restored");
    }
}
