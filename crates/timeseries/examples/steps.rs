//! A sharp step in the ground, through unwrapping and the series: how often
//! it comes out as unknown, flagged, right, or silently wrong.
//!
//! `cargo run --release -p suelovivo-timeseries --example steps -- [seeds] [dates]`
//!
//! Phase stacks without a radar simulation: 8 dates (or as asked, 3 at least) every 12 days, each tied
//! to the two before it, 0.2 rad of noise per interferogram, coherence 0.9.
//! The right half of the grid moves away from the satellite as a block, either
//! at a steady rate or all at once half way through the dates.
//!
//! The documented tables are from commit 82b4bce. Since then there is no rate
//! under 360 days, and short stacks come out as unknown.

use std::f64::consts::{PI, TAU};
use suelovivo_timeseries::{Network, Pair, anchor, closure_errors, invert_stack};
use suelovivo_types::Raster;

const SIDE: usize = 96;
const WAVELENGTH: f64 = 0.055_465_76;

fn main() {
    let seeds: u64 = std::env::args()
        .nth(1)
        .map_or(8, |a| a.parse().expect("seeds"));
    let dates: usize = std::env::args()
        .nth(2)
        .map_or(8, |a| a.parse().expect("dates"));
    assert!(dates >= 3, "closure needs three dates");
    let network = Network {
        days: (0..dates).map(|d| 12.0 * d as f64).collect(),
        pairs: (1..dates)
            .flat_map(|second| {
                (second.saturating_sub(2)..second).map(move |first| Pair { first, second })
            })
            .collect(),
    };
    let still: Vec<bool> = (0..SIDE * SIDE).map(|k| k % SIDE < SIDE / 4).collect();
    println!(
        "{dates} dates, {seeds} seeds per row, {} pixels that moved in each\n",
        SIDE * SIDE / 2
    );
    println!(
        "| step | cycles | unknown | a triplet fails | right | silently wrong | of those, reads as still |"
    );
    println!("|---|---|---|---|---|---|---|");
    for sudden in [false, true] {
        for cycles in [0.3, 1.0, 1.7, 1.85, 2.0, 2.15, 2.35] {
            let (mut unknown, mut flagged, mut right, mut wrong, mut quiet) = (0, 0, 0, 0, 0);
            for seed in 1..=seeds {
                let mut state = seed.wrapping_mul(0x9e37_79b9_7f4a_7c15) | 1;
                let mut noise = move || {
                    (0..12)
                        .map(|_| {
                            state ^= state << 13;
                            state ^= state >> 7;
                            state ^= state << 17;
                            (state >> 40) as f64 / 16_777_216.0
                        })
                        .sum::<f64>()
                        - 6.0
                };
                // Phase of each date on the moved half, radians.
                let at = |date: usize| {
                    TAU * cycles
                        * if sudden {
                            f64::from(u8::from(date >= dates / 2))
                        } else {
                            date as f64
                        }
                };
                let coherence = Raster {
                    width: SIDE,
                    height: SIDE,
                    data: vec![0.9_f32; SIDE * SIDE],
                };
                let mut metres = Vec::new();
                let mut radians = Vec::new();
                for pair in &network.pairs {
                    let wrapped = Raster {
                        width: SIDE,
                        height: SIDE,
                        data: (0..SIDE * SIDE)
                            .map(|k| {
                                let moved = k % SIDE >= SIDE / 2;
                                let truth = if moved {
                                    at(pair.second) - at(pair.first)
                                } else {
                                    0.0
                                };
                                let v = truth + 0.2 * noise();
                                (v - TAU * ((v + PI) / TAU).floor()) as f32
                            })
                            .collect(),
                    };
                    let solved = suelovivo_unwrap::unwrap(&wrapped, &coherence);
                    let tied = anchor(&solved.phase, &solved.component, &still);
                    // Phase grows with range: motion toward the satellite is negative.
                    metres.push(Raster {
                        data: tied
                            .data
                            .iter()
                            .map(|&p| (-f64::from(p) * WAVELENGTH / (4.0 * PI)) as f32)
                            .collect(),
                        ..tied.clone()
                    });
                    radians.push(tied);
                }
                let weights = vec![coherence.clone(); network.pairs.len()];
                let series = invert_stack(&network, &metres, &weights);
                let closure = closure_errors(&network, &radians);
                let rate = if sudden {
                    // Least squares slope of a step half way through.
                    let x: Vec<f64> = network.days.iter().map(|d| d / 365.25).collect();
                    let mean = x.iter().sum::<f64>() / dates as f64;
                    let up: f64 = x.iter().enumerate().map(|(d, x)| (x - mean) * at(d)).sum();
                    up / x.iter().map(|x| (x - mean).powi(2)).sum::<f64>()
                } else {
                    TAU * cycles / (12.0 / 365.25)
                } * -WAVELENGTH
                    / (4.0 * PI);
                for k in (0..SIDE * SIDE).filter(|&k| k % SIDE >= SIDE / 2) {
                    let v = f64::from(series.velocity.data[k]);
                    let half = f64::from(series.velocity_ci95.data[k]);
                    if !v.is_finite() {
                        unknown += 1;
                    } else if closure.failed.data[k] > 0 {
                        flagged += 1;
                    } else if (v - rate).abs() <= half.max(0.005) {
                        right += 1;
                    } else {
                        wrong += 1;
                        quiet += usize::from(v.abs() <= half.max(0.005));
                    }
                }
            }
            let all = (seeds as usize * SIDE * SIDE / 2) as f64;
            let percent = |n: usize| 100.0 * n as f64 / all;
            println!(
                "| {} | {cycles} | {:.1} % | {:.1} % | {:.1} % | {:.1} % | {:.1} % |",
                if sudden { "all at once" } else { "per 12 days" },
                percent(unknown),
                percent(flagged),
                percent(right),
                percent(wrong),
                percent(quiet),
            );
        }
    }
}
