//! cdq-pseudonym: de-identification that runs only in a client's
//! environment, before data goes to CDQ, and re-matching of CDQ's results
//! afterwards. See README.md.
//!
//! This crate makes no network calls and has no telemetry: it depends on
//! no networking crate (tests/no_network.rs), and the browser build has no
//! imports but a random-number source.

pub mod crosswalk;
pub mod deid;
pub mod rematch;
#[cfg(target_arch = "wasm32")]
mod wasm;

pub use crosswalk::{new_pseudonym, Crosswalk, Entry, KeyError};
pub use deid::{deidentify, deidentify_with, to_csv, Options, Report};
pub use rematch::{rematch_csv, rematch_json, Rematched};
