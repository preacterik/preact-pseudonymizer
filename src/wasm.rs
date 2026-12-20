//! The browser build: the same code as the command, compiled to
//! WebAssembly and driven by web/index.html from a local file. Its only
//! import is a random-number source (`env.cdq_random_fill`, which the page
//! backs with `crypto.getRandomValues`); it has no way to reach a network.
//!
//! One entry point, JSON in and JSON out, over linear memory:
//! `cdq_alloc(len)`, write the request, `cdq_run(ptr, len)` returns a
//! pointer to a 4-byte little-endian length and the response; free both
//! with `cdq_free(ptr, len)`.
//!
//! Requests:
//! - `{"op": "deidentify", "extract": "<csv text>", "delimiter": ",",
//!   "key": "<key file text>" | null, "passphrase": "..." | null,
//!   "as_of": "YYYY-MM-DD" | null, "today": "YYYY-MM-DD", "format": "json" | "csv",
//!   "drop_specialty_columns": false, "keep": ["col", ...] | "col,col"}`
//!   (the last two optional)
//!   → `{"ok": true, "output": "...", "key": "<new key file text>", "report": {...},
//!   "warning": "..." | null}` (`warning` when columns were kept)
//! - `{"op": "rematch", "input": "...", "format": "json" | "csv", "key": "...", "passphrase": ...,
//!   "file_name": "cdq_deviations_2026-12-10_0932.csv", "run_date": null | "YYYY-MM-DD",
//!   "as_of": null | "YYYY-MM-DD"}`
//!   → `{"ok": true, "output": "...", "rows": n, "matched": n, "unknown": n}`
//!
//! Errors: `{"ok": false, "error": "..."}`.

use chrono::NaiveDate;
use serde_json::{json, Value};

use crate::deid::keep_warning;
use crate::{
    deidentify_with, rematch_csv_with, rematch_json, run_date_from_file_name, to_csv, Crosswalk,
    Options, RematchOptions,
};

#[link(wasm_import_module = "env")]
extern "C" {
    fn cdq_random_fill(ptr: *mut u8, len: usize);
}

fn random(buf: &mut [u8]) -> Result<(), getrandom::Error> {
    // SAFETY: the page writes exactly `len` bytes at `ptr`, inside memory
    // this module owns.
    unsafe { cdq_random_fill(buf.as_mut_ptr(), buf.len()) };
    Ok(())
}

getrandom::register_custom_getrandom!(random);

#[no_mangle]
pub extern "C" fn cdq_alloc(len: usize) -> *mut u8 {
    let mut v = Vec::<u8>::with_capacity(len.max(1));
    let p = v.as_mut_ptr();
    std::mem::forget(v);
    p
}

/// # Safety
/// `ptr` and `len` must come from `cdq_alloc` or `cdq_run`.
#[no_mangle]
pub unsafe extern "C" fn cdq_free(ptr: *mut u8, len: usize) {
    drop(Vec::from_raw_parts(ptr, 0, len.max(1)));
}

fn date(v: &Value) -> Option<NaiveDate> {
    v.as_str()
        .and_then(|s| NaiveDate::parse_from_str(s, "%Y-%m-%d").ok())
}

/// Column names to keep: a list, or one comma-separated string.
fn keep_list(v: &Value) -> Vec<String> {
    let names: Vec<&str> = match v {
        Value::String(s) => s.split(',').collect(),
        Value::Array(a) => a
            .iter()
            .filter_map(Value::as_str)
            .flat_map(|s| s.split(','))
            .collect(),
        _ => Vec::new(),
    };
    names
        .into_iter()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(String::from)
        .collect()
}

fn run(req: &Value) -> Result<Value, String> {
    let pass = req["passphrase"].as_str().filter(|p| !p.is_empty());
    let key_text = req["key"].as_str().filter(|k| !k.trim().is_empty());
    let mut key = match key_text {
        Some(k) => Crosswalk::from_bytes(k.as_bytes(), pass).map_err(|e| e.to_string())?,
        None => Crosswalk::new(),
    };
    match req["op"].as_str() {
        Some("deidentify") => {
            let delim = req["delimiter"]
                .as_str()
                .and_then(|d| d.bytes().next())
                .unwrap_or(b',');
            let today = date(&req["today"]).ok_or("today is required")?;
            let o = deidentify_with(
                req["extract"].as_str().unwrap_or("").as_bytes(),
                delim,
                &mut key,
                date(&req["as_of"]),
                today,
                Options {
                    drop_specialty_columns: req["drop_specialty_columns"]
                        .as_bool()
                        .unwrap_or(false),
                    keep: keep_list(&req["keep"]),
                },
            )
            .map_err(|e| e.to_string())?;
            let output = match req["format"].as_str() {
                Some("csv") => String::from_utf8(to_csv(&o.request).map_err(|e| e.to_string())?)
                    .map_err(|e| e.to_string())?,
                _ => serde_json::to_string_pretty(&o.request).map_err(|e| e.to_string())?,
            };
            let key_file = key.to_bytes(pass).map_err(|e| e.to_string())?;
            let warning =
                (!o.report.columns_kept.is_empty()).then(|| keep_warning(&o.report.columns_kept));
            Ok(json!({"ok": true, "output": output,
                      "key": String::from_utf8_lossy(&key_file), "report": o.report,
                      "warning": warning}))
        }
        Some("rematch") => {
            if key_text.is_none() {
                return Err("the crosswalk is required".into());
            }
            let input = req["input"].as_str().unwrap_or("");
            let (output, r) = match req["format"].as_str() {
                Some("json") => {
                    let mut v: Value = serde_json::from_str(input).map_err(|e| e.to_string())?;
                    let r = rematch_json(&mut v, &key);
                    (
                        serde_json::to_string_pretty(&v).map_err(|e| e.to_string())?,
                        r,
                    )
                }
                _ => {
                    let run_date = date(&req["run_date"])
                        .or_else(|| req["file_name"].as_str().and_then(run_date_from_file_name));
                    let options = RematchOptions {
                        run_date,
                        as_of: date(&req["as_of"]),
                    };
                    let (b, r) = rematch_csv_with(input.as_bytes(), &key, options)
                        .map_err(|e| e.to_string())?;
                    (String::from_utf8_lossy(&b).to_string(), r)
                }
            };
            if let Some(why) = r.refusal() {
                return Err(why
                    .replace("(--run-date YYYY-MM-DD)", "(the CDQ run day field)")
                    .replace("(--as-of YYYY-MM-DD)", "(the evaluation date field)"));
            }
            Ok(json!({"ok": true, "output": output, "rows": r.rows,
                      "matched": r.matched, "unknown": r.unknown,
                      "dates_restored": r.dates_restored,
                      "dates_not_restored": r.dates_not_restored,
                      "days_in_text_restored": r.days_in_text_restored}))
        }
        _ => Err("unknown op".into()),
    }
}

/// # Safety
/// `ptr` and `len` must describe a buffer from `cdq_alloc` holding the
/// request.
#[no_mangle]
pub unsafe extern "C" fn cdq_run(ptr: *const u8, len: usize) -> *mut u8 {
    let input = std::slice::from_raw_parts(ptr, len);
    let out = match serde_json::from_slice::<Value>(input) {
        Ok(req) => run(&req).unwrap_or_else(|e| json!({"ok": false, "error": e})),
        Err(e) => json!({"ok": false, "error": e.to_string()}),
    };
    let body = serde_json::to_vec(&out).unwrap_or_default();
    let total = body.len() + 4;
    let p = cdq_alloc(total);
    let dst = std::slice::from_raw_parts_mut(p, total);
    dst[..4].copy_from_slice(&(body.len() as u32).to_le_bytes());
    dst[4..].copy_from_slice(&body);
    p
}
