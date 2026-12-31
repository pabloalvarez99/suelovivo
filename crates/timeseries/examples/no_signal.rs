//! Unwrapping around ground that gives no signal, inside a strong narrow bowl:
//! how many published pixels are a cycle off, and how many get no value.
//!
//! `cargo run --release -p suelovivo-timeseries --example no_signal -- [seeds]`
//!
//! Wrapped phase without a radar simulation: a Gaussian bowl (8 pixels of
//! sigma) on a 96×96 grid, 0.2 rad of noise at coherence 0.9, and inside the
//! lost area a random phase at coherence 0.2. Published means: in the
//! component that covers the still ground (columns 0-23). The last column is
//! the control: every labeled pixel taken as it is, whatever its component,
//! which must go wrong where signal is cut off.

use std::f64::consts::{PI, TAU};
use suelovivo_timeseries::anchor;
use suelovivo_types::Raster;

#[path = "common/share.rs"]
#[allow(dead_code)]
mod share;

const SIDE: usize = 96;

struct Random(u64);

impl Random {
    fn uniform(&mut self) -> f64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        (self.0 >> 11) as f64 / (1u64 << 53) as f64
    }
}

/// Whether the pixel `(x, y)`, measured from the centre of the bowl, is lost.
type Lost = fn(f64, f64) -> bool;

fn main() {
    let seeds: u64 = std::env::args()
        .nth(1)
        .map_or(20, |a| a.parse().expect("seeds"));
    share::some(seeds);
    let shapes: [(&str, Lost); 4] = [
        ("disc of radius 8 in the middle", |x, y| x.hypot(y) < 8.0),
        ("ring 10-15 around the middle", |x, y| {
            (10.0..15.0).contains(&x.hypot(y))
        }),
        ("same ring, open on one side", |x, y| {
            (10.0..15.0).contains(&x.hypot(y)) && !(x > 0.0 && y.abs() < 3.0)
        }),
        ("band 6 wide across the middle", |_, y| y.abs() < 3.0),
    ];
    println!("{seeds} seeds per row\n");
    println!(
        "| lost area | peak, cycles | published inside the lost area | published, a cycle off | pixels with signal left without value | control: any component, a cycle off |"
    );
    println!("|---|---|---|---|---|---|");
    for (name, lost) in shapes {
        for peak in [0.5, 1.0, 2.0, 4.0, 8.0] {
            let (mut inside, mut hole, mut wrong, mut published, mut signal) = (0, 0, 0, 0, 0);
            let mut unanchored = 0;
            for seed in 1..=seeds {
                let mut random = Random(seed.wrapping_mul(0x9e37_79b9_7f4a_7c15) | 1);
                let at = |k: usize| {
                    (
                        (k % SIDE) as f64 - 60.0,
                        (k / SIDE) as f64 - SIDE as f64 / 2.0,
                    )
                };
                let truth: Vec<f64> = (0..SIDE * SIDE)
                    .map(|k| {
                        let (x, y) = at(k);
                        TAU * peak * (-(x * x + y * y) / 128.0).exp()
                    })
                    .collect();
                let gone: Vec<bool> = (0..SIDE * SIDE).map(|k| lost(at(k).0, at(k).1)).collect();
                let phase = Raster {
                    width: SIDE,
                    height: SIDE,
                    data: (0..SIDE * SIDE)
                        .map(|k| {
                            let noise = (-2.0 * (1.0 - random.uniform()).ln()).sqrt()
                                * (TAU * random.uniform()).cos();
                            let v = if gone[k] {
                                TAU * random.uniform()
                            } else {
                                truth[k] + 0.2 * noise
                            };
                            (v - TAU * ((v + PI) / TAU).floor()) as f32
                        })
                        .collect(),
                };
                let coherence = Raster {
                    width: SIDE,
                    height: SIDE,
                    data: gone.iter().map(|&g| if g { 0.2 } else { 0.9 }).collect(),
                };
                let still: Vec<bool> = (0..SIDE * SIDE).map(|k| k % SIDE < SIDE / 4).collect();
                let solved = suelovivo_unwrap::unwrap(&phase, &coherence);
                let tied = anchor(&solved.phase, &solved.component, &still);
                for k in 0..SIDE * SIDE {
                    let value = f64::from(tied.data[k]);
                    if gone[k] {
                        hole += 1;
                        inside += usize::from(value.is_finite());
                    } else {
                        signal += 1;
                        unanchored += usize::from(
                            solved.component.data[k] != 0
                                && (f64::from(solved.phase.data[k]) - truth[k]).abs() > PI,
                        );
                        if value.is_finite() {
                            published += 1;
                            wrong += usize::from((value - truth[k]).abs() > PI);
                        }
                    }
                }
            }
            println!(
                "| {name} | {peak} | {inside} of {hole} | {wrong} of {published} | {:.1} % | {unanchored} |",
                100.0 * (signal - published) as f64 / signal as f64
            );
        }
    }
}
