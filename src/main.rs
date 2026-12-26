//! The cdq-pseudonym command. Runs on your own computer only; it reads and
//! writes local files and nothing else.

use std::path::{Path, PathBuf};

use anyhow_free::{fail, Result};
use cdq_pseudonym::{
    csv_needs_run_date, deidentify_with, rematch_csv_with, rematch_json, run_date_from_file_name,
    to_csv, Crosswalk, Options, RematchOptions,
};
use chrono::NaiveDate;
use clap::{Parser, Subcommand};

/// Minimal error handling without extra dependencies.
mod anyhow_free {
    pub type Result<T> = std::result::Result<T, Box<dyn std::error::Error>>;
    pub fn fail<T>(msg: impl Into<String>) -> Result<T> {
        Err(msg.into().into())
    }
}

#[derive(Parser)]
#[command(
    name = "cdq-pseudonym",
    about = "De-identify an event-level health data extract offline (pseudonymous IDs, day offsets, ages) and re-match results using a key file you keep. No network access.",
    long_about = "De-identify an event-level health data extract offline: patient IDs become random pseudonyms, dates become day offsets and dates of birth become ages; names, contact details and unrecognized columns are dropped. The key file that links pseudonyms to patients stays on your computer, so results can be matched back later. Designed for use with CDQ from Preact Health. No network access."
)]
struct Cli {
    #[command(subcommand)]
    cmd: Cmd,
}

#[derive(Subcommand)]
enum Cmd {
    /// Replace patient IDs (MRNs) with random pseudonyms, dates with day offsets and
    /// dates of birth with ages; keep provider type and specialty columns
    /// and any --keep columns; drop everything else. Writes the
    /// de-identified file and updates the crosswalk (created if missing).
    Deidentify {
        /// The extract: CSV, or TSV by extension.
        input: PathBuf,
        /// The de-identified file: .json (patients with their events; the
        /// CDQ batch request format) or .csv (one row per event).
        #[arg(long)]
        out: PathBuf,
        /// The crosswalk (key) file. Keep it; never send it to anyone.
        #[arg(long)]
        key: PathBuf,
        /// The evaluation (extract) date; default: the latest event date
        /// on or before today.
        #[arg(long)]
        as_of: Option<NaiveDate>,
        /// Store the crosswalk unencrypted (protect it like the extract).
        #[arg(long)]
        no_encrypt: bool,
        /// Leave out provider type, specialty, department and referred-to
        /// specialty (by default they're kept as they are).
        #[arg(long)]
        drop_specialty_columns: bool,
        /// Copy a column the tool doesn't recognize unchanged, under its own
        /// name (repeat, or separate names with commas). Identifier and
        /// date columns are refused. Make sure it holds no identifiers.
        /// (Days' supply, result units and deceased are read without this.)
        #[arg(long, value_name = "COLUMN", value_delimiter = ',')]
        keep: Vec<String>,
    },
    /// Put MRNs (and dates, from day offsets) back into results keyed by
    /// pseudonym. In a CDQ CSV download the stand-in dates (expected,
    /// actual, due dates…) are turned back into real dates.
    Rematch {
        /// Results keyed by pseudonym: JSON (for example a CDQ API
        /// response) or CSV.
        input: PathBuf,
        #[arg(long)]
        out: PathBuf,
        #[arg(long)]
        key: PathBuf,
        /// The day CDQ ran the file (its CSV dates count back from it).
        /// Default: the date in the download's file name
        /// (cdq_deviations_2026-12-10_0932.csv).
        #[arg(long)]
        run_date: Option<NaiveDate>,
        /// The evaluation date the file was de-identified with (its
        /// --as-of). Default: each patient's, kept in the crosswalk; needed
        /// for a patient de-identified in extracts with different
        /// evaluation dates, or a key file from before it was kept.
        #[arg(long)]
        as_of: Option<NaiveDate>,
    },
}

/// The passphrase: `CDQ_KEY_PASSPHRASE`, or asked for on the terminal.
fn passphrase(confirm: bool) -> Result<String> {
    if let Ok(p) = std::env::var("CDQ_KEY_PASSPHRASE") {
        if !p.is_empty() {
            return Ok(p);
        }
    }
    let p = rpassword::prompt_password("Crosswalk passphrase: ")?;
    if confirm && rpassword::prompt_password("Again: ")? != p {
        return fail("the passphrases don't match");
    }
    if p.chars().count() < 12 {
        return fail("use a passphrase of at least 12 characters");
    }
    Ok(p)
}

fn load_key(path: &Path) -> Result<(Crosswalk, Option<String>)> {
    if !path.exists() {
        return Ok((Crosswalk::new(), None));
    }
    let bytes = read(path)?;
    if Crosswalk::is_encrypted(&bytes) {
        let p = passphrase(false)?;
        Ok((Crosswalk::from_bytes(&bytes, Some(&p))?, Some(p)))
    } else {
        Ok((Crosswalk::from_bytes(&bytes, None)?, None))
    }
}

/// Write via a temporary file, so a failed run never leaves half a
/// crosswalk.
fn write_atomic(path: &Path, bytes: &[u8]) -> Result<()> {
    let tmp = path.with_extension("tmp");
    std::fs::write(&tmp, bytes)?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(&tmp, std::fs::Permissions::from_mode(0o600))?;
    }
    std::fs::rename(&tmp, path)?;
    Ok(())
}

fn ext(p: &Path) -> String {
    p.extension()
        .and_then(|e| e.to_str())
        .unwrap_or("")
        .to_ascii_lowercase()
}

fn main() -> std::process::ExitCode {
    match run(Cli::parse()) {
        Ok(()) => std::process::ExitCode::SUCCESS,
        Err(e) => {
            // Display, not Debug: the message is for the person running it.
            eprintln!("Error: {e}");
            std::process::ExitCode::FAILURE
        }
    }
}

/// Read a file, naming it in the error.
fn read(path: &Path) -> Result<Vec<u8>> {
    std::fs::read(path).map_err(|e| format!("couldn't read {}: {e}", path.display()).into())
}

fn run(cli: Cli) -> Result<()> {
    match cli.cmd {
        Cmd::Deidentify {
            input,
            out,
            key,
            as_of,
            no_encrypt,
            drop_specialty_columns,
            keep,
        } => {
            let existed = key.exists();
            let (mut cw, pass) = load_key(&key)?;
            let pass = match (pass, no_encrypt, existed) {
                (Some(p), _, _) => Some(p),
                (None, true, _) | (None, _, true) => None,
                (None, false, false) => Some(passphrase(true)?),
            };
            let delim = if ext(&input) == "tsv" { b'\t' } else { b',' };
            let data = read(&input)?;
            let today = chrono::Local::now().date_naive();
            let o = deidentify_with(
                &data,
                delim,
                &mut cw,
                as_of,
                today,
                Options {
                    drop_specialty_columns,
                    keep,
                },
            )?;
            let bytes = match ext(&out).as_str() {
                "json" => serde_json::to_vec_pretty(&o.request)?,
                "csv" => to_csv(&o.request)?,
                _ => return fail("--out must end in .json or .csv"),
            };
            // The key first: a de-identified file is useless without it.
            write_atomic(&key, &cw.to_bytes(pass.as_deref())?)?;
            std::fs::write(&out, bytes)?;
            let r = &o.report;
            eprintln!(
                "{} rows, {} patients ({} new), {} events, evaluated as of {}.",
                r.rows, r.patients, r.new_patients, r.events, r.as_of
            );
            if r.new_appointments > 0 {
                eprintln!(
                    "{} new appointment IDs replaced by stand-ins.",
                    r.new_appointments
                );
            }
            eprintln!(
                "Left out: {} rows without a patient, {} without a date, {} unreadable dates, {} free-text results, {} unreadable assignment dates, {} days' supply values that aren't 1 to 365, {} result units CDQ doesn't know, {} deceased values that aren't yes or no.",
                r.rows_without_patient, r.rows_without_date, r.rows_bad_date, r.results_dropped, r.assigned_since_unreadable, r.days_supply_dropped, r.units_dropped, r.deceased_dropped
            );
            if r.problems_active + r.problems_history + r.problems_status_unknown > 0 {
                eprintln!(
                    "Problem list: {} active, {} history (resolved, inactive or historical; written to history_diagnoses), {} with no or an unrecognized status (kept as active).",
                    r.problems_active, r.problems_history, r.problems_status_unknown
                );
            }
            if !r.columns_dropped.is_empty() {
                eprintln!("Columns dropped: {}", r.columns_dropped.join(", "));
            }
            if !r.columns_kept.is_empty() {
                eprintln!("{}", cdq_pseudonym::keep_warning(&r.columns_kept));
            }
            eprintln!(
                "Wrote {} and the crosswalk {}{}. Keep the crosswalk in your environment.",
                out.display(),
                key.display(),
                if pass.is_some() {
                    " (encrypted)"
                } else {
                    " (NOT encrypted)"
                }
            );
        }
        Cmd::Rematch {
            input,
            out,
            key,
            run_date,
            as_of,
        } => {
            if !key.exists() {
                return fail("the crosswalk file doesn't exist");
            }
            let data = read(&input)?;
            let run_date = run_date.or_else(|| {
                input
                    .file_name()
                    .and_then(|n| n.to_str())
                    .and_then(run_date_from_file_name)
            });
            if ext(&input) != "json" && run_date.is_none() && csv_needs_run_date(&data) {
                return fail(
                    "this CDQ download shows stand-in dates counted back from the day CDQ ran it, \
                     and its file name doesn't say which day that was: give --run-date YYYY-MM-DD",
                );
            }
            let (cw, _) = load_key(&key)?;
            let (bytes, r) = match ext(&input).as_str() {
                "json" => {
                    let mut v: serde_json::Value = serde_json::from_slice(&data)?;
                    let r = rematch_json(&mut v, &cw);
                    (serde_json::to_vec_pretty(&v)?, r)
                }
                _ => rematch_csv_with(&data, &cw, RematchOptions { run_date, as_of })?,
            };
            // Stand-in dates that can't be turned back: refuse rather than
            // write a file that mixes real dates and stand-ins.
            if let Some(why) = r.refusal() {
                return fail(format!("nothing written: {why}"));
            }
            write_atomic(&out, &bytes)?;
            eprintln!(
                "{} rows: {} matched to MRNs, {} pseudonyms not in this crosswalk. {} holds MRNs: keep it in your environment.",
                r.rows, r.matched, r.unknown, out.display()
            );
            if r.dates_restored > 0 {
                eprintln!(
                    "{} dates restored from CDQ's stand-ins (run day {}).",
                    r.dates_restored,
                    run_date
                        .map(|d| d.to_string())
                        .unwrap_or_else(|| "from the file".into())
                );
            }
            if r.days_in_text_restored > 0 {
                eprintln!(
                    "{} dates written as \"day N\" in notes restored.",
                    r.days_in_text_restored
                );
            }
        }
    }
    Ok(())
}
