//! A sharp step in the ground, through unwrapping and the series: how often
//! it comes out as unknown, flagged, right, or silently wrong.
//!
//! `cargo run --release -p suelovivo-timeseries --example steps -- [seeds] [dates]`
//!
//! Phase stacks without a radar simulation: 31 dates (or as asked) every 12 days, each tied
//! to the two before it, 0.2 rad of noise per interferogram, coherence 0.9.
//! The right half of the grid moves away from the satellite as a block, either
//! at a steady rate or all at once half way through the dates.
//! Fewer than 31 dates span under 360 days: no rate, and every point unknown.
//! "Reads as still" is a rate that the page does not paint, whether right or wrong.

use map::map;
use share::percent;
use std::f64::consts::{PI, TAU};
use suelovivo_timeseries::{Network, Pair, anchor, closure_errors, invert_stack};
use suelovivo_types::Raster;

#[path = "common/map.rs"]
mod map;
#[path = "common/share.rs"]
mod share;

const SIDE: usize = 96;
const WAVELENGTH: f64 = 0.055_465_76;

/// How the pixels that moved came out, in the columns of the table.
#[derive(Default)]
struct Count {
    unknown: usize,
    flagged: usize,
    right: usize,
    wrong: usize,
    quiet: usize,
}

impl Count {
    /// `right`: the truth is within the margin. `still`: the page dots it.
    fn add(&mut self, known: bool, flagged: bool, right: bool, still: bool) {
        if !known {
            self.unknown += 1;
        } else if flagged {
            self.flagged += 1;
        } else {
            if right {
                self.right += 1;
            } else {
                self.wrong += 1;
            }
            // Right or wrong, what the page dots reads as still.
            self.quiet += usize::from(still);
        }
    }
}

fn main() {
    let seeds: u64 = std::env::args()
        .nth(1)
        .map_or(8, |a| a.parse().expect("seeds"));
    share::some(seeds);
    let dates: usize = std::env::args()
        .nth(2)
        .map_or(31, |a| a.parse().expect("dates"));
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
        "| step | cycles | unknown | a triplet fails | right | silently wrong | of all, reads as still |"
    );
    println!("|---|---|---|---|---|---|---|");
    for sudden in [false, true] {
        for cycles in [0.3, 1.0, 1.7, 1.85, 2.0, 2.15, 2.35] {
            let mut count = Count::default();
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
                let map = map(
                    &network.days,
                    &series.displacement,
                    &series.velocity,
                    &series.velocity_ci95,
                    &weights,
                );
                // The rate of the true history: for a step, what the same fit
                // gives without noise and with every cycle right.
                let toward = |phase: f64| -phase * WAVELENGTH / (4.0 * PI);
                let rate = if sudden {
                    let truth: Vec<f64> = network
                        .pairs
                        .iter()
                        // Exactly zero would be taken for a hole.
                        .map(|p| toward(at(p.second) - at(p.first)) + 1e-12)
                        .collect();
                    let solved = network.invert(&truth, &vec![1.0; truth.len()]);
                    solved.map_or(f64::NAN, |s| s.velocity)
                } else {
                    toward(TAU * cycles) / (12.0 / 365.25)
                };
                for k in (0..SIDE * SIDE).filter(|&k| k % SIDE >= SIDE / 2) {
                    let v = f64::from(series.velocity.data[k]);
                    let half = f64::from(series.velocity_ci95.data[k]);
                    count.add(
                        v.is_finite(),
                        closure.failed.data[k] > 0,
                        (v - rate).abs() <= half,
                        map.dotted(k % SIDE, k / SIDE),
                    );
                }
            }
            let all = seeds as usize * SIDE * SIDE / 2;
            println!(
                "| {} | {cycles} | {} | {} | {} | {} | {} |",
                if sudden { "all at once" } else { "per 12 days" },
                percent(count.unknown, all, 1),
                percent(count.flagged, all, 1),
                percent(count.right, all, 1),
                percent(count.wrong, all, 1),
                percent(count.quiet, all, 1),
            );
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A rate within its margin that the page does not paint reads as still,
    /// as much as a wrong one; what is unknown or flagged does not.
    #[test]
    fn a_right_rate_the_page_dots_reads_as_still() {
        let mut count = Count::default();
        count.add(true, false, true, true);
        count.add(true, false, false, true);
        count.add(true, false, true, false);
        count.add(true, true, true, true);
        count.add(false, false, false, false);
        assert_eq!((count.right, count.wrong, count.quiet), (2, 1, 2));
        assert_eq!((count.flagged, count.unknown), (1, 1));
    }
}
