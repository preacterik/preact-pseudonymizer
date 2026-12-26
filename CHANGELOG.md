# Changelog

All notable changes to this project are recorded here. The format follows
[Keep a Changelog](https://keepachangelog.com/en/1.1.0/), and versions
follow [Semantic Versioning](https://semver.org/).

## [Unreleased]

### Added
- `days_supply` (or `DaysSupply`, `supply_days`, `days_supplied`,
  `day_supply`) and `result_unit` (or `result_units`, `lab_unit`,
  `unit_of_measure`, `uom`) are read without `--keep`; before, they were
  dropped. Days' supply is written only as a whole number from 1 to 365,
  and other values are dropped and counted; a unit is kept only when it is a known
  lab or vital-sign unit, and other values are dropped and counted. Both are
  always columns in CSV output, after `result_value`. Naming them in
  `--keep` or *Other columns to keep* still works, but no longer copies
  them unchecked.
- `deceased` (or `is_deceased`, `patient_deceased`, `deceased_flag`) is read
  without `--keep`: `yes` when any of the patient's rows says so. A value
  that isn't yes or no, such as a date of death, is dropped and counted.
  CSV output has the column after `history_diagnoses`.
- `rematch` also restores the worklist dates (`due_date`, `last_done_date`,
  `earliest_due_date`, `hedis_last_date`) and dates written in `what_to_do`
  and `top_actions`, and turns "day N" in a JSON response's `note`,
  `recommendation` and `implied_by` into a date from the patient's index
  date.
- The key file keeps a patient's earlier evaluation dates when they differ
  (`earlier_as_of`); older key files still load.

### Changed
- `rematch` refuses, writing nothing, when a stand-in date can't be turned
  back (no run day; no evaluation date in an older key file; a patient in
  extracts with different evaluation dates), and says what to give
  (`--run-date` or `--as-of`), instead of leaving stand-ins in with a
  warning. The browser page has an evaluation date field for this.
- Only rows of patients in the key file have their dates moved; rows with
  other IDs (such as an exact-date upload) are left as they are, even with
  `--as-of`.
- `rematch` turns the stand-in dates in CDQ's CSV downloads (`expected_date`,
  `actual_date`, `expected_by_date`, `window_open_date`, `trigger_date`,
  `assigned_since`, and dates written in `note`, `value`, `recommendation`,
  `in_the_file` and `care_under_way`) back into real dates. CDQ counts
  those back from the day it ran the file, so a file de-identified as of
  one day and run the next read one day late. The run day comes from the
  download's file name or `--run-date`; the evaluation date is now kept per
  patient in the key file (`as_of`), or given with `--as-of`.
- `order_date` (or `date_ordered`, `ordered_date`) becomes
  `order_day_offset` instead of being dropped (and counts toward the index
  date), and `rematch` adds `order_date` back.
- `referred_specialty` is read as `referred_to_specialty`.
- Problem-list status (`problem_status`, `clinical_status`,
  `problem_list_status`, `diagnosis_status`, or `status` on problem-list
  rows): active problems go to `active_diagnoses`; resolved, inactive or
  historical ones to a new `history_diagnoses` field. A missing or
  unrecognized status keeps the code active. Problem-list rows
  (`event_type` `problem`, `problem_list`, …) add their code to the list,
  and codes from every row are combined (before, only the first row's list
  was kept). The summary counts active, history and unknown-status problems.
- Appointment IDs: an `appointment_id` column (or `appointment`,
  `appt_id`, `appointment_number`) is replaced by a random stand-in
  (`apt_` + 32 lowercase hex digits) kept in the key file, the same ID
  always getting the same stand-in; `appointment_status` (or
  `appt_status`, `booking_status`) is kept as written. `rematch` adds the
  original ID as `original_appointment_id`. Key files with appointments
  are written as version 2; version 1 files still open.
- `--keep <COLUMN>` on `deidentify` (repeatable, or comma-separated), and
  an *Other columns to keep* field on the browser page: copies columns the
  tool doesn't recognize unchanged, under their own names (extra columns
  in CSV output; a field on every event in JSON output). Identifier
  columns (patient IDs, names, addresses, phone, email, NPI, `provider`),
  dates of birth and date columns (by name or by content) are refused
  with an error, and every run that keeps columns prints a warning
  listing them.
- Apache License 2.0, `SECURITY.md`, and a release workflow that signs
  every release file with Sigstore and lists SHA-256 checksums.
- Provider type, specialty, department and referred-to specialty columns
  are kept as written (they describe the clinician, not the patient). A
  column named `provider`, NPI numbers and clinician names are still
  dropped.
- `--drop-specialty-columns` (and a tick box on the browser page) to leave
  those columns out.

### Changed
- Presented as a general-purpose de-identification tool for event-level
  health data extracts: README, `--help` text, browser page and crate
  description rewritten in generic terms, with CDQ-specific setup in a
  "Using it with CDQ" section of the README. The binary and crate keep
  the name `cdq-pseudonym`.
- CI and release workflows check out the repository with a manual
  SHA-256-aware `git fetch` instead of `actions/checkout`, which can't
  fetch from a SHA-256 repository.
- Moved out of the CDQ server repository into its own repository, so it
  can be inspected and built on its own. No dependency on any other CDQ
  code.
- The command line prints plain error messages (for example "the
  crosswalk couldn't be decrypted: wrong passphrase, or the file was
  changed") instead of internal error names, and names the file it
  couldn't read.

## [0.1.0] - 2026-12-04

### Added
- `deidentify`: MRN to a random `pid_` + 32 hex pseudonym (128 bits from
  the OS CSPRNG), dates to day offsets from a per-patient index date,
  date of birth to age (`90+` from 90), unknown and identifying columns
  dropped; output as a CDQ API request body (JSON) or CSV.
- `rematch`: CDQ JSON responses or CSVs back to MRNs and calendar dates.
- Crosswalk key file, encrypted by default (AES-256-GCM, Argon2id),
  written atomically with mode 0600 on Unix.
- Offline single-file browser page built from the same code as
  WebAssembly (`web/build.sh`), with a Content-Security-Policy forbidding
  all network connections.
- `tests/no_network.rs`: fails on any networking crate in the dependency
  tree or socket/process code in the source.
