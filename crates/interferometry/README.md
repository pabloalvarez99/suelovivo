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

`scripts/scale.sh`, on a machine shared with other work:

AMD Ryzen 7 7700X, 16 threads, 2026-12-28. Seconds per stage; amplitude
includes the trial resampling it measures on.

| lines×samples | Mpx | geometry | amplitude | resample | interferogram | Goldstein | geocode | total s | peak MiB |
|---|---|---|---|---|---|---|---|---|---|
| 375×1350 | 0.5 | 0.03 | 0.08 | 0.02 | 0.01 | 0.01 | 0.00 | 0.15 | 47 |
| 750×2700 | 2.0 | 0.14 | 0.40 | 0.08 | 0.02 | 0.07 | 0.03 | 0.75 | 81 |
| 1500×5400 | 8.1 | 0.37 | 1.15 | 0.32 | 0.10 | 0.21 | 0.07 | 2.23 | 272 |
| 1500×10800 | 16.2 | 0.48 | 2.04 | 0.57 | 0.15 | 0.32 | 0.13 | 3.69 | 531 |

The FFT and the resampler are scalar code; no explicit SIMD yet.
