# Security policy

## Reporting a vulnerability

Please report security issues privately, either:

- by email to **erik@preacthealth.com**, or
- with GitHub's **Report a vulnerability** button on this repository's
  Security tab.

Please don't open a public issue for a vulnerability. Include what you
found, how to reproduce it, and the version or commit. We aim to reply
within five business days.

Never send real patient data, extracts or key files with a report: use
synthetic data.

## Supported versions

Only the latest release gets fixes.

## Verifying releases

Release files are built by `.github/workflows/release.yml` from a tagged
commit, listed with SHA-256 checksums in `SHA256SUMS`, and each signed with
Sigstore (keyless, tied to this repository's workflow). The README's
"Check a download is genuine" section shows how to verify them.
