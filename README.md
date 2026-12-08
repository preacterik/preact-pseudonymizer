# cdq-pseudonym

De-identify a patient extract **on your own computer** before you send it
to CDQ (Clinical Deviation Quality), and match CDQ's results back to your
patients afterwards.

- Patient MRNs, names, dates of birth and calendar dates **never leave your
  computer**. The tool has no network code at all.
- Each patient gets a **random** pseudonym such as
  `pid_f1bf921c4f42bc8a9d6126ec7dce5a40`. It is not calculated from the MRN.
  The only link between a pseudonym and a patient is a **key file** (the
  "crosswalk") that you keep.

> **What the de-identified file contains.** No information that identifies a
> patient: no names, MRNs, dates of birth, calendar dates, addresses, phone
> numbers or e-mail addresses. The only clinician information that can remain
> is a name that is part of a clinic or department title (for example
> "Smith Family Medicine"). An organization that doesn't want to send those
> titles can leave the specialty and department columns out
> (the "Leave out provider type and specialty" checkbox on the browser page,
> or `--drop-specialty-columns` on the command line).

The tool is open source so that you, or your IT and security team, can read
it and build it yourselves.

Contents:
[Quick start: browser page](#quick-start-a-browser-page-nothing-to-install) ·
[Quick start: command line](#quick-start-command-line-windows-macos-linux) ·
[If something goes wrong](#if-something-goes-wrong) ·
[What to tell your IT/security team](#what-to-tell-your-itsecurity-team) ·
[What it does](#what-it-does-in-detail) ·
[Key file and passphrase](#the-key-file-crosswalk-and-passphrase) ·
[Output format](#output-format-cdq-accepts) ·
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
   organisation's password manager **before** you start. You will need it
   every time you use the tool with the same key file.
3. **A folder** to work in that only you (or your team) can access, for
   example `Documents\CDQ` on Windows or `Documents/CDQ` on a Mac. Keep the
   extract, the key file and the re-matched results there.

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
> <https://github.com/preacterik/cdq-pseudonym/releases/latest>. Until then,
> ask your IT team to build the page
> ([Build from source](#build-from-source-for-it-teams)).

**Download (once)**

1. Open the releases page above and download **`cdq-pseudonym.html`**.
2. Move it from *Downloads* into your CDQ folder.
3. *(Optional, recommended)* Check the file is genuine: compare its SHA-256
   checksum with the one listed on the releases page
   ([how](#check-a-download-is-genuine)).

**De-identify an extract**

1. Double-click `cdq-pseudonym.html`. It opens in your browser (Edge,
   Chrome, Firefox or Safari). You'll see two boxes: *1. De-identify an
   extract* and *2. Re-match CDQ results to MRNs*.
2. In box 1, under **Extract**, click *Choose file* / *Browse* and pick
   your CSV.
3. **Existing crosswalk:** leave empty the first time. Every later time,
   pick the key file you saved last time (`crosswalk.cdqkey.json`) so each
   patient keeps the same pseudonym.
4. **Evaluation (extract) date:** the date the extract was pulled.
   Optional; if empty, the latest event date is used.
5. **Crosswalk passphrase:** type your passphrase. **Always fill this in.**
   If you leave it empty the key file is saved unencrypted.
6. **Output:** leave *JSON (CDQ API request)* unless CDQ asked you for CSV.
7. Click **De-identify**. After a few seconds you'll see something like:

   ```
   2 patients (2 new), 4 events, as of 2026-06-30. Saved the de-identified
   file and the crosswalk (encrypted). Columns dropped: Last Name,
   First Name, Phone, provider, notes.
   ```

   Two files appear in your *Downloads* folder:
   - **`deidentified.json`**: this is the file you send to CDQ.
   - **`crosswalk.cdqkey.json`**: the key file. **Move it into your CDQ
     folder now and never send it to anyone.** If your browser saved an
     older copy, it may be named `crosswalk.cdqkey (1).json`: keep the
     newest one.
8. Open `deidentified.json` in Notepad/TextEdit if you'd like to look: it
   contains `pid_...` IDs and day numbers, and no MRNs, names or dates.

**Re-match CDQ's results**

1. Save the results file CDQ gave you (`.json` or `.csv`) to your CDQ
   folder.
2. Open `cdq-pseudonym.html` again. In box 2, pick the **CDQ results**
   file, the **Crosswalk** (`crosswalk.cdqkey.json`), and type the
   **passphrase**.
3. Click **Re-match**. You'll see, for example,
   `12 rows: 12 matched, 0 not in this crosswalk.`
4. **`rematched.json`** (or `.csv`) appears in *Downloads*. It now has an
   `mrn` column and real dates next to each day number. It contains
   patient identifiers: move it to your CDQ folder and handle it like any
   other PHI.

---

## Quick start: command line (Windows, macOS, Linux)

> **Releases are not published yet.** Downloads will be at
> <https://github.com/preacterik/cdq-pseudonym/releases/latest>. File names
> below may change with the first release.

### Windows

1. **Download** `cdq-pseudonym-windows-x86_64.zip` from the releases page.
2. **Unzip:** in *Downloads*, right-click the zip > **Extract All...** >
   choose your CDQ folder (for example `C:\Users\<you>\Documents\CDQ`) >
   **Extract**. The folder now contains `cdq-pseudonym.exe`.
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
6. **Re-match** CDQ's results (save them in the same folder first, for
   example as `cdq-results.json`):

   ```powershell
   .\cdq-pseudonym.exe rematch cdq-results.json --out results-with-mrn.json --key crosswalk.cdqkey
   ```

If Windows shows *"Windows protected your PC"* the first time, see
[If something goes wrong](#if-something-goes-wrong).

### macOS

1. **Download** `cdq-pseudonym-macos.zip` from the releases page.
2. **Unzip:** double-click the zip in *Downloads*. Move the resulting
   `cdq-pseudonym` file into your CDQ folder (for example
   `Documents/CDQ`).
3. **Put your extract** (for example `extract.csv`) in the same folder.
4. **Open Terminal in that folder:** open **Terminal** (Applications >
   Utilities > Terminal), type `cd ` (with a space after it), drag the CDQ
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
   ./cdq-pseudonym rematch cdq-results.json --out results-with-mrn.json --key crosswalk.cdqkey
   ```

### Linux

```sh
# Download cdq-pseudonym-linux-x86_64.tar.gz from the releases page, then:
tar -xzf cdq-pseudonym-linux-x86_64.tar.gz
cd cdq-pseudonym-linux-x86_64
./cdq-pseudonym deidentify extract.csv --out deidentified.json --key crosswalk.cdqkey
./cdq-pseudonym rematch cdq-results.json --out results-with-mrn.json --key crosswalk.cdqkey
```

### What success looks like

De-identify:

```
4 rows, 2 patients (2 new), 4 events, evaluated as of 2026-06-30.
Left out: 0 rows without a patient, 0 without a date, 0 unreadable dates, 1 free-text results, 0 unreadable assignment dates.
Columns dropped: Last Name, First Name, Phone, provider, notes
Wrote deidentified.json and the crosswalk crosswalk.cdqkey (encrypted). Keep the crosswalk in your environment.
```

Check the *Columns dropped* line: these columns were **not** sent. If a
column you expected CDQ to receive is listed there, its name isn't one the
tool recognises ([column names](#what-it-does-in-detail)); rename it in
the CSV and run again.

Re-match:

```
3 rows: 2 matched to MRNs, 1 pseudonyms not in this crosswalk. results-with-mrn.json holds MRNs: keep it in your environment.
```

### Where the files are

All in the folder you ran the command in:

| File | What it is | Send to CDQ? |
|---|---|---|
| `extract.csv` | Your original extract | **No** |
| `deidentified.json` | De-identified data | **Yes**, this one only |
| `crosswalk.cdqkey` | The key file (encrypted) | **No, never** |
| `results-with-mrn.json` | CDQ's results with MRNs added | **No** |

### Next month

Run the same `deidentify` command with the **same** `--key crosswalk.cdqkey`
and your passphrase. Existing patients keep their pseudonyms; new patients
are added to the key file. Use a new key file only if you deliberately want
everyone to get new pseudonyms (old CDQ results can then only be matched
with the old key file).

### Optional settings

- `--as-of 2026-06-30`: the date the extract was pulled (default: the
  latest event date on or before today).
- `--out deidentified.csv`: write CSV instead of JSON.
- `.tsv` input files are read as tab-separated.
- `--drop-specialty-columns`: leave out the provider type, specialty,
  department and referred-to specialty columns (they are kept by
  default). The browser page has the same choice as a tick box.
- `--no-encrypt`: save the key file unencrypted. Only if your IT team
  protects the folder another way; see below.
- For scheduled runs, the passphrase can come from the environment variable
  `CDQ_KEY_PASSPHRASE` instead of being typed (ask your IT team; don't put
  it in a script file).

---

## If something goes wrong

| You see | What it means | What to do |
|---|---|---|
| Windows: *"Windows protected your PC"* | The program isn't yet code-signed, so Windows doesn't recognise it. | Check the [checksum](#check-a-download-is-genuine), then click **More info > Run anyway**. Or ask IT to approve it, or use the browser page. |
| macOS: *"cannot be opened because the developer cannot be verified"* | The program isn't yet notarised by Apple. | Run the `xattr` line in step 5 above, or System Settings > Privacy & Security > **Open Anyway**. |
| `... is not recognized as the name of a cmdlet` (Windows) or `command not found` (macOS/Linux) | PowerShell/Terminal isn't in the folder with the program, or `.\` / `./` is missing. | Re-open PowerShell/Terminal in the CDQ folder (step 4) and copy the command exactly, including `.\` or `./`. |
| `Error: couldn't read extract.csv: ...` | The file isn't in this folder or has a different name. | Check the name (Windows may hide `.csv`), or drag the file into the window to paste its full path. |
| `Error: the extract has no patient identifier (mrn or patient_id) column` | No column is named like a patient ID. | Rename the ID column to `mrn`. |
| `Error: no readable event dates: give --as-of` | No date column was recognised or readable. | Name the date column `event_date`, use dates like `2026-01-27` or `01/27/2026`, or add `--as-of`. |
| `Error: --out must end in .json or .csv` | Wrong output file name. | Use `--out deidentified.json` or `--out deidentified.csv`. |
| `Error: the crosswalk couldn't be decrypted: wrong passphrase, or the file was changed` | Wrong passphrase, or a damaged/edited key file. | Check the passphrase in your password manager (it's case-sensitive). Restore the key file from backup. |
| `Error: the crosswalk file doesn't exist` (re-match) | Wrong key file name or folder. | Point `--key` at the key file you used to de-identify. |
| `Error: not a CDQ crosswalk file: ...` | The file given to `--key` isn't a key file. | Use the key file the tool created (`crosswalk.cdqkey`, or `crosswalk.cdqkey.json` from the browser). |
| `Error: use a passphrase of at least 12 characters` / `the passphrases don't match` | As it says. | Run again with a longer passphrase typed the same both times. |
| Re-match says many rows are *not in this crosswalk* | The results came from data de-identified with a different key file. | Use the key file from that de-identification run. |
| A column you need is in *Columns dropped* | Its name isn't recognised. | Rename it to one of the [names below](#what-it-does-in-detail). |
| **Lost the key file or passphrase** | CDQ's results can't be matched back to patients. Nobody, including Preact, can recover them. | Restore from backup. Otherwise start again with a new key file. |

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
  - No telemetry, licence check, update check or logging other than the
    summary printed on screen.
  - For defence in depth, run it on a machine or network segment without
    internet access; it works the same.
- **Pseudonyms are random**, 128 bits from the operating system's secure
  random number generator, not a hash or encoding of the MRN
  (`src/crosswalk.rs`, `new_pseudonym`).
- **The key file (crosswalk)** maps each pseudonym to the MRN and to the
  patient's index date. It is PHI-equivalent: anyone with it and the
  passphrase can link CDQ data to patients.
  - Encrypted by default: AES-256-GCM, key from the passphrase via
    Argon2id (64 MiB, 3 passes), new random salt and nonce on every save;
    written atomically, mode 0600 on Unix.
  - Store it where your PHI lives (access-controlled share or encrypted
    volume), keep the passphrase in your password manager or secrets
    store, and **back up both**. Never send either to Preact or CDQ.
  - `--no-encrypt` stores it in plain JSON; only use it when the storage
    location is itself encrypted and access-controlled.
- **What leaves your environment** is only the de-identified file a user
  chooses to send: pseudonyms, day offsets, the index year, ages (`90+`
  from 90), sex, plan type, clinical codes, short coded results and pathway
  information. See [Security model](#security-model) for residual risks.
- **Verify the build.** Check release checksums, or build from source
  (below) and compare.

---

## What it does in detail

**De-identify** a CSV/TSV extract (one row per clinical event):

| Input column (any of these names) | Output |
|---|---|
| `mrn`, `medical_record_number`, `patient_id`, `patient`, `person_id`, `id` | `patient_id`: `pid_` + 32 lowercase hex digits (128 random bits). The same MRN gets the same pseudonym whenever you reuse the same key file. |
| `event_date` (or `date`, `service_date`, `encounter_date`, `date_of_service`), `scheduled_date`, `communication_date`, `referral_date`, `assigned_since` | `day_offset`, `scheduled_day_offset`, `communication_day_offset`, `referral_day_offset`, `assigned_since_day_offset`: whole days from the patient's index date (the patient's first event the first time the patient is seen, then kept in the key file so later extracts use the same frame). |
| the extract date (`--as-of`; default: the latest event on or before today) | `as_of_day_offset` per patient, and `index_year` (the year of the index date). |
| `date_of_birth` (or `dob`, `birth_date`), or `patient_age` | `patient_age` in whole years on the extract date; `"90+"` from 90. |
| `event_type`, `event_code`, `event_code_system`, `encounter_type`, `plan_type`, `sex`, problem list, social-needs flags, assigned pathway and status | Kept as they are. |
| `result_value` | Kept when short and coded (`8.1`, `positive`); dropped when it looks like free text (over 40 characters or 4 words) or contains an e-mail address, URL or phone-like number. |
| `provider_type` (or `credential`), `specialty` (or `taxonomy`), `department` (or `clinic`), `referred_to_specialty` | Kept as written. These describe the clinician or clinic, not the patient, and CDQ uses them to compare care across specialties. To leave them out, add `--drop-specialty-columns` on the command line or tick *Leave out provider type and specialty* on the browser page. |
| Everything else: names, address, phone, e-mail, `provider` (clinicians' names), NPI numbers, notes, any column it doesn't recognise | Dropped. Each run lists the dropped column names. |

Column names are matched ignoring upper/lower case, with spaces, dots and
dashes read as underscores. The full list of accepted names is in
`src/deid.rs` (`ALIASES`).

**Re-match** a CDQ result file with the key file: every row or object
with a `patient_id` found in the key file gets an `mrn`, and each
`<name>_day_offset` on that row or object gets a calendar `<name>_date`
next to it. Pseudonyms not in the key file are left unchanged and counted.

## The key file (crosswalk) and passphrase

The key file is JSON (`"format": "cdq-crosswalk"`) holding one entry per
patient: `{id, mrn, index_date}`.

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
- **Back it up.** If the key file or its passphrase is lost, CDQ's results
  can't be matched back to patients. There is no recovery from Preact, by
  design: Preact never has a copy.

## Output format CDQ accepts

`deidentify --out file.json` writes a CDQ batch request body:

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

Fill in `client_id` and `pathway_ids` if you send it through the CDQ API.
Patient IDs are `pid_` followed by exactly 32 lowercase hex digits; CDQ's
PHI screen accepts this format as a pseudonymous patient ID. Exact dates
are not sent, so CDQ can't reconstruct them. `--out file.csv` writes the
same content as one row per event (columns `patient_id`, `index_year`,
`as_of_day_offset`, `event_type`, `day_offset`, `event_code`, ...), for
uploads that take day offsets.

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
  --certificate-identity-regexp '^https://github.com/preacterik/cdq-pseudonym/\.github/workflows/release\.yml@refs/tags/v' \
  --certificate-oidc-issuer https://token.actions.githubusercontent.com
```

It prints `Verified OK` for a genuine file.

## Security model

| Who | Has | Cannot |
|---|---|---|
| Preact / CDQ | Pseudonyms, day offsets, index years, ages (up to 89, or `90+`), sex, plan type, codes, short results, pathway names. | Map a pseudonym to a patient (it is random and the key file never leaves you). Recover exact dates without another real date tied to the patient. |
| You (the health system) | The extract, the key file, the re-matched results. | n/a: this is your data. |
| Someone who obtains CDQ's data | What Preact has. | Re-identify without the key file, except by linking quasi-identifiers (below). |
| Someone who obtains the key file | MRN to pseudonym and index dates (if unencrypted, or with the passphrase). | Anything else, without CDQ's data or your results. |

Residual risks:

- **Quasi-identifiers.** Rare codes, age, sex and the pattern of day
  offsets could single out a patient to someone holding other data about
  them.
- **Identifiers inside short values.** The tool drops values that look like
  free text, but can't recognise every identifier hidden in a short code
  or result. Review your extract's columns.
- **The program itself.** Build from source or verify the published
  checksum; a tampered build could leak data.
- **Passphrase strength.** Argon2id slows guessing; a weak passphrase is
  still weak.

## Reporting a vulnerability

Please report security issues privately to **erik@preacthealth.com**, or
use GitHub's *Report a vulnerability* button on the Security tab. Please
don't open a public issue for a vulnerability. See [SECURITY.md](SECURITY.md).

## License

Apache License 2.0; see [LICENSE](LICENSE).
