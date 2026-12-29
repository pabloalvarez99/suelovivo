#!/usr/bin/env bash
# Compare with one public ASF HyP3 product. GDAL only decodes the input TIFFs.
set -euo pipefail
cd "$(dirname "$0")/.."
id=S1_136231_IW2_20200604_20200616_VV_INT80_636B
cache=${1:-target/sol-audit/asf}
mkdir -p "$cache"
archive=$cache/$id.zip
if [[ ! -s "$archive" ]]; then
    url=https://hyp3-examples.s3.amazonaws.com/Burst_InSAR/SampleProductPackage/$id.zip
    curl -LfsS --max-time 120 "$url" -o "$archive.part"
    mv "$archive.part" "$archive"
fi
printf '%s  %s\n' 7925467f7b005a800526e8efdd22444fa4e0b02e3ad418876a8f2ff12fa40a8e "$archive" |
    sha256sum --status --check
unzip -qn "$archive" -d "$cache"
for layer in wrapped_phase corr unw_phase conncomp; do
    gdal_translate -q -of ENVI -ot Float32 "$cache/$id/${id}_$layer.tif" "$cache/$layer.f32"
    rg -q '^byte order = 0$' "$cache/$layer.hdr"
done
read -r width height < <(gdalinfo -json "$cache/$id/${id}_wrapped_phase.tif" | jq -r '.size | @tsv')
cargo run --locked --release -p suelovivo-unwrap --example compare_asf -- "$cache" "$width" "$height"
