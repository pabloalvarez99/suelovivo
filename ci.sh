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

# node --test, counted: $1 is the part, the rest are test files relative to web/. Each file is
# noted as run, so that the gate sees one that no part takes.
counted() {
  local part=$1 tap="$PWD/target/${1//\//-}.tap"
  shift
  rm -f "$tap"
  (cd web && node --test --test-reporter=spec --test-reporter-destination=stdout \
    --test-reporter=tap --test-reporter-destination="$tap" "$@")
  ./scripts/gate.py tap "$part" "$tap"
  printf 'ran:web/%s\t1\n' "$@" >> "$GATE_REPORT"
}

# Every unit test file there is, whatever folder; the browser ones run apart.
unit_files() {
  (cd web && find test -name '*.test.*' -not -path 'test/browser/*' | sort)
}

rust() {
  cargo fmt --all --check
  cargo clippy --locked --workspace --all-targets -- -D warnings
  # The gate's own tests, then every crate not listed above, crates/terreno included.
  ./scripts/gate.py unittest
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
  local files
  files=()
  while IFS= read -r line || [ -n "$line" ]; do files+=("$line"); done < <(unit_files)
  counted web "${files[@]}"
}

browser() {
  (cd web && npm ci --no-audit --no-fund && npm run build)
  local files
  files=()
  while IFS= read -r line || [ -n "$line" ]; do files+=("$line"); done < <(cd web && find test/browser -name '*.test.*' | sort)
  counted web-browser "${files[@]}"
}

# gate-parts.txt is the one list of parts: a whole run takes them all, and the gate
# fails unless gate.yml starts exactly those.
# Not `mapfile`: the bash that macOS ships (3.2) does not have it.
parts=()
while IFS= read -r line || [ -n "$line" ]; do parts+=("$line"); done < gate-parts.txt

run() {
  case "$1" in
    rust | radar | illapel | determinism | web | browser) "$1" ;;
    *)
      echo "ci: unknown part: $1" >&2
      exit 1
      ;;
  esac
}

if [ $# -eq 0 ]; then
  for part in "${parts[@]}"; do run "$part"; done
  ./scripts/gate.py check
else
  # A job of gate.yml may hold several parts, joined by +.
  IFS=+ read -ra asked <<< "$*"
  for part in "${asked[@]}"; do
    read -ra words <<< "$part"
    run "${words[*]}"
  done
fi
