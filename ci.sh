#!/usr/bin/env bash
# Every check this repository has. GitHub Actions runs this same file.
set -euo pipefail
cd "$(dirname "$0")"
# A missing page is a failure, not a part to skip.
test -f web/package.json || { echo "ci.sh: web/package.json is missing" >&2; exit 1; }
cargo fmt --all --check
cargo clippy --locked --workspace --all-targets -- -D warnings
cargo test --locked --workspace
# The series from images is too slow without optimisation.
cargo test --locked --release -q -p suelovivo-timeseries --test chain
cargo build --locked --workspace --lib --target wasm32-unknown-unknown
scripts/determinism.sh
python3 -I scripts/third_party.py --check
cd web
npm ci --no-audit --no-fund
npm run lint
npm test
npm run build
npm run test:browser
