#!/usr/bin/env bash
# Size against time and peak memory of the pair chain, as a Markdown table.
# Usage: scripts/scale.sh [cores]           sizes up to 16 Mpx (default: all cores)
#        scripts/scale.sh scene [bursts]    a whole Sentinel-1 scene, one burst at a
#                                           time (27 bursts: hours, mostly simulating)
set -euo pipefail
cd "$(dirname "$0")/.."
if [ "${1:-}" = scene ]; then
  cores=$(nproc) bursts=${2:-27}
else
  cores=${1:-$(nproc)} bursts=0
fi
cargo build --locked --release -q -p suelovivo-interferometry --example chain_scale
target=$(cargo metadata --locked --format-version 1 --no-deps |
  sed -n 's/.*"target_directory":"\([^"]*\)".*/\1/p')

echo "$(grep -m1 'model name' /proc/cpuinfo | sed 's/.*: //'), $cores cores, $(date -I), load average at start $(cut -d' ' -f1 /proc/loadavg)"
echo
if [ "$bursts" -gt 0 ]; then
  # Burst size of the IW1 annotation in crates/sar/tests/data; IW2 and IW3 are
  # somewhat wider. Each burst is its own process, so the scene is never whole
  # in memory.
  echo "| lines×samples | Mpx | geometry | amplitude | resample | interferogram | Goldstein | geocode | total s | peak MiB |"
  echo "|---|---|---|---|---|---|---|---|---|---|"
  rows=$(for ((burst = 1; burst <= bursts; burst++)); do
    "$target/release/examples/chain_scale" 1501 21632 "$burst" 1 | tee /dev/stderr
  done)
  echo "$rows"
  echo "$rows" | awk -F'|' -v n="$bursts" '{ total += $10; if ($11 > peak) peak = $11 }
    END { printf "\n%d bursts: %.0f s of processing, peak %d MiB per burst, %.0f such scenes a day.\n",
          n, total, peak, 86400 / total }'
  echo "Load average at end: $(cut -d' ' -f1 /proc/loadavg). Reading the files and unwrapping are not included."
  exit
fi
echo "Seconds per stage, shortest of three runs; amplitude includes the trial resampling it measures on."
echo
echo "| lines×samples | Mpx | geometry | amplitude | resample | interferogram | Goldstein | geocode | total s | peak MiB |"
echo "|---|---|---|---|---|---|---|---|---|---|"
for size in "375 1350" "750 2700" "1500 5400" "1500 10800"; do
  # shellcheck disable=SC2086
  taskset -c "0-$((cores - 1))" "$target/release/examples/chain_scale" $size
done
