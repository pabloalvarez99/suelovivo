# suelovivo-interferometry

Sentinel-1 TOPS pairs to geocoded interferograms: range-Doppler geometry over
terrain, deramping, resampling, amplitude correlation and enhanced spectral
diversity, coherence, Goldstein filtering and geocoding. The FFT is our own.

## What checks it

| Test | Against | Result |
|---|---|---|
| `tests/synth.rs` | `suelovivo-synth`, which shares no code with this crate; 15 dB noise, temporal coherence 0.9, 2×8 looks | offsets within 0.014 px; line-of-sight RMS 0.54 mm; coherence 0.869 (expected 0.860); a 0.02-line timing error recovered as 0.0199 |
| `tests/esa_grid.rs` | ESA's geolocation grid of a real Sentinel-1B annotation | range 1.7 mm, azimuth time 31 µs, ground 0.21 m |
| `scripts/determinism.sh` | itself: 1, 3 and all cores, and WebAssembly | same bytes |

The synthetic pair has no orbit errors, layover or backscatter that varies with
slope, so these are not the errors to expect from real data. No real pair has
been processed yet.

## Size against time and memory

`scripts/scale.sh`, on a machine shared with other work (load average above the
number of cores when this was measured, so an idle machine will do better):

AMD Ryzen 7 7700X 8-Core Processor, 16 threads, 2026-12-28, load average at start 37.73

Seconds per stage, shortest of three runs; amplitude includes the trial resampling it measures on.

| lines×samples | Mpx | geometry | amplitude | resample | interferogram | Goldstein | geocode | total s | peak MiB |
|---|---|---|---|---|---|---|---|---|---|
| 375×1350 | 0.5 | 0.06 | 0.35 | 0.05 | 0.01 | 0.03 | 0.00 | 0.51 | 47 |
| 750×2700 | 2.0 | 0.16 | 0.55 | 0.14 | 0.05 | 0.13 | 0.02 | 1.05 | 82 |
| 1500×5400 | 8.1 | 0.54 | 0.79 | 0.44 | 0.18 | 0.25 | 0.07 | 2.27 | 325 |
| 1500×10800 | 16.2 | 0.69 | 1.44 | 0.99 | 0.32 | 0.68 | 0.15 | 4.27 | 592 |

The FFT advances eight rows or columns together, which the compiler turns into
SIMD without `unsafe` and with the same bits as one at a time. `cargo run
--release -p suelovivo-interferometry --example fft_scale`, same machine,
nanoseconds per point and transform:

| size | one at a time, before | eight together |
|---|---|---|
| 32×32 | 25.7 | 12.9 |
| 64×64 | 23.8 | 9.8 |
| 128×128 | 21.5 | 13.1 |
| 256×256 | 23.2 | 15.0 |
| 512×512 | 28.1 | 14.3 |

The FFT is a small part of the chain above, which changes little. The resampler
is still scalar, and the WebAssembly build does not enable `simd128`.
