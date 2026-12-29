# suelovivo-synth

Synthetic Sentinel-1 pairs with known ground motion, relief, atmosphere and
noise. It is the truth the processing chain is measured against.

## Size against time and memory

`cargo run --release -p suelovivo-synth --example scale`, one burst, default
scene, AMD Ryzen 7 7700X (16 threads), 2026-12-28:

| lines x samples | Mpx | threads | s | Mpx/s | peak MiB |
|---|---:|---:|---:|---:|---:|
| 256 x 768 | 0.20 | 8 | 1.02 | 0.19 | 52 |
| 512 x 1536 | 0.79 | 8 | 4.01 | 0.20 | 190 |
| 1024 x 3072 | 3.15 | 8 | 15.64 | 0.20 | 733 |
| 1500 x 8192 | 12.29 | 8 | 69.20 | 0.18 | 2824 |
| 1024 x 3072 | 3.15 | 1 | 112.77 | 0.03 | 733 |
| 1024 x 3072 | 3.15 | 2 | 45.27 | 0.07 | 733 |
| 1024 x 3072 | 3.15 | 4 | 21.94 | 0.14 | 733 |
| 1024 x 3072 | 3.15 | 16 | 14.00 | 0.22 | 734 |

The machine was busy with other work (load average 16 to 20), so the times are
upper bounds and the thread rows do not show how it scales. Peak memory grows
with size, about 240 bytes per pixel: a full burst (about 1500 x 21000) would
need roughly 7 GiB (extrapolated, not run).

## Stacks for time series

`Scene::stack` takes dates, the motion reached by each and their orbit
positions, and makes images and truth one date at a time. The scatterers are the
same on every date; water vapour, thermal noise and the changed part of the
surface are drawn anew, with coherence
`persistent + (1 - persistent) * exp(-interval / coherence_days)` between any
two dates (times the thermal and baseline terms). `tests/stack.rs` checks that
on the images, including between two dates that are not the reference.

Each date has its own atmosphere, the first one included, so the difference
between two dates has about 1.4 times the stated rms.
