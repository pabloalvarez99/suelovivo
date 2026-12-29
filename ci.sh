#!/usr/bin/env bash
# Every check this repository has. `./ci.sh` runs all of it; GitHub Actions runs its parts side by side:
#   ./ci.sh rust | radar | illapel | determinism | web | browser
set -euo pipefail
cd "$(dirname "$0")"
# Never skip: a missing web is a failure, not a shorter run.
[ -f web/package.json ] || { echo "ci: web/package.json is missing" >&2; exit 1; }
# Each part writes how many checks it ran; the gate holds that against gate-minimums.json.
export GATE_REPORT="$PWD/target/gate-report.txt"
mkdir -p target && : > "$GATE_REPORT"
# The slow crates have a job of their own.
radar_crates=suelovivo-interferometry,suelovivo-synth
# Not a test crate: scripts/determinism.sh runs it.
not_in_rust=suelovivo-illapel,$radar_crates,suelovivo-determinism

# A check with nothing to count: it notes that it ran and passed.
checked() {
  local part=$1
  shift
  "$@"
  printf '%s\t1\n' "$part" >> "$GATE_REPORT"
}

# node --test, counted: $1 is the part, the rest are test files, relative to web/.
counted() {
  local part=$1 tap="$PWD/target/${1//\//-}.tap"
  shift
  rm -f "$tap"
  (cd web && node --test --test-reporter=spec --test-reporter-destination=stdout \
    --test-reporter=tap --test-reporter-destination="$tap" "$@")
  ./scripts/gate.py tap "$part" "$tap"
}

rust() {
  cargo fmt --all --check
  cargo clippy --locked --workspace --all-targets -- -D warnings
  # The gate's own tests, then every crate not listed above, crates/terreno included.
  python3 -B -m unittest discover -s scripts -p 'test_*.py'
  ./scripts/gate.py rust --except "$not_in_rust"
  # The series from images is too slow without optimisation.
  ./scripts/gate.py cargo chain-release -- --release -p suelovivo-timeseries --test chain
  checked wasm-build cargo build --locked --workspace --lib --target wasm32-unknown-unknown
  checked licences python3 -I scripts/third_party.py --check
}

radar() {
  ./scripts/gate.py rust --only "$radar_crates"
}

illapel() {
  ./scripts/gate.py rust --only suelovivo-illapel
}

determinism() {
  scripts/determinism.sh
}

web() {
  (cd web && npm ci --no-audit --no-fund && npm run lint && npm run prepare-data)
  counted web 'test/*.test.mjs'
}

browser() {
  (cd web && npm ci --no-audit --no-fund && npm run build)
  counted web-browser 'test/browser/*.test.mjs'
}

case "${1:-all}" in
  all)
    rust
    radar
    illapel
    determinism
    web
    browser
    ./scripts/gate.py check
    ;;
  rust | radar | illapel | determinism | web | browser) "$1" ;;
  *)
    echo "ci: unknown part: $1" >&2
    exit 1
    ;;
esac
