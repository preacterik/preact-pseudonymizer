//! De-identify an event-level health data extract: one row per clinical
//! event. The output follows the CDQ upload format (CDQ API guide, "Upload
//! ↔ API field mapping").
//!
//! Kept, with the patient ID replaced by its pseudonym and dates by day
//! offsets: event type, code, code system, encounter type, short results
//! and their units, days' supply (a whole number from 1 to 365), sex, plan
//! type, whether the patient has died (yes or no, never the date), problem
//! list (active problems in `active_diagnoses`,
//! resolved, inactive or historical ones in `history_diagnoses`, by the
//! problem-list status column), social-needs flags, assigned pathway and
//! status, and provider type, specialty, department and referred-to
//! specialty (not patient identifiers; CDQ reads them at analysis time;
//! left out with [`Options::drop_specialty_columns`]). Turned into an age:
//! date of birth. Dropped: every other column
//! (names, addresses, phone numbers, a column named `provider`, which
//! usually holds clinicians' names, NPIs, notes and anything unrecognized),
//! and results that look like free text or hold an identifier, except
//! columns named in [`Options::keep`], which are copied unchanged onto each
//! event (never an identifier or date column: see [`keep_refusal`]).
//!
//! An appointment ID (`appointment_id`) is replaced by a random stand-in
//! kept in the crosswalk (`apt_` + 32 hex digits; the same appointment ID
//! always gets the same stand-in), and its status (`appointment_status`) is
//! kept as it is.
//!
//! Dates become whole days from the patient's index date (the first event
//! the first time the patient is seen; then kept in the crosswalk so
//! later extracts use the same frame), with `as_of_day_offset` for the
//! evaluation date and `index_year` for the index date's year.

use std::collections::{BTreeMap, HashMap};

use chrono::{Datelike, NaiveDate};
use serde_json::{json, Map, Value};

use crate::crosswalk::{Crosswalk, KeyError};

/// Columns read, by role; matched case-insensitively with spaces, dots and
/// dashes as underscores.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
enum Col {
    Mrn,
    EventType,
    EventDate,
    EventCode,
    CodeSystem,
    EncounterType,
    ProviderType,
    Specialty,
    Department,
    ReferredToSpecialty,
    Result,
    ResultUnit,
    DaysSupply,
    Scheduled,
    Communication,
    Referral,
    Dob,
    Age,
    Sex,
    Deceased,
    Plan,
    Problems,
    Food,
    Housing,
    Transport,
    Isolation,
    Financial,
    Pathway,
    Status,
    AssignedSince,
    AppointmentId,
    AppointmentStatus,
    Order,
    History,
    ProblemStatus,
    GenericStatus,
}

const ALIASES: &[(Col, &[&str])] = &[
    (
        Col::Mrn,
        &[
            "mrn",
            "medical_record_number",
            "patient_id",
            "patientid",
            "patient",
            "person_id",
            "id",
        ],
    ),
    (
        Col::EventType,
        &["event_type", "type", "record_type", "event_category"],
    ),
    (
        Col::EventDate,
        &[
            "event_date",
            "date",
            "service_date",
            "encounter_date",
            "event_dt",
            "date_of_service",
        ],
    ),
    (
        Col::EventCode,
        &[
            "event_code",
            "code",
            "dx_code",
            "procedure_code",
            "icd_code",
            "cpt_code",
            "hcpcs_code",
        ],
    ),
    (
        Col::CodeSystem,
        &[
            "event_code_system",
            "code_system",
            "coding_system",
            "code_type",
        ],
    ),
    (
        Col::EncounterType,
        &["encounter_type", "visit_type", "setting", "visit_setting"],
    ),
    // Not `provider`: in real extracts that column holds clinicians' names.
    (
        Col::ProviderType,
        &[
            "provider_type",
            "clinician_type",
            "provider_role",
            "credential",
        ],
    ),
    (
        Col::Specialty,
        &[
            "specialty",
            "provider_specialty",
            "taxonomy",
            "taxonomy_code",
            "rendering_taxonomy",
            "specialty_code",
        ],
    ),
    (
        Col::Department,
        &["department", "dept", "clinic", "service_line"],
    ),
    (
        Col::ReferredToSpecialty,
        &[
            "referred_to_specialty",
            "referral_specialty",
            "referred_specialty",
            "referred_to",
        ],
    ),
    (
        Col::Result,
        &[
            "result_value",
            "value",
            "lab_value",
            "result",
            "test_result",
        ],
    ),
    (
        Col::ResultUnit,
        &[
            "result_unit",
            "result_units",
            "lab_unit",
            "unit_of_measure",
            "uom",
        ],
    ),
    // The days' supply of a medication row: a whole number from 1 to 365
    // (see [`days_supply`]).
    (
        Col::DaysSupply,
        &[
            "days_supply",
            "dayssupply",
            "supply_days",
            "days_supplied",
            "day_supply",
        ],
    ),
    (
        Col::Scheduled,
        &[
            "scheduled_date",
            "scheduled_for",
            "procedure_scheduled_date",
            "surgery_date_scheduled",
        ],
    ),
    (
        Col::Communication,
        &[
            "communication_date",
            "result_communicated_date",
            "results_communicated_date",
            "date_communicated",
        ],
    ),
    (
        Col::Referral,
        &["referral_date", "date_referred", "referred_date"],
    ),
    (Col::Order, &["order_date", "date_ordered", "ordered_date"]),
    (
        Col::Dob,
        &["date_of_birth", "dob", "birth_date", "birthdate"],
    ),
    (Col::Age, &["patient_age", "age"]),
    (Col::Sex, &["patient_sex", "sex", "gender"]),
    // Yes or no; never the date of death (see [`died`]).
    (
        Col::Deceased,
        &[
            "deceased",
            "is_deceased",
            "patient_deceased",
            "deceased_flag",
        ],
    ),
    (Col::Plan, &["plan_type", "insurance_type", "payer_type"]),
    (
        Col::Problems,
        &[
            "active_diagnoses",
            "problem_list",
            "active_problems",
            "problems",
        ],
    ),
    (Col::Food, &["sdoh_food_insecurity", "food_insecurity"]),
    (
        Col::Housing,
        &["sdoh_housing_instability", "housing_instability"],
    ),
    (Col::Transport, &["sdoh_transportation", "transportation"]),
    (
        Col::Isolation,
        &["sdoh_social_isolation", "social_isolation"],
    ),
    (
        Col::Financial,
        &["sdoh_financial_strain", "financial_strain"],
    ),
    (
        Col::Pathway,
        &[
            "assigned_pathway",
            "pathway",
            "enrolled_pathway",
            "pathway_name",
        ],
    ),
    (
        Col::Status,
        &["assignment_status", "pathway_status", "enrollment_status"],
    ),
    (
        Col::AssignedSince,
        &[
            "assigned_since",
            "enrollment_date",
            "pathway_start_date",
            "trigger_date",
        ],
    ),
    // The appointment a row belongs to: replaced by a stand-in. Not an
    // encounter or visit number: CDQ refuses those as account numbers.
    (
        Col::AppointmentId,
        &[
            "appointment_id",
            "appointment",
            "appt_id",
            "appointment_number",
        ],
    ),
    // Kept as it is (scheduled, completed, cancelled, rescheduled, no_show).
    // Not `status`: that may be the pathway assignment's.
    (
        Col::AppointmentStatus,
        &["appointment_status", "appt_status", "booking_status"],
    ),
    // Problems the extract already lists as history (resolved, past).
    (
        Col::History,
        &[
            "history_diagnoses",
            "resolved_diagnoses",
            "past_diagnoses",
            "problem_history",
        ],
    ),
    // A problem-list entry's status: active problems go into
    // `active_diagnoses`, resolved, inactive or historical ones into
    // `history_diagnoses` (see [`problem_status`]).
    (
        Col::ProblemStatus,
        &[
            "problem_status",
            "clinical_status",
            "problem_list_status",
            "diagnosis_status",
        ],
    ),
    // A bare `status` column: read as the problem's status on problem-list
    // rows only (on other rows it may be an order's or a visit's).
    (Col::GenericStatus, &["status"]),
];

/// Event types that mark a row as a problem-list entry: its code goes into
/// `active_diagnoses` (when the entry is active) as well as being an event.
const PROBLEM_TYPES: &[&str] = &[
    "problem",
    "problem_list",
    "problem_list_entry",
    "active_problem",
    "diagnosis_list",
];

/// How a problem-list entry's status reads.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum ProblemState {
    /// Resolved, inactive, historical, in remission or entered in error.
    History,
    /// No status, or a word the tool doesn't know: kept as active.
    Unknown,
    /// Active, chronic, recurrence, relapse.
    Active,
}

fn problem_status(status: Option<&str>) -> ProblemState {
    let Some(s) = status else {
        return ProblemState::Unknown;
    };
    let n = norm(s);
    if matches!(
        n.as_str(),
        "active" | "chronic" | "current" | "ongoing" | "recurrence" | "relapse"
    ) {
        ProblemState::Active
    } else if problem_is_inactive(&n) {
        ProblemState::History
    } else {
        ProblemState::Unknown
    }
}

fn problem_is_inactive(n: &str) -> bool {
    matches!(
        n,
        "resolved"
            | "inactive"
            | "historical"
            | "history"
            | "history_of"
            | "past"
            | "past_history"
            | "remission"
            | "in_remission"
            | "entered_in_error"
            | "refuted"
            | "ruled_out"
            | "deleted"
            | "removed"
            | "discontinued"
            | "cancelled"
            | "canceled"
    )
}

fn norm(h: &str) -> String {
    h.trim_start_matches('\u{feff}')
        .trim()
        .to_lowercase()
        .chars()
        .map(|c| if matches!(c, ' ' | '.' | '-') { '_' } else { c })
        .collect()
}

fn is_na(v: &str) -> bool {
    matches!(v.trim(), "" | "NA" | "N/A" | "null" | "NULL")
}

/// ISO (`2026-03-05`, `2026-3-5`), `2026/03/05`, or US month first
/// (`03/05/2026`); a date-time's date part.
pub fn parse_date(raw: &str) -> Option<NaiveDate> {
    let t = raw.trim();
    let t = if t.len() > 10
        && t.as_bytes()
            .get(10)
            .is_some_and(|b| *b == b'T' || *b == b' ')
    {
        &t[..10]
    } else {
        t
    };
    let parts: Vec<&str> = t.split(['-', '/']).collect();
    if parts.len() != 3
        || parts
            .iter()
            .any(|p| p.is_empty() || !p.bytes().all(|b| b.is_ascii_digit()))
    {
        return None;
    }
    let (y, m, d) = if parts[0].len() == 4 {
        (parts[0], parts[1], parts[2])
    } else if t.contains('/') && parts[2].len() == 4 {
        (parts[2], parts[0], parts[1])
    } else {
        return None;
    };
    NaiveDate::from_ymd_opt(y.parse().ok()?, m.parse().ok()?, d.parse().ok()?)
}

/// `as_of - dob` in whole years.
fn age_on(dob: NaiveDate, as_of: NaiveDate) -> i64 {
    let before = (as_of.month(), as_of.day()) < (dob.month(), dob.day());
    ((as_of.year() - dob.year()) as i64 - before as i64).max(0)
}

/// Whole years, with 90 and over as `"90+"` (Safe Harbor).
fn age_value(age: i64) -> Value {
    if age >= 90 {
        Value::String("90+".into())
    } else {
        Value::from(age)
    }
}

/// A result kept only when short and coded: numbers, words like
/// "positive", a few tokens. Free text, and anything that looks like an
/// e-mail, URL or phone number, is dropped.
fn keep_result(v: &str) -> bool {
    let t = v.trim();
    let words = t.split_whitespace().count();
    let digits = t.bytes().filter(u8::is_ascii_digit).count();
    !(t.chars().count() > 40
        || words > 4
        || t.contains('@')
        || t.to_ascii_lowercase().contains("http")
        || t.to_ascii_lowercase().contains("www.")
        || (digits >= 7 && t.chars().any(|c| matches!(c, '-' | '(' | ')' | ' '))))
}

/// A result's unit, kept only when every word in it is part of a lab or
/// vital-sign unit ("pg/mL", "mL/min/1.73m2", "mm[Hg]", "% predicted"): a
/// name, date or ID in the column never passes.
fn keep_unit(v: &str) -> bool {
    const PARTS: &[&str] = &[
        // Amounts, volumes, lengths, times.
        "kg",
        "g",
        "gm",
        "mg",
        "ug",
        "mcg",
        "µg",
        "μg",
        "ng",
        "pg",
        "fg",
        "lb",
        "lbs",
        "oz",
        "l",
        "dl",
        "ml",
        "ul",
        "µl",
        "μl",
        "fl",
        "cc",
        "m",
        "cm",
        "mm",
        "um",
        "in",
        "ft",
        "s",
        "sec",
        "min",
        "h",
        "hr",
        "d",
        "day",
        "wk",
        "mo",
        "yr",
        "cel",
        "degc",
        "degf",
        // Moles, activity, counts, pressure.
        "mol",
        "mmol",
        "umol",
        "µmol",
        "μmol",
        "nmol",
        "pmol",
        "eq",
        "meq",
        "osm",
        "mosm",
        "iu",
        "miu",
        "uiu",
        "µiu",
        "μiu",
        "kiu",
        "u",
        "mu",
        "k",
        "ku",
        "cfu",
        "copies",
        "cells",
        "cell",
        "thou",
        "mil",
        "million",
        "hg",
        "mmhg",
        "kpa",
        "bpm",
        "beats",
        "breaths",
        // Counts written as powers ("10*3/uL", "x10E3/uL").
        "x",
        "e",
        "x10e",
        // Percents, ratios and scores.
        "%",
        "percent",
        "pct",
        "predicted",
        "pred",
        "of",
        "ratio",
        "index",
        "inr",
        "score",
        "points",
        "units",
        "unit",
        "hpf",
        "lpf",
        // What it is per.
        "per",
        "creat",
        "creatinine",
        "cr",
        "crea",
        "stool",
        "feces",
        "hb",
        "hgb",
        "ddu",
        "feu",
        "gfr",
    ];
    const NUMBERS: &[&str] = &[
        "1", "2", "3", "6", "9", "10", "12", "24", "73", "100", "1000",
    ];
    if v.trim().chars().count() > 24 {
        return false;
    }
    let kind = |c: char| {
        if c.is_ascii_digit() {
            1
        } else if c.is_alphabetic() || matches!(c, '%' | 'µ') {
            2
        } else {
            0
        }
    };
    let t = v.trim().to_lowercase();
    let runs: Vec<&str> = t
        .split(|c: char| kind(c) == 0)
        .flat_map(|w| {
            let at = w
                .char_indices()
                .zip(w.chars().skip(1))
                .filter(|((_, a), b)| kind(*a) != kind(*b) || *a == '%')
                .map(|((i, a), _)| i + a.len_utf8());
            let ends: Vec<usize> = at.chain([w.len()]).collect();
            let mut from = 0;
            ends.into_iter()
                .map(|e| &w[std::mem::replace(&mut from, e)..e])
                .collect::<Vec<_>>()
        })
        .filter(|w| !w.is_empty())
        .collect();
    let digits: usize = runs
        .iter()
        .filter(|w| kind(w.chars().next().unwrap_or(' ')) == 1)
        .map(|w| w.len())
        .sum();
    digits <= 5
        && runs.iter().any(|w| PARTS.contains(w))
        && runs
            .iter()
            .all(|w| PARTS.contains(w) || NUMBERS.contains(w))
}

/// A days' supply cell as CDQ reads it: a whole number of days from 1 to 365
/// ("90", "90.0"); `None` for anything else (text, 0, over a year).
fn days_supply(v: &str) -> Option<i64> {
    let n: f64 = v.trim().parse().ok()?;
    (n.is_finite() && n.fract() == 0.0 && (1.0..=365.0).contains(&n)).then_some(n as i64)
}

/// A deceased cell: yes or no as CDQ reads it, `None` for anything else (a
/// date of death above all, which is an identifier).
fn died(v: &str) -> Option<bool> {
    match v.trim().to_lowercase().as_str() {
        "1" | "1.0" | "true" | "t" | "yes" | "y" | "positive" | "deceased" | "dead" | "died"
        | "expired" => Some(true),
        "0" | "0.0" | "false" | "f" | "no" | "n" | "negative" | "alive" | "living" => Some(false),
        _ => None,
    }
}

/// Columns [`Options::keep`] may name although the tool reads them: it once
/// dropped them, and `--keep` was the way to send them. Naming one changes
/// nothing: its values are checked as on any run.
const KEEP_ALLOWED: [Col; 3] = [Col::DaysSupply, Col::ResultUnit, Col::Deceased];

/// The [`KEEP_ALLOWED`] column a (normalized) name stands for.
fn keep_allowed(n: &str) -> Option<Col> {
    ALIASES
        .iter()
        .find(|(c, a)| KEEP_ALLOWED.contains(c) && a.contains(&n))
        .map(|(c, _)| *c)
}

/// The provider columns, kept as they are: (role, output field).
const PROVIDER_COLS: [(Col, &str); 4] = [
    (Col::ProviderType, "provider_type"),
    (Col::Specialty, "specialty"),
    (Col::Department, "department"),
    (Col::ReferredToSpecialty, "referred_to_specialty"),
];

/// The fields a de-identified event can have (besides kept columns).
const EVENT_KEYS: &[&str] = &[
    "event_type",
    "day_offset",
    "event_code",
    "event_code_system",
    "encounter_type",
    "provider_type",
    "specialty",
    "department",
    "referred_to_specialty",
    "result_value",
    "result_unit",
    "days_supply",
    "scheduled_day_offset",
    "communication_day_offset",
    "referral_day_offset",
    "order_day_offset",
    "appointment_id",
    "appointment_status",
];

/// Other names the tool writes (JSON fields, CSV columns, and `mrn`, which
/// re-matching adds); a kept column can't take one of them.
const OTHER_OUTPUT_KEYS: &[&str] = &[
    "client_id",
    "pathway_ids",
    "patients",
    "patient_id",
    "index_year",
    "as_of_day_offset",
    "patient_context",
    "prior_assignments",
    "events",
    "open_sdoh_flags",
    "pathway_name",
    "mrn",
    "original_appointment_id",
];

/// Choices for a run.
#[derive(Debug, Clone, Default)]
pub struct Options {
    /// Leave out provider type, specialty, department and referred-to
    /// specialty altogether (default: keep them as they are).
    pub drop_specialty_columns: bool,
    /// Columns the tool doesn't recognize to copy unchanged onto each
    /// event, under their own names (matched like every column name). The
    /// run fails if one is missing from the extract, or is an identifier or
    /// date column ([`keep_refusal`]). Days' supply, result unit and deceased
    /// columns may be named, but are read and checked as always, not copied.
    pub keep: Vec<String>,
}

/// Why a column can't be kept with [`Options::keep`], or `None` if it can.
/// `name` is matched like every column name: case-insensitively, with
/// spaces, dots and dashes read as underscores. This only reads the name;
/// a kept column whose values look like dates is refused while reading the
/// extract.
pub fn keep_refusal(name: &str) -> Option<&'static str> {
    let n = norm(name);
    let t: Vec<&str> = n.split('_').filter(|s| !s.is_empty()).collect();
    let c: String = t.concat();
    let has = |ws: &[&str]| ws.iter().any(|w| t.contains(w));
    let sub = |ws: &[&str]| ws.iter().any(|w| c.contains(w));
    let alias_of = |cols: &[Col]| {
        ALIASES
            .iter()
            .any(|(col, a)| cols.contains(col) && a.contains(&n.as_str()))
    };
    if alias_of(&[Col::Mrn]) || sub(&["mrn", "medicalrecord", "socialsecurity"]) || has(&["ssn"]) {
        return Some("it holds a patient identifier (the tool replaces the patient ID with a pseudonym and drops other identifiers)");
    }
    if alias_of(&[Col::AppointmentId]) {
        return Some("it holds appointment IDs (the tool replaces them with stand-ins; name the column appointment_id)");
    }
    if alias_of(&[Col::Dob]) || sub(&["birth"]) || has(&["dob"]) {
        return Some("it holds dates of birth (the tool turns them into ages)");
    }
    if alias_of(&[
        Col::EventDate,
        Col::Scheduled,
        Col::Communication,
        Col::Referral,
        Col::Order,
        Col::AssignedSince,
    ]) || sub(&["date", "timestamp"])
        || has(&["dt", "dttm"])
    {
        return Some("it holds dates (the tool turns dates into day offsets or drops them)");
    }
    if n == "provider" {
        return Some("a column named provider usually holds clinicians' names");
    }
    if n == "name"
        || has(&["fname", "lname"])
        || sub(&[
            "firstname",
            "lastname",
            "middlename",
            "fullname",
            "surname",
            "givenname",
            "familyname",
            "maidenname",
            "nickname",
        ])
        || (sub(&["name"])
            && sub(&[
                "patient",
                "provider",
                "physician",
                "doctor",
                "clinician",
                "attending",
                "member",
                "person",
                "contact",
                "guarantor",
                "subscriber",
                "guardian",
                "mother",
                "father",
                "emergency",
                "preferred",
                "legal",
                "referring",
                "ordering",
                "rendering",
                "nurse",
                "pcp",
            ]))
    {
        return Some("it holds names");
    }
    if sub(&["address", "street", "zip", "postal", "postcode"])
        || has(&["addr", "addr1", "addr2", "city", "county"])
    {
        return Some("it holds addresses or parts of them");
    }
    if sub(&["phone", "fax"]) || has(&["mobile", "cell", "tel"]) {
        return Some("it holds phone or fax numbers");
    }
    if sub(&["email"]) || has(&["mail"]) {
        return Some("it holds email addresses");
    }
    if sub(&["npi"]) {
        return Some("it holds NPI numbers");
    }
    if keep_allowed(&n).is_some() {
        return None;
    }
    if ALIASES.iter().any(|(_, a)| a.contains(&n.as_str())) {
        return Some("the tool already reads a column of this name (see the column table in the README); --keep is only for columns it doesn't recognize");
    }
    if EVENT_KEYS.contains(&n.as_str())
        || OTHER_OUTPUT_KEYS.contains(&n.as_str())
        || CSV_COLS.contains(&n.as_str())
        || n.ends_with("_day_offset")
    {
        return Some("the tool writes a field of this name");
    }
    None
}

/// What the run did, in counts (no values).
#[derive(Debug, Clone, Default, PartialEq, Eq, serde::Serialize)]
pub struct Report {
    pub rows: u64,
    pub patients: u64,
    pub new_patients: u64,
    /// Appointment IDs seen for the first time (given a new stand-in).
    pub new_appointments: u64,
    pub events: u64,
    pub rows_without_patient: u64,
    pub rows_without_date: u64,
    pub rows_bad_date: u64,
    pub results_dropped: u64,
    /// Days' supply cells that aren't a whole number from 1 to 365.
    pub days_supply_dropped: u64,
    /// Result units that aren't a known unit.
    pub units_dropped: u64,
    /// Deceased cells that aren't yes or no (a date of death).
    pub deceased_dropped: u64,
    pub assigned_since_unreadable: u64,
    /// Problem-list codes (per patient) whose status says active: in
    /// `active_diagnoses`.
    pub problems_active: u64,
    /// Problem-list codes every entry of which is resolved, inactive or
    /// historical: in `history_diagnoses`, not `active_diagnoses`.
    pub problems_history: u64,
    /// Problem-list codes with no status, or one the tool doesn't know:
    /// kept in `active_diagnoses`.
    pub problems_status_unknown: u64,
    /// Column names dropped (never their values).
    pub columns_dropped: Vec<String>,
    /// Column names copied unchanged ([`Options::keep`]), as written in the
    /// extract.
    pub columns_kept: Vec<String>,
    pub as_of: String,
}

#[derive(Debug)]
pub enum DeidError {
    NoColumn(&'static str),
    Csv(String),
    Key(KeyError),
    NoDates,
    /// A column [`Options::keep`] can't keep: (name, why).
    KeepRefused(String, String),
    /// A column [`Options::keep`] names that the extract doesn't have.
    KeepMissing(String),
}

impl std::fmt::Display for DeidError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            DeidError::NoColumn(c) => write!(f, "the extract has no {c} column"),
            DeidError::Csv(m) => write!(f, "the extract couldn't be read: {m}"),
            DeidError::Key(e) => write!(f, "{e}"),
            DeidError::NoDates => write!(f, "no readable event dates: give --as-of"),
            DeidError::KeepRefused(c, why) => write!(f, "can't keep the column \"{c}\": {why}"),
            DeidError::KeepMissing(c) => {
                write!(
                    f,
                    "can't keep the column \"{c}\": the extract has no column of that name"
                )
            }
        }
    }
}

impl std::error::Error for DeidError {}

/// One event: its date; its other dates (scheduled, communication,
/// referral, order); and the fields kept as they are.
struct Event {
    date: NaiveDate,
    scheduled: Option<NaiveDate>,
    communication: Option<NaiveDate>,
    referral: Option<NaiveDate>,
    order: Option<NaiveDate>,
    fields: Map<String, Value>,
}

#[derive(Default)]
struct Patient {
    ctx: BTreeMap<Col, String>,
    events: Vec<Event>,
    /// Problem-list codes in order of first appearance, each with the
    /// most active state any entry for it has.
    problems: Vec<(String, ProblemState)>,
    /// Any row says the patient has died.
    deceased: bool,
}

impl Patient {
    fn problem(&mut self, code: &str, state: ProblemState) {
        let code = code.trim().to_uppercase();
        if code.is_empty() {
            return;
        }
        match self.problems.iter_mut().find(|(c, _)| *c == code) {
            Some((_, s)) => *s = (*s).max(state),
            None => self.problems.push((code, state)),
        }
    }
}

pub struct Output {
    /// The CDQ batch request body (fill in `client_id` and `pathway_ids`).
    pub request: Value,
    pub report: Report,
}

/// De-identify a delimited extract. `as_of` is the evaluation date (the
/// extract date); without it, the latest event date on or before `today`,
/// as CDQ itself would choose. New patients are added to `key`.
pub fn deidentify(
    input: &[u8],
    delimiter: u8,
    key: &mut Crosswalk,
    as_of: Option<NaiveDate>,
    today: NaiveDate,
) -> Result<Output, DeidError> {
    deidentify_with(input, delimiter, key, as_of, today, Options::default())
}

/// Which column holds each role.
fn columns(headers: &[String], options: &Options) -> HashMap<Col, usize> {
    let normed: Vec<String> = headers.iter().map(|h| norm(h)).collect();
    let mut idx: HashMap<Col, usize> = HashMap::new();
    for (col, aliases) in ALIASES {
        if options.drop_specialty_columns && PROVIDER_COLS.iter().any(|(c, _)| c == col) {
            continue;
        }
        if let Some(i) = aliases
            .iter()
            .find_map(|a| normed.iter().position(|h| h == a))
        {
            idx.insert(*col, i);
        }
    }
    idx
}

/// [`deidentify`] with [`Options`].
pub fn deidentify_with(
    input: &[u8],
    delimiter: u8,
    key: &mut Crosswalk,
    as_of: Option<NaiveDate>,
    today: NaiveDate,
    options: Options,
) -> Result<Output, DeidError> {
    let mut rdr = csv::ReaderBuilder::new()
        .delimiter(delimiter)
        .flexible(true)
        .from_reader(input);
    let headers: Vec<String> = rdr
        .headers()
        .map_err(|e| DeidError::Csv(e.to_string()))?
        .iter()
        .map(String::from)
        .collect();
    let idx = columns(&headers, &options);
    let kept = kept_columns(&headers, &options.keep, &idx)?;
    let used: Vec<usize> = idx
        .values()
        .copied()
        .chain(kept.iter().map(|(i, _)| *i))
        .collect();
    let mut report = Report {
        columns_kept: kept.iter().map(|(_, h)| h.clone()).collect(),
        columns_dropped: headers
            .iter()
            .enumerate()
            .filter(|(i, _)| !used.contains(i))
            .map(|(_, h)| h.trim_start_matches('\u{feff}').to_string())
            .collect(),
        ..Report::default()
    };
    if !idx.contains_key(&Col::Mrn) {
        return Err(DeidError::NoColumn(
            "patient identifier (mrn or patient_id)",
        ));
    }
    if !idx.contains_key(&Col::EventDate) {
        return Err(DeidError::NoColumn("event_date"));
    }

    let mut order: Vec<String> = Vec::new();
    let mut patients: HashMap<String, Patient> = HashMap::new();
    for rec in rdr.records() {
        let rec = rec.map_err(|e| DeidError::Csv(e.to_string()))?;
        report.rows += 1;
        for (i, h) in &kept {
            if rec
                .get(*i)
                .is_some_and(|v| !is_na(v) && parse_date(v).is_some())
            {
                return Err(DeidError::KeepRefused(
                    h.clone(),
                    format!("it holds dates (row {} has one)", report.rows),
                ));
            }
        }
        let get = |c: Col| {
            idx.get(&c)
                .and_then(|&i| rec.get(i))
                .map(str::trim)
                .filter(|v| !is_na(v))
        };
        let Some(mrn) = get(Col::Mrn) else {
            report.rows_without_patient += 1;
            continue;
        };
        let p = patients.entry(mrn.to_string()).or_insert_with(|| {
            order.push(mrn.to_string());
            Patient::default()
        });
        // Problem-list codes: from the problem-list column, and from the
        // code of a problem-list row; an entry whose status says resolved,
        // inactive or historical is history, not an active problem.
        let is_problem_row =
            get(Col::EventType).is_some_and(|t| PROBLEM_TYPES.contains(&norm(t).as_str()));
        let status = get(Col::ProblemStatus).or_else(|| {
            if is_problem_row {
                get(Col::GenericStatus)
            } else {
                None
            }
        });
        let state = problem_status(status);
        if let Some(v) = get(Col::Problems) {
            for code in v.split([';', '|']) {
                p.problem(code, state);
            }
        }
        if is_problem_row {
            if let Some(code) = get(Col::EventCode) {
                p.problem(code, state);
            }
        }
        if let Some(v) = get(Col::History) {
            for code in v.split([';', '|']) {
                p.problem(code, ProblemState::History);
            }
        }
        for c in [
            Col::Dob,
            Col::Age,
            Col::Sex,
            Col::Plan,
            Col::Food,
            Col::Housing,
            Col::Transport,
            Col::Isolation,
            Col::Financial,
            Col::Pathway,
            Col::Status,
            Col::AssignedSince,
        ] {
            if let Some(v) = get(c) {
                p.ctx.entry(c).or_insert_with(|| v.to_string());
            }
        }
        // Yes on any of the patient's rows.
        if let Some(v) = get(Col::Deceased) {
            match died(v) {
                Some(yes) => p.deceased |= yes,
                None => report.deceased_dropped += 1,
            }
        }
        let scheduled = get(Col::Scheduled).map(parse_date);
        let Some(raw) = get(Col::EventDate) else {
            if scheduled.is_none() {
                report.rows_without_date += 1;
                continue;
            }
            // A booking dated only by its scheduled date.
            if let Some(Some(s)) = scheduled {
                push_event(p, s, Some(s), &get, &kept, &rec, &mut report);
            } else {
                report.rows_bad_date += 1;
            }
            continue;
        };
        let date = match (parse_date(raw), scheduled) {
            (_, Some(None)) => {
                // CDQ drops an event whose scheduled date can't be read.
                report.rows_bad_date += 1;
                continue;
            }
            (Some(d), s) => (d, s.flatten()),
            (None, Some(Some(s))) => (s, Some(s)),
            (None, None) => {
                report.rows_bad_date += 1;
                continue;
            }
        };
        push_event(p, date.0, date.1, &get, &kept, &rec, &mut report);
    }

    let as_of = match as_of {
        Some(d) => d,
        None => patients
            .values()
            .flat_map(|p| p.events.iter())
            .filter(|e| e.scheduled.is_none())
            .map(|e| e.date)
            .filter(|d| *d <= today)
            .max()
            .ok_or(DeidError::NoDates)?,
    };
    report.as_of = as_of.to_string();

    let mut out = Vec::with_capacity(order.len());
    for mrn in &order {
        let p = patients.get_mut(mrn).expect("patient");
        let first = p
            .events
            .iter()
            .map(|e| e.date)
            .chain(p.events.iter().filter_map(|e| e.scheduled))
            .chain(p.events.iter().filter_map(|e| e.order))
            .min()
            .unwrap_or(as_of);
        let (entry, is_new) = key.get_or_insert(mrn, first).map_err(DeidError::Key)?;
        report.new_patients += is_new as u64;
        let entry = entry.clone();
        // Kept so `rematch` can turn CDQ's stand-in dates back into real ones.
        key.set_as_of(mrn, as_of);
        let index = entry.index_date;
        let off = |d: NaiveDate| (d - index).num_days();
        let mut events = Vec::with_capacity(p.events.len());
        for ev in std::mem::take(&mut p.events) {
            let mut e = ev.fields;
            e.insert("day_offset".into(), json!(off(ev.date)));
            // The appointment ID read from the row becomes its stand-in.
            if let Some(Value::String(raw)) = e.get("appointment_id").cloned() {
                let (a, is_new) = key.appointment_or_insert(&raw).map_err(DeidError::Key)?;
                e.insert("appointment_id".into(), json!(a.id));
                report.new_appointments += is_new as u64;
            }
            for (k, d) in [
                ("scheduled_day_offset", ev.scheduled),
                ("communication_day_offset", ev.communication),
                ("referral_day_offset", ev.referral),
                ("order_day_offset", ev.order),
            ] {
                if let Some(d) = d {
                    e.insert(k.into(), json!(off(d)));
                }
            }
            events.push(Value::Object(e));
        }
        report.events += events.len() as u64;
        let mut ctx = Map::new();
        let age = match p.ctx.get(&Col::Age) {
            Some(a) if a.trim() == "90+" => Some(age_value(90)),
            Some(a) => a
                .trim()
                .parse::<f64>()
                .ok()
                .filter(|a| a.is_finite() && *a >= 0.0)
                .map(|a| age_value(a.trunc() as i64)),
            None => p
                .ctx
                .get(&Col::Dob)
                .and_then(|d| parse_date(d))
                .map(|dob| age_value(age_on(dob, as_of))),
        };
        if let Some(a) = age {
            ctx.insert("patient_age".into(), a);
        }
        for (c, k) in [(Col::Sex, "patient_sex"), (Col::Plan, "plan_type")] {
            if let Some(v) = p.ctx.get(&c) {
                ctx.insert(k.into(), json!(v));
            }
        }
        if !p.problems.is_empty() {
            let of = |want: &dyn Fn(ProblemState) -> bool| -> Vec<&str> {
                p.problems
                    .iter()
                    .filter(|(_, s)| want(*s))
                    .map(|(c, _)| c.as_str())
                    .collect()
            };
            let active = of(&|s| s != ProblemState::History);
            let history = of(&|s| s == ProblemState::History);
            for (_, s) in &p.problems {
                match s {
                    ProblemState::Active => report.problems_active += 1,
                    ProblemState::History => report.problems_history += 1,
                    ProblemState::Unknown => report.problems_status_unknown += 1,
                }
            }
            ctx.insert("active_diagnoses".into(), json!(active));
            if !history.is_empty() {
                ctx.insert("history_diagnoses".into(), json!(history));
            }
        }
        if p.deceased {
            ctx.insert("deceased".into(), json!(true));
        }
        let flags: Vec<&str> = [
            (Col::Food, "food_insecurity"),
            (Col::Housing, "housing_instability"),
            (Col::Transport, "transportation"),
            (Col::Isolation, "social_isolation"),
            (Col::Financial, "financial_strain"),
        ]
        .into_iter()
        .filter(|(c, _)| {
            p.ctx
                .get(c)
                .is_some_and(|v| matches!(v.as_str(), "1" | "true" | "TRUE" | "yes" | "YES"))
        })
        .map(|(_, f)| f)
        .collect();
        if !flags.is_empty() {
            ctx.insert("open_sdoh_flags".into(), json!(flags));
        }
        let mut patient = Map::new();
        patient.insert("patient_id".into(), json!(entry.id));
        patient.insert("index_year".into(), json!(index.year()));
        patient.insert("as_of_day_offset".into(), json!(off(as_of)));
        if !ctx.is_empty() {
            patient.insert("patient_context".into(), Value::Object(ctx));
        }
        if let Some(name) = p.ctx.get(&Col::Pathway) {
            let mut a = Map::new();
            a.insert("pathway_name".into(), json!(name));
            if let Some(s) = p.ctx.get(&Col::Status) {
                a.insert("assignment_status".into(), json!(s));
            }
            if let Some(since) = p.ctx.get(&Col::AssignedSince) {
                match parse_date(since) {
                    Some(d) => {
                        a.insert("assigned_since_day_offset".into(), json!(off(d)));
                    }
                    None => report.assigned_since_unreadable += 1,
                }
            }
            patient.insert("prior_assignments".into(), json!([a]));
        }
        patient.insert("events".into(), json!(events));
        out.push(Value::Object(patient));
    }
    report.patients = out.len() as u64;
    Ok(Output {
        request: json!({
            "client_id": "<your CDQ client id>",
            "pathway_ids": [],
            "patients": out,
        }),
        report,
    })
}

/// The columns to keep: (index, name as written), in the order given.
/// Columns the tool reads itself ([`KEEP_ALLOWED`]) aren't among them.
fn kept_columns(
    headers: &[String],
    keep: &[String],
    idx: &HashMap<Col, usize>,
) -> Result<Vec<(usize, String)>, DeidError> {
    let normed: Vec<String> = headers.iter().map(|h| norm(h)).collect();
    let mut kept: Vec<(usize, String)> = Vec::new();
    for k in keep.iter().map(|k| k.trim()).filter(|k| !k.is_empty()) {
        if let Some(why) = keep_refusal(k) {
            return Err(DeidError::KeepRefused(k.to_string(), why.into()));
        }
        if keep_allowed(&norm(k)).is_some_and(|c| idx.contains_key(&c)) {
            continue;
        }
        let i = normed
            .iter()
            .position(|h| *h == norm(k))
            .ok_or_else(|| DeidError::KeepMissing(k.to_string()))?;
        if !kept.iter().any(|(j, _)| *j == i) {
            let name = headers[i].trim_start_matches('\u{feff}').trim().to_string();
            kept.push((i, name));
        }
    }
    Ok(kept)
}

#[allow(clippy::too_many_arguments)]
fn push_event<'a>(
    p: &mut Patient,
    date: NaiveDate,
    scheduled: Option<NaiveDate>,
    get: &impl Fn(Col) -> Option<&'a str>,
    kept: &[(usize, String)],
    rec: &csv::StringRecord,
    report: &mut Report,
) {
    let mut e = Map::new();
    e.insert(
        "event_type".into(),
        json!(get(Col::EventType).unwrap_or("encounter").to_lowercase()),
    );
    for (c, k) in [
        (Col::EventCode, "event_code"),
        (Col::CodeSystem, "event_code_system"),
        (Col::EncounterType, "encounter_type"),
    ] {
        if let Some(v) = get(c) {
            e.insert(k.into(), json!(v));
        }
    }
    for (c, k) in PROVIDER_COLS {
        if let Some(v) = get(c) {
            e.insert(k.into(), json!(v));
        }
    }
    // Replaced by its stand-in when the patient's events are written.
    if let Some(v) = get(Col::AppointmentId) {
        e.insert("appointment_id".into(), json!(v));
    }
    if let Some(v) = get(Col::AppointmentStatus) {
        e.insert("appointment_status".into(), json!(v));
    }
    if let Some(v) = get(Col::Result) {
        if keep_result(v) {
            e.insert("result_value".into(), json!(v));
        } else {
            report.results_dropped += 1;
        }
    }
    // The result's unit ("pg/mL"): a known unit, else left out.
    if let Some(v) = get(Col::ResultUnit) {
        if keep_unit(v) {
            e.insert("result_unit".into(), json!(v));
        } else {
            report.units_dropped += 1;
        }
    }
    // Written as the number read, never as the cell's text.
    if let Some(v) = get(Col::DaysSupply) {
        match days_supply(v) {
            Some(n) => {
                e.insert("days_supply".into(), json!(n));
            }
            None => report.days_supply_dropped += 1,
        }
    }
    let date_of = |c: Col, report: &mut Report| match get(c) {
        Some(v) => match parse_date(v) {
            Some(d) => Some(d),
            None => {
                report.rows_bad_date += 1;
                None
            }
        },
        None => None,
    };
    // Every event carries every kept column, as written ("" when the row
    // has no value), so the CSV columns come out in the order given.
    for (i, name) in kept {
        e.insert(name.clone(), json!(rec.get(*i).unwrap_or("")));
    }
    let communication = date_of(Col::Communication, report);
    let referral = date_of(Col::Referral, report);
    let order = date_of(Col::Order, report);
    p.events.push(Event {
        date,
        scheduled,
        communication,
        referral,
        order,
        fields: e,
    });
}

/// The CSV columns, besides the provider and kept columns.
const CSV_COLS: &[&str] = &[
    "patient_id",
    "index_year",
    "as_of_day_offset",
    "event_type",
    "day_offset",
    "event_code",
    "event_code_system",
    "encounter_type",
    "result_value",
    "result_unit",
    "days_supply",
    "scheduled_day_offset",
    "communication_day_offset",
    "referral_day_offset",
    "order_day_offset",
    "patient_age",
    "patient_sex",
    "plan_type",
    "active_diagnoses",
    "history_diagnoses",
    "deceased",
    "sdoh_food_insecurity",
    "sdoh_housing_instability",
    "sdoh_transportation",
    "sdoh_social_isolation",
    "sdoh_financial_strain",
    "assigned_pathway",
    "assignment_status",
    "assigned_since_day_offset",
];

/// The warning for kept columns, shown on every run that keeps any.
pub fn keep_warning(kept: &[String]) -> String {
    format!(
        "Warning: columns kept as is: {}. They are copied unchanged, not de-identified: make sure they hold no identifiers (names, IDs, dates, addresses, contact details or free text).",
        kept.join(", ")
    )
}

/// The de-identified request as CSV rows (one per event, patient columns
/// repeated). The provider columns are left out when no event has any of
/// them; kept columns (any other event field) come last.
pub fn to_csv(request: &Value) -> Result<Vec<u8>, DeidError> {
    let events = || {
        request["patients"]
            .as_array()
            .into_iter()
            .flatten()
            .flat_map(|p| p["events"].as_array().into_iter().flatten())
    };
    let provider: Vec<&str> =
        if events().any(|e| PROVIDER_COLS.iter().any(|(_, k)| e.get(*k).is_some())) {
            PROVIDER_COLS.iter().map(|(_, k)| *k).collect()
        } else {
            Vec::new()
        };
    // The appointment columns, when any event has one.
    let appointment: Vec<&str> = if events()
        .any(|e| e.get("appointment_id").is_some() || e.get("appointment_status").is_some())
    {
        vec!["appointment_id", "appointment_status"]
    } else {
        Vec::new()
    };
    const COLS: &[&str] = CSV_COLS;
    let mut kept: Vec<&str> = Vec::new();
    for e in events() {
        for k in e.as_object().into_iter().flat_map(|o| o.keys()) {
            if !EVENT_KEYS.contains(&k.as_str()) && !kept.contains(&k.as_str()) {
                kept.push(k);
            }
        }
    }
    // The provider columns go after `encounter_type`.
    let split = COLS
        .iter()
        .position(|c| *c == "encounter_type")
        .expect("column")
        + 1;
    let header: Vec<&str> = COLS[..split]
        .iter()
        .copied()
        .chain(provider.iter().copied())
        .chain(COLS[split..].iter().copied())
        .chain(appointment.iter().copied())
        .chain(kept.iter().copied())
        .collect();
    let mut w = csv::Writer::from_writer(Vec::new());
    w.write_record(&header)
        .map_err(|e| DeidError::Csv(e.to_string()))?;
    let s = |v: Option<&Value>| match v {
        Some(Value::String(s)) => s.clone(),
        Some(Value::Null) | None => String::new(),
        Some(Value::Array(a)) => a
            .iter()
            .filter_map(Value::as_str)
            .collect::<Vec<_>>()
            .join(";"),
        Some(other) => other.to_string(),
    };
    for p in request["patients"].as_array().into_iter().flatten() {
        let ctx = &p["patient_context"];
        let flags: Vec<&str> = ctx["open_sdoh_flags"]
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(Value::as_str)
            .collect();
        let flag = |f: &str| {
            if flags.contains(&f) {
                "1".to_string()
            } else {
                String::new()
            }
        };
        let a = &p["prior_assignments"][0];
        for e in p["events"].as_array().into_iter().flatten() {
            let mut row = vec![
                s(p.get("patient_id")),
                s(p.get("index_year")),
                s(p.get("as_of_day_offset")),
                s(e.get("event_type")),
                s(e.get("day_offset")),
                s(e.get("event_code")),
                s(e.get("event_code_system")),
                s(e.get("encounter_type")),
                s(e.get("result_value")),
                s(e.get("result_unit")),
                s(e.get("days_supply")),
                s(e.get("scheduled_day_offset")),
                s(e.get("communication_day_offset")),
                s(e.get("referral_day_offset")),
                s(e.get("order_day_offset")),
                s(ctx.get("patient_age")),
                s(ctx.get("patient_sex")),
                s(ctx.get("plan_type")),
                s(ctx.get("active_diagnoses")),
                s(ctx.get("history_diagnoses")),
                if ctx["deceased"] == json!(true) {
                    "yes".to_string()
                } else {
                    String::new()
                },
                flag("food_insecurity"),
                flag("housing_instability"),
                flag("transportation"),
                flag("social_isolation"),
                flag("financial_strain"),
                s(a.get("pathway_name")),
                s(a.get("assignment_status")),
                s(a.get("assigned_since_day_offset")),
            ];
            row.splice(split..split, provider.iter().map(|k| s(e.get(*k))));
            row.extend(appointment.iter().map(|k| s(e.get(*k))));
            row.extend(kept.iter().map(|k| s(e.get(*k))));
            w.write_record(&row)
                .map_err(|e| DeidError::Csv(e.to_string()))?;
        }
    }
    w.into_inner().map_err(|e| DeidError::Csv(e.to_string()))
}
