# Phase unwrapping

`suelovivo_unwrap::unwrap` takes wrapped radians and coherence on the same
radar grid. It returns phase in radians and a four-connected component label.
Label zero has NaN phase. Each positive label retains a separate unknown
integer offset even when its pixels have high coherence.

Use a stable reference within a component to convert to relative line-of-sight
displacement. Components with no reference cannot be compared to that ground.
Carry the mask and labels through geocoding. Interpolate only within a single
label. A missing value represents unknown displacement.

## Algorithm

The integer winding of the principal phase differences is the imbalance at
each face of the pixel graph. Merge faces across missing edges to retain the
winding of holes and the outer boundary. Solve a minimum-cost flow on the dual
graph with a network simplex. The integer cost for each turn on an edge is
`1 + round(99 * c²)`, where `c` is the lower coherence of its two pixels.
Tiles with zero net winding at every face need no cost graph.

Solve tiles with 48-pixel cores and 10-pixel halos. Mask both banks of each
nonzero flow inside the core and the two-pixel overlap. If a tile exceeds its
pivot budget, mask its reporting area. Integrate the surviving gradients across
tiles using exact integer cycle counts. Discard a connected region if two paths
to a pixel give different cycle counts inside one core. If the disagreement
appears after joining tiles, solve their connected regions independently.
Those labels cannot transfer a reference across the seam.

Mask coherence below 0.50. An edge is ambiguous if its wrapped gradient is
within `0.15 + 1.3 * (1 - c)` radians of half a cycle in either direction.
Both pixels are masked. These thresholds are heuristics. An exact integer
step is invisible to a single wrapped interferogram, even at high coherence.
Mask a pixel if two consecutive wrapped gradients along either axis differ
by more than half a cycle. A spike can have this signature even when all
local loops close.
The local tile objective places cuts and prices candidate gradients. It
provides neither a raster-wide optimum nor a statistical error bar.

## Accuracy

Run the exact tests, the exhaustive small-graph check, and the synthetic
measurement with independent seeds.

```sh
cargo test --locked -p suelovivo-unwrap
cargo run --locked --release -p suelovivo-unwrap --example cycle_errors -- 96 64 '' 501
```

Each synthetic case uses 64 scenes of 96 by 96 pixels. Coverage counts pixels
tied to the fixed corner reference. A wrong pixel differs from its known
integer phase cycle after the same reference. An unmarked jump joins two
published pixels and has the wrong integer phase gradient. The input-slip
denominator counts edges whose noisy true gradient exceeds half a cycle before
wrapping.

| Case | Anchored pixels / total | Wrong pixels / anchored | Unmarked jumps / published edges | Unmarked jumps / input slips |
| --- | ---: | ---: | ---: | ---: |
| Clean basin | 589,824 / 589,824 | 0 / 589,824 | 0 / 1,167,360 | none in input |
| Noisy basin | 564,085 / 589,824 | 16 / 564,085 | 6 / 1,084,667 | 6 / 3,500 |
| Weak corridor and masked hole | 254,651 / 589,824 | 0 / 254,651 | 0 / 498,995 | 0 / 9,255 |
| Exact two-cycle discontinuity | 589,824 / 589,824 | 294,912 / 589,824 | 6,144 / 1,167,360 | 6,144 / 6,144 |

The weak corridor separates the two banks. The corner fixes the gauge on one
bank. The other needs a separate reference. Across the exact two-cycle step the
input is indistinguishable from the clean basin, so the apparent absence of
the step is not evidence of stability. Temporal redundancy and ground
measurements are needed to check that case.

### Observed input and an independent unwrapping

`scripts/unwrap-asf.sh` compares the largest shared component with the published
SNAPHU result in an [ASF HyP3 sample archive](https://hyp3-examples.s3.amazonaws.com/Burst_InSAR/SampleProductPackage/S1_136231_IW2_20200604_20200616_VV_INT80_636B.zip).
The script caches the archive and checks its SHA-256. GDAL decodes the TIFFs
for the comparison and is outside the crate.

The overlapping component contains 278,246 of 285,053 pixels labeled by
SNAPHU. Relative to its median offset, 18 of 278,246 pixels differ by at least
one integer cycle. Six of 549,232 shared neighbor gradients differ by an
integer cycle. Fractional residual RMS is 0.090 radians. The comparison uses
geocoded rasters and measures agreement between two processors. It has no
independent ground-motion truth.

ASF DAAC HyP3 2024, using ISCE 2.6.3. Contains modified Copernicus Sentinel data
2020, processed by ESA. The dates are 2020-06-04 and 2020-06-16. The archive was
released on 2024-11-08. [Product metadata](https://hyp3-examples.s3.amazonaws.com/Burst_InSAR/SampleMetadata/S1_136231_IW2_20200604_20200616_VV_INT80_636B_README.md.pdf).
[Copernicus Sentinel data terms](https://cds.climate.copernicus.eu/licences/ec-sentinel).

### Scale

Run `nice -n 15 scripts/unwrap-scale.sh` on Linux. One release-mode process per
row and scene on one core of an 8-core desktop processor, with the machine under load. Time and peak RSS include
synthetic input generation and validation.

| Square side | Clean wall / CPU (s) | Weak corridor wall / CPU (s) | Clean peak RSS (MiB) | Weak corridor peak RSS (MiB) |
| ---: | ---: | ---: | ---: | ---: |
| 96 | 0.007 / 0.003 | 0.004 / 0.003 | 11.9 | 12.0 |
| 192 | 0.009 / 0.006 | 0.009 / 0.006 | 12.0 | 12.0 |
| 384 | 0.040 / 0.025 | 0.028 / 0.022 | 12.0 | 11.9 |
| 768 | 0.136 / 0.097 | 0.134 / 0.089 | 27.7 | 26.5 |
