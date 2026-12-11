//! cdq-pseudonym: offline de-identification of an event-level health data
//! extract (random pseudonymous IDs, day offsets instead of dates, ages
//! instead of birth dates, a key file kept locally), and re-matching of
//! results to patients afterwards. Designed for use with CDQ from Preact
//! Health. See README.md.
//!
//! This crate makes no network calls and has no telemetry: it depends on
//! no networking crate (tests/no_network.rs), and the browser build has no
//! imports but a random-number source.

pub mod crosswalk;
pub mod deid;
pub mod rematch;
#[cfg(target_arch = "wasm32")]
mod wasm;

pub use crosswalk::{
    new_appointment_pseudonym, new_pseudonym, AppointmentEntry, Crosswalk, Entry, KeyError,
};
pub use deid::{
    deidentify, deidentify_with, keep_refusal, keep_warning, to_csv, DeidError, Options, Report,
};
pub use rematch::{
    csv_needs_run_date, rematch_csv, rematch_csv_with, rematch_json, run_date_from_file_name,
    RematchOptions, Rematched,
};
