#!/usr/bin/env bash
# Run one clean and one weak-corridor scene per process to measure peak RSS.
set -euo pipefail
cd "$(dirname "$0")/.."
export CARGO_BUILD_JOBS=${CARGO_BUILD_JOBS:-4}
cargo build --locked --release -p suelovivo-unwrap --example cycle_errors
target=$(cargo metadata --locked --format-version 1 --no-deps | jq -r .target_directory)
if (( $# == 0 )); then
    set -- 96 192 384 768
fi
for size in "$@"; do
    for scene in clean weak; do
        python3 - "$target/release/examples/cycle_errors" "$size" "$scene" <<'PY'
import resource
import subprocess
import sys
import time

binary, size, scene = sys.argv[1:]
start = time.perf_counter()
subprocess.run([binary, size, "1", scene, "101"], check=True)
usage = resource.getrusage(resource.RUSAGE_CHILDREN)
cpu = usage.ru_utime + usage.ru_stime
print(f"elapsed {time.perf_counter() - start:.3f} s, CPU {cpu:.3f} s, peak RSS {usage.ru_maxrss} KiB")
PY
    done
done
