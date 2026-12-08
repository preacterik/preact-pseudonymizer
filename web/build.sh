#!/usr/bin/env bash
# Build the offline browser page: the tool compiled to WebAssembly and
# inlined into one HTML file (dist/cdq-pseudonym.html) that a client opens
# from disk. The page loads nothing from anywhere.
set -euo pipefail
here="$(cd "$(dirname "$0")" && pwd)"
root="$(cd "$here/.." && pwd)"
target="${CARGO_TARGET_DIR:-$root/target}"
CARGO_PROFILE_RELEASE_DEBUG=false CARGO_PROFILE_RELEASE_STRIP=true \
  cargo build --manifest-path "$here/../Cargo.toml" --release --lib \
  --no-default-features --target wasm32-unknown-unknown
wasm="$target/wasm32-unknown-unknown/release/cdq_pseudonym.wasm"
mkdir -p "$here/dist"
python3 - "$here/index.html" "$wasm" "$here/dist/cdq-pseudonym.html" <<'PY'
import base64, sys
page, wasm, out = sys.argv[1:]
html = open(page, encoding="utf-8").read()
b64 = base64.b64encode(open(wasm, "rb").read()).decode()
assert "__WASM_BASE64__" in html
open(out, "w", encoding="utf-8").write(html.replace("__WASM_BASE64__", b64))
PY
sha256sum "$here/dist/cdq-pseudonym.html"
