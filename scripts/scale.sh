#!/usr/bin/env bash
# Size against time and peak memory of the pair chain, as a Markdown table.
# Usage: scripts/scale.sh [cores]   (default: all)
set -euo pipefail
cd "$(dirname "$0")/.."
cores=${1:-$(nproc)}
cargo build --locked --release -q -p suelovivo-interferometry --example chain_scale
target=$(cargo metadata --locked --format-version 1 --no-deps |
  sed -n 's/.*"target_directory":"\([^"]*\)".*/\1/p')

echo "$(grep -m1 'model name' /proc/cpuinfo | sed 's/.*: //'), $cores cores, $(date -I), load average at start $(cut -d' ' -f1 /proc/loadavg)"
echo
echo "Seconds per stage, shortest of three runs; amplitude includes the trial resampling it measures on."
echo
echo "| lines×samples | Mpx | geometry | amplitude | resample | interferogram | Goldstein | geocode | total s | peak MiB |"
echo "|---|---|---|---|---|---|---|---|---|---|"
for size in "375 1350" "750 2700" "1500 5400" "1500 10800"; do
  # shellcheck disable=SC2086
  taskset -c "0-$((cores - 1))" "$target/release/examples/chain_scale" $size
done
