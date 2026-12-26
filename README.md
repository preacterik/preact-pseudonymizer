# cdq-pseudonym

De-identify an event-level health data extract **offline, on your own
computer**, and match results back to your patients afterwards.

- Each patient ID (MRN) is replaced with a **random pseudonymous ID** such
  as `pid_f1bf921c4f42bc8a9d6126ec7dce5a40`. It is not calculated from the
  MRN.
- Calendar dates become **day offsets** (whole days from each patient's
  first event), and dates of birth become **ages**.
- Names, addresses, phone numbers, email addresses, NPI numbers, notes and
  any column the tool doesn't recognize are dropped.
- The only link between a pseudonym and a patient is a **key file** (the
  "crosswalk") that stays on your computer. Use it to match results back
  to patients later.
- The tool has no network code at all. Patient MRNs, names, dates of birth
  and calendar dates **never leave your computer**.

It is designed for use with [CDQ](https://preacthealth.com/about-cdq.html)
from Preact Health; see [Using it with CDQ](#using-it-with-cdq).

> **What the de-identified file contains.** No information that identifies a
> patient: no names, MRNs, dates of birth, calendar dates, addresses, phone
> numbers or email addresses. The only clinician information that can remain
> is a name that is part of a clinic or department title (for example
> "Smith Family Medicine"). An organization that doesn't want to share those
> titles can leave the specialty and department columns out
> (the "Leave out provider type and specialty" checkbox on the browser page,
> or `--drop-specialty-columns` on the command line). Columns you choose to
> keep with `--keep` are copied as they are; checking them is up to you.

The tool is open source so that you, or your IT and security team, can read
it and build it yourselves.

Contents:
[Quick start: browser page](#quick-start-a-browser-page-nothing-to-install) ·
[Quick start: command line](#quick-start-command-line-windows-macos-linux) ·
[If something goes wrong](#if-something-goes-wrong) ·
[What to tell your IT/security team](#what-to-tell-your-itsecurity-team) ·
[What it does](#what-it-does-in-detail) ·
[Key file and passphrase](#the-key-file-crosswalk-and-passphrase) ·
[Output format](#output-format) ·
[Using it with CDQ](#using-it-with-cdq) ·
[Build from source](#build-from-source-for-it-teams) ·
[Security model](#security-model) ·
[Report a vulnerability](#reporting-a-vulnerability)

---

## Before you start

You need:

1. **Your extract** as a CSV file (Excel: *File > Save As > CSV UTF-8*),
   one row per clinical event (diagnosis, lab, visit, procedure ...), with
   at least a patient ID column (for example `MRN`) and a date column (for
   example `event_date`). Other columns such as names, addresses or notes
   can stay in: the tool removes them.
2. **A passphrase** you make up now, at least 12 characters, for example
   four unrelated words: `copper lantern harbor quietly`. Store it in your
   organization's password manager **before** you start. You will need it
   every time you use the tool with the same key file.
3. **A folder** to work in that only you (or your team) can access, for
   example `Documents\Deidentify` on Windows or `Documents/Deidentify` on a
   Mac. Keep the extract, the key file and the re-matched results there.

Two ways to run the tool; both do exactly the same thing:

| | Browser page | Command line |
|---|---|---|
| Install anything? | No: one HTML file you open in your browser | No install, but you type a command |
| Good for | Most people; extracts up to tens of MB | Large extracts, scheduled or repeated runs |

---

## Quick start: a browser page (nothing to install)

The easiest option. The page runs completely inside your browser; it can't
send anything anywhere (its built-in security policy blocks every network
connection, and you can unplug or switch off Wi-Fi to see for yourself).

> **Releases are not published yet.** Downloads will be at
> <https://github.com/preacterik/preact-pseudonymizer/releases/latest>. Until then,
> ask your IT team to build the page
> ([Build from source](#build-from-source-for-it-teams)).

**Download (once)**

1. Open the releases page above and download **`cdq-pseudonym.html`**.
2. Move it from *Downloads* into your working folder.
3. *(Optional, recommended)* Check the file is genuine: compare its SHA-256
   checksum with the one listed on the releases page
   ([how](#check-a-download-is-genuine)).

**De-identify an extract**

1. Double-click `cdq-pseudonym.html`. It opens in your browser (Edge,
   Chrome, Firefox or Safari). You'll see two boxes: *1. De-identify an
   extract* and *2. Re-match results to MRNs*.
2. In box 1, under **Extract**, click *Choose file* / *Browse* and pick
   your CSV.
3. **Existing crosswalk:** leave empty the first time. Every later time,
   pick the key file you saved last time (`crosswalk.cdqkey.json`) so each
   patient keeps the same pseudonym.
4. **Evaluation (extract) date:** the date the extract was pulled.
   Optional; if empty, the latest event date is used.
5. **Crosswalk passphrase:** type your passphrase. **Always fill this in.**
   If you leave it empty the key file is saved unencrypted.
6. **Output:** JSON (patients with their events) or CSV (one row per
   event). Use whichever the recipient of the data asked for.
7. **Other columns to keep** (optional): names of columns the tool doesn't
   recognize that you want copied as they are, separated by commas. Leave
   empty unless you need them; see [`--keep`](#keeping-other-columns).
8. Click **De-identify**. After a few seconds you'll see something like:

   ```
   2 patients (2 new), 4 events, as of 2026-06-30. Saved the de-identified
   file and the crosswalk (encrypted). Columns dropped: Last Name,
   First Name, Phone, provider, notes.
   ```

   Two files appear in your *Downloads* folder:
   - **`deidentified.json`** (or `.csv`): the de-identified data. This is
     the file you share.
   - **`crosswalk.cdqkey.json`**: the key file. **Move it into your working
     folder now and never send it to anyone.** If your browser saved an
     older copy, it may be named `crosswalk.cdqkey (1).json`: keep the
     newest one.
9. Open `deidentified.json` in Notepad/TextEdit if you'd like to look: it
   contains `pid_...` IDs and day numbers, and no MRNs, names or dates.

**Re-match results**

1. Save the results file you got back (`.json` or `.csv`, with a
   `patient_id` column or field holding the pseudonyms) to your working
   folder.
2. Open `cdq-pseudonym.html` again. In box 2, pick the **results** file,
   the **Crosswalk** (`crosswalk.cdqkey.json`), and type the
   **passphrase**.
3. Click **Re-match**. You'll see, for example,
   `12 rows: 12 matched, 0 not in this crosswalk.`
4. **`rematched.json`** (or `.csv`) appears in *Downloads*. It now has an
   `mrn` column and real dates next to each day number. It contains
   patient identifiers: move it to your working folder and handle it like
   any other PHI.

---

## Quick start: command line (Windows, macOS, Linux)

> **Releases are not published yet.** Downloads will be at
> <https://github.com/preacterik/preact-pseudonymizer/releases/latest>. File names
> below may change with the first release.

### Windows

1. **Download** `cdq-pseudonym-windows-x86_64.zip` from the releases page.
2. **Unzip:** in *Downloads*, right-click the zip > **Extract All...** >
   choose your working folder (for example
   `C:\Users\<you>\Documents\Deidentify`) > **Extract**. The folder now
   contains `cdq-pseudonym.exe`.
3. **Put your extract** (for example `extract.csv`) in the same folder.
4. **Open PowerShell in that folder:** open the folder in File Explorer,
   click the address bar at the top, type `powershell` and press
   **Enter**. (Windows 11: you can also right-click an empty area in the
   folder > **Open in Terminal**.)
5. **De-identify** (copy and paste, then press Enter):

   ```powershell
   .\cdq-pseudonym.exe deidentify extract.csv --out deidentified.json --key crosswalk.cdqkey
   ```

   The first time, it asks `Crosswalk passphrase:` and then `Again:`. Type
   your passphrase each time and press Enter. **Nothing appears while you
   type; that is normal.**
6. **Re-match** results keyed by pseudonym (save them in the same folder
   first, for example as `results.json`):

   ```powershell
   .\cdq-pseudonym.exe rematch results.json --out results-with-mrn.json --key crosswalk.cdqkey
   ```

If Windows shows *"Windows protected your PC"* the first time, see
[If something goes wrong](#if-something-goes-wrong).

### macOS

1. **Download** `cdq-pseudonym-macos.zip` from the releases page.
2. **Unzip:** double-click the zip in *Downloads*. Move the resulting
   `cdq-pseudonym` file into your working folder (for example
   `Documents/Deidentify`).
3. **Put your extract** (for example `extract.csv`) in the same folder.
4. **Open Terminal in that folder:** open **Terminal** (Applications >
   Utilities > Terminal), type `cd ` (with a space after it), drag the
   folder from Finder into the Terminal window, and press **Return**.
5. **The first time only**, allow the downloaded program to run:

   ```sh
   chmod +x cdq-pseudonym
   xattr -d com.apple.quarantine cdq-pseudonym
   ```

   (The second line may say "No such xattr"; that is fine.)
6. **De-identify:**

   ```sh
   ./cdq-pseudonym deidentify extract.csv --out deidentified.json --key crosswalk.cdqkey
   ```

   Type your passphrase when asked (twice the first time). Nothing appears
   while you type; that is normal.
7. **Re-match:**

   ```sh
   ./cdq-pseudonym rematch results.json --out results-with-mrn.json --key crosswalk.cdqkey
   ```

### Linux

```sh
# Download cdq-pseudonym-linux-x86_64.tar.gz from the releases page, then:
tar -xzf cdq-pseudonym-linux-x86_64.tar.gz
cd cdq-pseudonym-linux-x86_64
./cdq-pseudonym deidentify extract.csv --out deidentified.json --key crosswalk.cdqkey
./cdq-pseudonym rematch results.json --out results-with-mrn.json --key crosswalk.cdqkey
```

### What success looks like

De-identify:

```
4 rows, 2 patients (2 new), 4 events, evaluated as of 2026-06-30.
Left out: 0 rows without a patient, 0 without a date, 0 unreadable dates, 1 free-text results, 0 unreadable assignment dates, 0 days' supply values that aren't 1 to 365, 0 result units CDQ doesn't know, 0 deceased values that aren't yes or no.
Columns dropped: Last Name, First Name, Phone, provider, notes
Wrote deidentified.json and the crosswalk crosswalk.cdqkey (encrypted). Keep the crosswalk in your environment.
```

Check the *Columns dropped* line: these columns were **not** written to
the de-identified file. If a column you need is listed there, either its
name isn't one the tool recognizes ([column names](#what-it-does-in-detail);
rename it in the CSV and run again), or it's a column the tool doesn't
handle at all (keep it with [`--keep`](#keeping-other-columns) if it
holds no identifiers).

Re-match:

```
3 rows: 2 matched to MRNs, 1 pseudonyms not in this crosswalk. results-with-mrn.json holds MRNs: keep it in your environment.
```

### Where the files are

All in the folder you ran the command in:

| File | What it is | Share it? |
|---|---|---|
| `extract.csv` | Your original extract | **No** |
| `deidentified.json` | De-identified data | **Yes**, this one only |
| `crosswalk.cdqkey` | The key file (encrypted) | **No, never** |
| `results-with-mrn.json` | Results with MRNs added | **No** |

### Next month

Run the same `deidentify` command with the **same** `--key crosswalk.cdqkey`
and your passphrase. Existing patients keep their pseudonyms; new patients
are added to the key file. Use a new key file only if you deliberately want
everyone to get new pseudonyms (old results can then only be matched with
the old key file).

### Optional settings

- `--as-of 2026-06-30`: the date the extract was pulled (default: the
  latest event date on or before today).
- `--out deidentified.csv`: write CSV instead of JSON.
- `.tsv` input files are read as tab-separated.
- `--drop-specialty-columns`: leave out the provider type, specialty,
  department and referred-to specialty columns (they are kept by
  default). The browser page has the same choice as a checkbox.
- `--keep <COLUMN>`: copy a column the tool doesn't recognize unchanged,
  under its own name. Repeat it (`--keep facility_type --keep
  visit_reason`) or separate names with commas (`--keep
  facility_type,visit_reason`). See
  [Keeping other columns](#keeping-other-columns). The browser page has
  the same choice as a text field.
- `--no-encrypt`: save the key file unencrypted. Only if your IT team
  protects the folder another way; see below.
- For scheduled runs, the passphrase can come from the environment variable
  `CDQ_KEY_PASSPHRASE` instead of being typed (ask your IT team; don't put
  it in a script file).

---

## If something goes wrong

| You see | What it means | What to do |
|---|---|---|
| Windows: *"Windows protected your PC"* | The program isn't yet code-signed, so Windows doesn't recognize it. | Check the [checksum](#check-a-download-is-genuine), then click **More info > Run anyway**. Or ask IT to approve it, or use the browser page. |
| macOS: *"cannot be opened because the developer cannot be verified"* | The program isn't yet notarized by Apple. | Run the `xattr` line in step 5 above, or System Settings > Privacy & Security > **Open Anyway**. |
| `... is not recognized as the name of a cmdlet` (Windows) or `command not found` (macOS/Linux) | PowerShell/Terminal isn't in the folder with the program, or `.\` / `./` is missing. | Re-open PowerShell/Terminal in the working folder (step 4) and copy the command exactly, including `.\` or `./`. |
| `Error: couldn't read extract.csv: ...` | The file isn't in this folder or has a different name. | Check the name (Windows may hide `.csv`), or drag the file into the window to paste its full path. |
| `Error: the extract has no patient identifier (mrn or patient_id) column` | No column is named like a patient ID. | Rename the ID column to `mrn`. |
| `Error: no readable event dates: give --as-of` | No date column was recognized or readable. | Name the date column `event_date`, use dates like `2026-01-27` or `01/27/2026`, or add `--as-of`. |
| `Error: --out must end in .json or .csv` | Wrong output file name. | Use `--out deidentified.json` or `--out deidentified.csv`. |
| `Error: can't keep the column "...": it holds ...` | A `--keep` column is an identifier or date column (by its name, or because a value in it is a date), or the tool already reads a column of that name. | Leave it out of `--keep`. Identifiers and dates can't be kept; columns the tool reads are handled already. |
| `Error: can't keep the column "...": the extract has no column of that name` | A `--keep` name doesn't match any column. | Check the spelling against the CSV's first row. |
| `Error: the crosswalk couldn't be decrypted: wrong passphrase, or the file was changed` | Wrong passphrase, or a damaged/edited key file. | Check the passphrase in your password manager (it's case-sensitive). Restore the key file from backup. |
| `Error: the crosswalk file doesn't exist` (re-match) | Wrong key file name or folder. | Point `--key` at the key file you used to de-identify. |
| `Error: not a CDQ crosswalk file: ...` | The file given to `--key` isn't a key file. | Use the key file the tool created (`crosswalk.cdqkey`, or `crosswalk.cdqkey.json` from the browser). |
| `Error: use a passphrase of at least 12 characters` / `the passphrases don't match` | As it says. | Run again with a longer passphrase typed the same both times. |
| Re-match says many rows are *not in this crosswalk* | The results came from data de-identified with a different key file. | Use the key file from that de-identification run. |
| A column you need is in *Columns dropped* | Its name isn't recognized. | Rename it to one of the [names below](#what-it-does-in-detail), or keep it with [`--keep`](#keeping-other-columns). |
| **Lost the key file or passphrase** | Results can't be matched back to patients. Nobody can recover them: no copy exists anywhere else. | Restore from backup. Otherwise start again with a new key file. |

---

## What to tell your IT/security team

- **Runs locally, makes no network connections.** The program reads the
  files you name and writes the files you name, nothing else. This can be
  checked in the source:
  - It depends on no networking library (no HTTP, socket, DNS, TLS,
    async-runtime, telemetry or crash-reporting crate). Its complete
    dependency list is cryptography (aes-gcm, argon2), file formats (csv,
    serde_json, base64), dates (chrono), random numbers (getrandom), memory
    wiping (zeroize) and, for the command line, argument parsing and
    passphrase entry (clap, rpassword), plus their sub-dependencies,
    pinned in `Cargo.lock`.
  - `tests/no_network.rs` fails the build if a networking or JavaScript
    binding crate appears in the resolved dependency tree (command line
    and browser build) or if the source uses sockets or starts processes.
  - The browser page's Content-Security-Policy is
    `default-src 'none'; connect-src 'none'` (plus inline script,
    `wasm-unsafe-eval` and `form-action 'none'`), so the browser itself
    refuses any request. Its WebAssembly module's only import is a random
    number source (`crypto.getRandomValues`).
  - No telemetry, license check, update check or logging other than the
    summary printed on screen.
  - For defense in depth, run it on a machine or network segment without
    internet access; it works the same.
- **Pseudonyms are random**, 128 bits from the operating system's secure
  random number generator, not a hash or encoding of the MRN
  (`src/crosswalk.rs`, `new_pseudonym`).
- **The key file (crosswalk)** maps each pseudonym to the MRN and to the
  patient's index date. It is PHI-equivalent: anyone with it and the
  passphrase can link the de-identified data to patients.
  - Encrypted by default: AES-256-GCM, key from the passphrase via
    Argon2id (64 MiB, 3 passes), new random salt and nonce on every save;
    written atomically, mode 0600 on Unix.
  - Store it where your PHI lives (access-controlled share or encrypted
    volume), keep the passphrase in your password manager or secrets
    store, and **back up both**. Never send either to anyone outside your
    organization.
  - `--no-encrypt` stores it in plain JSON; only use it when the storage
    location is itself encrypted and access-controlled.
- **What leaves your environment** is only the de-identified file a user
  chooses to share: pseudonyms, day offsets, the index year, ages (`90+`
  from 90), sex, plan type, clinical codes, short coded results and
  their units, days' supply, whether the patient has died (yes or no),
  provider type and specialty, pathway
  information, and any columns the user explicitly kept with `--keep`
  (copied as they are, after a warning). See
  [Security model](#security-model) for residual risks.
- **Verify the build.** Check release checksums and Sigstore signatures,
  or build from source (below) and compare.

---

## What it does in detail

**De-identify** a CSV/TSV extract (one row per clinical event):

| Input column (any of these names) | Output |
|---|---|
| `mrn`, `medical_record_number`, `patient_id`, `patient`, `person_id`, `id` | `patient_id`: `pid_` + 32 lowercase hex digits (128 random bits). The same MRN gets the same pseudonym whenever you reuse the same key file. |
| `event_date` (or `date`, `service_date`, `encounter_date`, `date_of_service`), `scheduled_date`, `communication_date`, `referral_date`, `order_date` (or `date_ordered`), `assigned_since` | `day_offset`, `scheduled_day_offset`, `communication_day_offset`, `referral_day_offset`, `order_day_offset`, `assigned_since_day_offset`: whole days from the patient's index date (the patient's first event the first time the patient is seen, then kept in the key file so later extracts use the same frame). |
| `appointment_id` (or `appointment`, `appt_id`, `appointment_number`) | `appointment_id`: `apt_` + 32 lowercase hex digits (128 random bits), kept in the key file. The same appointment ID always gets the same stand-in, like MRNs. Optional: it tells CDQ which rows are the same booked visit or surgery. |
| `appointment_status` (or `appt_status`, `booking_status`) | Kept as written (`scheduled`, `completed`, `cancelled`, `rescheduled`, `no_show`). |
| the extract date (`--as-of`; default: the latest event on or before today) | `as_of_day_offset` per patient, and `index_year` (the year of the index date). |
| `date_of_birth` (or `dob`, `birth_date`), or `patient_age` | `patient_age` in whole years on the extract date; `"90+"` from 90. |
| `event_type`, `event_code`, `event_code_system`, `encounter_type`, `plan_type`, `sex`, social-needs flags, assigned pathway and status | Kept as they are. |
| Problem list: `active_diagnoses` (or `problem_list`, `active_problems`, `problems`; codes separated by `;` or `\|`), the code of a problem-list row (`event_type` `problem`, `problem_list`, `problem_list_entry`, `active_problem` or `diagnosis_list`), and `history_diagnoses` (or `resolved_diagnoses`, `past_diagnoses`, `problem_history`) | `active_diagnoses` and `history_diagnoses`, per patient, combined from every row. See [Problem-list status](#problem-list-status). |
| `result_value` | Kept when short and coded (`8.1`, `positive`); dropped when it looks like free text (over 40 characters or 4 words) or contains an email address, URL or phone-like number. |
| `result_unit` (or `result_units`, `lab_unit`, `unit_of_measure`, `uom`) | Kept when it is a known lab or vital-sign unit (`pg/mL`, `%`, `mL/min/1.73m2`); anything else, such as a name, date or number, is dropped and counted. |
| `days_supply` (or `DaysSupply`, `supply_days`, `days_supplied`, `day_supply`) | The number of days, when the cell is a whole number from 1 to 365 (`90`, or `90.0`, written as `90`). Anything else is dropped and counted. |
| `deceased` (or `is_deceased`, `patient_deceased`, `deceased_flag`) | `yes` when any of the patient's rows says so (`yes`, `true`, `1`, `Y`, `deceased`); no is left blank. Anything else is dropped and counted: a **date of death is never written**, so send yes or no. |
| `provider_type` (or `credential`), `specialty` (or `taxonomy`), `department` (or `clinic`), `referred_to_specialty` (or `referred_specialty`, `referral_specialty`) | Kept as written. These describe the clinician or clinic, not the patient. To leave them out, add `--drop-specialty-columns` on the command line or check *Leave out provider type and specialty* on the browser page. |
| Columns named with `--keep` (or in the browser page's *Other columns to keep* field) | Copied unchanged, under their own names, onto every event. Never an identifier or date column (see [Keeping other columns](#keeping-other-columns)). |
| Everything else: names, address, phone, email, `provider` (clinicians' names), NPI numbers, notes, any column it doesn't recognize | Dropped. Each run lists the dropped column names. |

Column names are matched ignoring upper/lower case, with spaces, dots and
dashes read as underscores. The full list of accepted names is in
`src/deid.rs` (`ALIASES`).

### Problem-list status

CDQ enrolls patients from `active_diagnoses`, so it must hold **active
problems only**. If your extract has a status column on problem-list
rows (`problem_status`, `clinical_status`, `problem_list_status` or
`diagnosis_status` on any row; a column named just `status` only on
problem-list rows, since elsewhere it may be a visit's or an order's):

- `active`, `chronic`, `current`, `ongoing`, `recurrence`, `relapse`: the
  code goes to `active_diagnoses`.
- `resolved`, `inactive`, `historical`, `history`, `past`, `remission`,
  `entered in error`, `refuted`, `ruled out`, `deleted`, `removed`,
  `discontinued`, `cancelled`: the code goes to `history_diagnoses`
  (separated by `;` in CSV output). CDQ uses history in step logic but
  never enrolls from it.
- No status, or a word not listed: the code stays in `active_diagnoses`,
  as before, and is counted as *no or an unrecognized status*.

A code that is active on any row is active. Each run prints the counts,
for example
`Problem list: 12 active, 4 history (...), 3 with no or an unrecognized status (kept as active).`
If the last number is high, your status values may use words the tool
doesn't know: map them to `active` or `resolved`.

### Keeping other columns

Your extract may have columns the tool doesn't know, such as a facility
type or a visit reason code, that the recipient of the data needs. By
default they are dropped. `--keep <COLUMN>` copies one through unchanged,
under its own name:

```sh
./cdq-pseudonym deidentify extract.csv --out deidentified.csv --key crosswalk.cdqkey \
  --keep facility_type --keep "Visit Reason Code"
# or: --keep facility_type,"Visit Reason Code"
```

- Names are matched the same way as every other column (case-insensitive;
  spaces, dots and dashes read as underscores). The output uses the name
  as written in the extract.
- **The tool refuses to keep an identifier or date column**, and stops with
  an error naming the column and the reason: patient ID/MRN columns (and
  SSNs), names, addresses (including street, city, county and ZIP code),
  phone and fax numbers, email addresses, NPI numbers, a column named
  `provider`, dates of birth, and any date column. A date column is
  recognized by its name (one containing `date`, `birth` or `timestamp`,
  or with `dob` or `dt` as a word, such as `admit_dt`) or by its content
  (any value that reads as a date).
  It also refuses names of columns it already reads (they have their own
  handling; `days_supply`, `result_unit` and `deceased` are accepted, but
  naming them changes nothing: they are read and checked either way) and
  names it writes itself (such as `day_offset`), and a name that matches no
  column.
- **Every run that keeps columns prints a warning** listing them: they are
  copied as is, not de-identified, so you must make sure they hold no
  identifiers (names, IDs, dates, addresses, contact details or free text).
  The name checks above catch common mistakes; they can't recognize every
  identifier.
- **CSV output:** each kept column is an extra column at the end of every
  row.
- **JSON output:** each kept column is a field on **every event**, holding
  that row's value as a string (`""` when the row has no value). Kept
  values are per event, because they come from event rows and can differ
  between a patient's events.

**Re-match** a result file with the key file: every row or object with a
`patient_id` found in the key file gets an `mrn`, and each
`<name>_day_offset` on that row or object gets a calendar `<name>_date`
next to it. Pseudonyms not in the key file are left unchanged and counted.

## The key file (crosswalk) and passphrase

The key file is JSON (`"format": "cdq-crosswalk"`) holding one entry per
patient: `{id, mrn, index_date}`, and, when the extract has an
`appointment_id` column, one entry per appointment: `{id, appointment_id}`
(file version 2; key files without appointments stay version 1, and both
versions open in this release).

- **Encrypted (default):** AES-256-GCM with a key derived from your
  passphrase by Argon2id (64 MiB memory, 3 passes, 1 lane, 16-byte random
  salt) and a 12-byte random nonce; salt and nonce are new on every save.
  A wrong passphrase or a modified file fails to open.
- **Passphrase:** typed at the prompt (not shown), or taken from the
  `CDQ_KEY_PASSPHRASE` environment variable. Passphrases typed at the
  prompt (and in the browser page) must be at least 12 characters.
- **Unencrypted (`--no-encrypt`, or an empty passphrase in the browser
  page):** the file is then as sensitive as the extract itself.
- Written atomically (via a temporary file and rename), with mode `0600`
  on Unix.
- **Back it up.** If the key file or its passphrase is lost, results can't
  be matched back to patients. There is no recovery, by design: the key
  file only ever exists where you keep it.

## Output format

`deidentify --out file.json` writes the patients, each with their events:

```json
{
  "client_id": "<your CDQ client id>",
  "pathway_ids": [],
  "patients": [
    {
      "patient_id": "pid_f1bf921c4f42bc8a9d6126ec7dce5a40",
      "index_year": 2026,
      "as_of_day_offset": 176,
      "patient_context": { "patient_age": 68, "patient_sex": "F", "plan_type": "medicare" },
      "events": [
        { "event_type": "diagnosis", "event_code": "E11.9", "event_code_system": "ICD-10", "day_offset": 0 },
        { "event_type": "lab", "event_code": "4548-4", "event_code_system": "LOINC", "result_value": "8.1", "day_offset": 22 }
      ]
    }
  ]
}
```

The file is shaped as a CDQ batch request (hence `client_id` and
`pathway_ids`; see [Using it with CDQ](#using-it-with-cdq)); other
recipients can ignore those two fields and read `patients`. Patient IDs
are `pid_` followed by exactly 32 lowercase hex digits. Exact dates are not
written, so they can't be reconstructed from the file alone. Columns kept
with `--keep` appear as fields on each event.

`--out file.csv` writes the same content as one row per event (columns
`patient_id`, `index_year`, `as_of_day_offset`, `event_type`, `day_offset`,
`event_code`, ..., then any kept columns), with the patient's columns
repeated on each row.

## Using it with CDQ

cdq-pseudonym is designed for use with
[CDQ (Clinical Deviation and Quality)](https://preacthealth.com/about-cdq.html)
from Preact Health. With CDQ:

- **Send CDQ the de-identified file only** (`deidentified.json`, or the CSV
  if CDQ asked for CSV). Never send the extract, the key file, its
  passphrase or re-matched results. Preact never has a copy of the key
  file, so Preact can't recover it if it's lost.
- **The JSON file is a CDQ batch request body.** Fill in `client_id` (your
  CDQ client ID) and `pathway_ids` (the pathways to evaluate, or leave the
  list empty) if you send it through the CDQ API. In the browser page,
  choose the *JSON (patients with their events; CDQ API request)* output.
  The CSV is for CDQ uploads that take day offsets.
- **CDQ's PHI screen** accepts the pseudonymous patient ID format
  (`pid_` followed by exactly 32 lowercase hex digits). Exact dates are not
  sent, so CDQ can't reconstruct them.
- **Provider type, specialty, department and referred-to specialty** are
  kept by default because CDQ reads them at analysis time, to compare care
  across specialties and to check that visits were with the right kind of
  clinician. `--drop-specialty-columns` leaves them out; CDQ's
  specialty-based checks then have less to go on.
- **The evaluation date.** Without `--as-of`, the tool uses the latest
  event date on or before today, as CDQ itself would choose.
- **Appointment IDs (optional).** Add `appointment_id` and
  `appointment_status` to booked visits and surgeries, and CDQ follows
  cancellations and moved dates: rows with the same appointment ID are one
  appointment, the latest row wins, a cancelled one is dropped and a moved
  one counts on its new date. CDQ's PHI screen accepts only the tool's
  stand-ins (`apt_` followed by exactly 32 lowercase hex digits) and
  refuses raw appointment IDs. Don't send encounter or visit numbers under
  another name: CDQ refuses those as account numbers.
- **Re-matching CDQ results.** Save CDQ's output (an API response as
  `.json`, or a CSV download) and run `rematch` on it with the same key
  file, or use box 2 of the browser page. Rows get an `mrn` and calendar
  dates next to each day offset, and an `original_appointment_id` next to
  each appointment stand-in.
- **Dates in CDQ's results are stand-ins.** CDQ evaluates every
  patient as of their `as_of_day_offset` and places that on the day it ran
  the file, so each date in a download is the real date moved by (run day
  − your `--as-of`): a file de-identified as of 9 December and run on
  10 December reads one day late. `rematch` puts the real dates back in
  place: every date column (`due_date`, `last_done_date`,
  `earliest_due_date`, `expected_date`, `actual_date`, `expected_by_date`,
  `window_open_date`, `trigger_date`, `assigned_since`, `hedis_last_date`,
  `evaluation_date`, …) and dates inside `note`, `what_to_do`,
  `top_actions`, `recommendation` and the other text columns. In a JSON
  API response, "day N" in `note`, `recommendation` and `implied_by`
  becomes a date too. It needs the run day, which it reads from the
  download's `evaluation_date` column (the worklists have one) or its file
  name (`cdq_deviations_2026-12-10_0932UTC.csv`; if you renamed the file,
  give `--run-date 2026-12-10`, or fill in *Day CDQ ran the file* on the
  browser page), and the evaluation date the file was made with, which the
  key file keeps per patient. Give `--as-of` when the key file is from
  before this was kept, or when the same patient was de-identified in
  extracts with different evaluation dates (the tool can't tell which one
  CDQ ran). When either date is unknown, `rematch` writes nothing and says
  what to give, rather than leave stand-ins mixed with real dates. Only
  rows of patients in the key file are moved: rows with any other ID (an
  exact-date upload, another key file) are left as they are. Don't run
  `rematch` twice on the same download: the dates would move twice.
- **Kept columns** (`--keep`) reach CDQ as extra event fields or CSV
  columns. Only keep a column CDQ has asked for, and only after checking
  it holds no identifiers.

## Build from source (for IT teams)

1. Install Rust (stable) from <https://rustup.rs> (Windows: run
   `rustup-init.exe` and accept the defaults; it may ask for the Visual
   Studio C++ Build Tools).
2. Get the source (clone the repository or download the source archive
   from the releases page) and, in its folder, run:

   ```sh
   cargo build --release --locked
   cargo test --locked
   ```

   The program is `target/release/cdq-pseudonym` (`cdq-pseudonym.exe` on
   Windows). `Cargo.lock` is committed so every build uses the exact,
   reviewed dependency versions. Build on each platform you need, or
   cross-compile.

The repository uses Git's SHA-256 object format, so cloning it needs Git
2.29 or later (2.42 or later recommended).

### Browser page build

```sh
rustup target add wasm32-unknown-unknown
web/build.sh                       # writes web/dist/cdq-pseudonym.html, prints its SHA-256
node web/smoke.mjs web/dist/cdq-pseudonym.html   # optional check (Node 18+)
```

`build.sh` compiles the library to WebAssembly (without the command-line
and clock crates) and inlines it, base64-encoded, into one HTML file
(about 570 KB). It needs `bash`, `python3` and `sha256sum`. The page
source is `web/index.html`; `web/dist/` is build output and not committed.

### Check a download is genuine

Compare the checksum with the one on the releases page:

- Windows (PowerShell): `Get-FileHash .\cdq-pseudonym.html -Algorithm SHA256`
- macOS: `shasum -a 256 cdq-pseudonym.html`
- Linux: `sha256sum cdq-pseudonym.html`

Every release file is also signed with [Sigstore](https://www.sigstore.dev/)
by the release workflow in this repository (`.github/workflows/release.yml`),
so the signature proves the file was built here from a tagged commit. With
[cosign](https://docs.sigstore.dev/cosign/system_config/installation/)
installed, download the file and its `.sigstore.json` bundle, then:

```bash
cosign verify-blob cdq-pseudonym.html \
  --bundle cdq-pseudonym.html.sigstore.json \
  --certificate-identity-regexp '^https://github.com/preacterik/preact-pseudonymizer/\.github/workflows/release\.yml@refs/tags/v' \
  --certificate-oidc-issuer https://token.actions.githubusercontent.com
```

It prints `Verified OK` for a genuine file.

## Security model

| Who | Has | Cannot |
|---|---|---|
| The recipient of the de-identified file (for example Preact, for CDQ) | Pseudonyms, day offsets, index years, ages (up to 89, or `90+`), sex, plan type, codes, short results and their units, days' supply, provider type and specialty, pathway names, and any columns you kept with `--keep`. | Map a pseudonym to a patient (it is random and the key file never leaves you). Recover exact dates without another real date tied to the patient. |
| You (the health system) | The extract, the key file, the re-matched results. | n/a: this is your data. |
| Someone who obtains the de-identified file | What the recipient has. | Re-identify without the key file, except by linking quasi-identifiers (below). |
| Someone who obtains the key file | MRN to pseudonym and index dates (if unencrypted, or with the passphrase). | Anything else, without the de-identified data or your results. |

Residual risks:

- **Quasi-identifiers.** Rare codes, age, sex and the pattern of day
  offsets could single out a patient to someone holding other data about
  them.
- **Identifiers inside short values.** The tool drops values that look like
  free text, but can't recognize every identifier hidden in a short code
  or result. Review your extract's columns.
- **Kept columns.** Columns kept with `--keep` are copied without any
  check of their values other than for dates. The tool refuses common
  identifier column names, but you are responsible for what they hold.
- **The program itself.** Build from source or verify the published
  checksum and signature; a tampered build could leak data.
- **Passphrase strength.** Argon2id slows guessing; a weak passphrase is
  still weak.

## Reporting a vulnerability

Please report security issues privately to **erik@preacthealth.com**, or
use GitHub's *Report a vulnerability* button on the Security tab. Please
don't open a public issue for a vulnerability. See [SECURITY.md](SECURITY.md).

## License

Apache License 2.0; see [LICENSE](LICENSE).
