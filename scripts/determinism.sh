#!/usr/bin/env bash
# Same input, same bytes: native with 1, 3 and all cores, and WebAssembly.
set -euo pipefail
cd "$(dirname "$0")/.."
cargo build --locked --release -q -p suelovivo-determinism
cargo build --locked --release -q -p suelovivo-determinism --lib --target wasm32-unknown-unknown
target=$(cargo metadata --locked --format-version 1 --no-deps |
  sed -n 's/.*"target_directory":"\([^"]*\)".*/\1/p')
bin=$target/release/suelovivo-determinism

reference=$("$bin")
echo "native, all cores: $reference"
check() {
  echo "$1: $2"
  [ "$2" = "$reference" ] || { echo "differs from the native run" >&2; exit 1; }
  # For the gate: this comparison was made and agreed.
  if [ -n "${GATE_REPORT:-}" ]; then printf 'determinism/%s\t1\n' "$1" >> "$GATE_REPORT"; fi
}
if command -v taskset >/dev/null; then
  allowed=$(taskset -cp $$ | sed 's/.*: //')
  first=${allowed%%[,-]*}
  check "native, 1 core" "$(taskset -c "$first" "$bin")"
  if [ "$(nproc)" -ge 3 ]; then
    cores=$(taskset -cp $$ | sed 's/.*: //' | tr ',' '\n' |
      while IFS=- read -r a b; do seq "$a" "${b:-$a}"; done | head -3 | paste -sd,)
    check "native, 3 cores" "$(taskset -c "$cores" "$bin")"
  fi
fi
check "wasm32" "$(node -e '
  const bytes = require("fs").readFileSync(process.argv[1]);
  WebAssembly.instantiate(bytes, {}).then(({ instance }) => {
    const value = BigInt.asUintN(64, instance.exports.suelovivo_digest());
    console.log(value.toString(16).padStart(16, "0"));
  });
' "$target/wasm32-unknown-unknown/release/suelovivo_determinism.wasm")"
