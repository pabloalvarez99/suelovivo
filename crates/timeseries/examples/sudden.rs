//! What a sudden step between two passes shows, and whether a second orbit
//! with another incidence reveals it. The rules are in `docs/sudden-steps.md`.
//!
//! `cargo run --release -p suelovivo-timeseries --example sudden -- [seeds]`

use map::map;
use share::percent;
use std::f64::consts::{PI, TAU};
use suelovivo_timeseries::{Network, Pair, anchor, invert_stack};
use suelovivo_types::Raster;

#[path = "common/map.rs"]
mod map;
#[path = "common/share.rs"]
mod share;

const SIDE: usize = 96;
/// Twelve days apart they span 360, the least that gives a rate: with fewer, no
/// point can read as still.
const DATES: usize = 31;
const WAVELENGTH: f64 = 0.055_465_76;
/// Ground size of a pixel, m.
const PIXEL: f64 = 60.0;
const THRESHOLD: f64 = 4.0;

struct Random(u64);

impl Random {
    fn uniform(&mut self) -> f64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        (self.0 >> 11) as f64 / (1u64 << 53) as f64
    }

    fn normal(&mut self) -> f64 {
        (-2.0 * (1.0 - self.uniform()).ln()).sqrt() * (TAU * self.uniform()).cos()
    }
}

/// A smooth delay field of the given rms, m: a sum of plane waves.
fn delay(random: &mut Random, rms: f64) -> Vec<f64> {
    let waves: Vec<[f64; 3]> = (0..24)
        .map(|_| {
            let length = 1000.0 * 4.0_f64.powf(random.uniform());
            let way = TAU * random.uniform();
            let k = TAU * PIXEL / length;
            [k * way.cos(), k * way.sin(), TAU * random.uniform()]
        })
        .collect();
    let scale = rms * (2.0 / waves.len() as f64).sqrt();
    (0..SIDE * SIDE)
        .map(|i| {
            let (x, y) = ((i % SIDE) as f64, (i / SIDE) as f64);
            scale
                * waves
                    .iter()
                    .map(|w| (w[0] * x + w[1] * y + w[2]).cos())
                    .sum::<f64>()
        })
        .collect()
}

fn moved(k: usize) -> bool {
    k % SIDE >= SIDE / 2
}

/// Line-of-sight displacement history of each pixel, m, toward the satellite,
/// after the right half moved by `step` m half way through the dates, and which
/// pixels read as still: they have a rate, and the page does not paint it.
fn track(network: &Network, step: f64, air: f64, seed: u64) -> (Vec<Raster<f32>>, Vec<bool>) {
    let mut random = Random(seed.wrapping_mul(0x9e37_79b9_7f4a_7c15) | 1);
    let delays: Vec<Vec<f64>> = (0..DATES).map(|_| delay(&mut random, air)).collect();
    let at = |date: usize, k: usize| {
        let ground = if moved(k) && date >= DATES / 2 {
            step
        } else {
            0.0
        };
        // Phase grows with range: motion toward the satellite is negative.
        -4.0 * PI / WAVELENGTH * (ground - delays[date][k])
    };
    let coherence = Raster {
        width: SIDE,
        height: SIDE,
        data: vec![0.9_f32; SIDE * SIDE],
    };
    let still: Vec<bool> = (0..SIDE * SIDE).map(|k| k % SIDE < SIDE / 4).collect();
    let metres: Vec<Raster<f32>> = network
        .pairs
        .iter()
        .map(|pair| {
            let wrapped = Raster {
                width: SIDE,
                height: SIDE,
                data: (0..SIDE * SIDE)
                    .map(|k| {
                        let v = at(pair.second, k) - at(pair.first, k) + 0.2 * random.normal();
                        (v - TAU * ((v + PI) / TAU).floor()) as f32
                    })
                    .collect(),
            };
            let solved = suelovivo_unwrap::unwrap(&wrapped, &coherence);
            let tied = anchor(&solved.phase, &solved.component, &still);
            Raster {
                data: tied
                    .data
                    .iter()
                    .map(|&p| (-f64::from(p) * WAVELENGTH / (4.0 * PI)) as f32)
                    .collect(),
                ..tied
            }
        })
        .collect();
    let weights = vec![coherence.clone(); network.pairs.len()];
    let series = invert_stack(network, &metres, &weights);
    let map = map(
        &network.days,
        &series.displacement,
        &series.velocity,
        &series.velocity_ci95,
        &weights,
    );
    let quiet = (0..SIDE * SIDE)
        .map(|k| map.dotted(k % SIDE, k / SIDE))
        .collect();
    (series.displacement, quiet)
}

/// Mean after `split` minus mean before it.
fn step_at(history: &[Raster<f32>], split: usize, k: usize) -> f64 {
    let mean =
        |d: &[Raster<f32>]| d.iter().map(|r| f64::from(r.data[k])).sum::<f64>() / d.len() as f64;
    mean(&history[split..]) - mean(&history[..split])
}

fn median(values: &mut [f64]) -> f64 {
    values.sort_by(f64::total_cmp);
    values[values.len() / 2]
}

/// Every pass with the two before it.
fn network() -> Network {
    Network {
        days: (0..DATES).map(|d| 12.0 * d as f64).collect(),
        pairs: (1..DATES)
            .flat_map(|second| {
                (second.saturating_sub(2)..second).map(move |first| Pair { first, second })
            })
            .collect(),
    }
}

fn main() {
    let seeds: u64 = std::env::args()
        .nth(1)
        .map_or(4, |a| a.parse().expect("seeds"));
    share::some(seeds);
    let network = network();

    println!(
        "## What one track shows\n\n{seeds} seeds, mm of line of sight, away from the satellite positive\n"
    );
    println!("| cycles | real | air rms, mm | shown, median | shown, 5-95 % | wrong direction |");
    println!("|---|---|---|---|---|---|");
    for cycles in [0.3, 0.5, 0.7, 1.3, 1.5, 1.7, 2.4] {
        let real = cycles * WAVELENGTH / 2.0;
        for air in [0.0, 0.003] {
            let mut shown = Vec::new();
            for seed in 1..=seeds {
                let (history, _) = track(&network, -real, air, seed);
                shown.extend(
                    (0..SIDE * SIDE)
                        .filter(|&k| moved(k))
                        .map(|k| -1000.0 * step_at(&history, DATES / 2, k))
                        .filter(|v| v.is_finite()),
                );
            }
            let back = shown.iter().filter(|v| **v < 0.0).count();
            let middle = median(&mut shown);
            println!(
                "| {cycles} | {:.1} | {:.0} | {middle:.1} | {:.1} to {:.1} | {} |",
                1000.0 * real,
                1000.0 * air,
                shown[shown.len() / 20],
                shown[shown.len() * 19 / 20],
                percent(back, shown.len(), 0),
            );
        }
    }

    println!("\n## A second orbit\n\nA at 33 degrees; the step is vertical\n");
    println!(
        "| cycles seen by A | B, degrees | air rms, mm | read as still by A | of those, discovered | false alarms |"
    );
    println!("|---|---|---|---|---|---|");
    let a = 33.0_f64.to_radians().cos();
    for cycles in [1.0, 2.0] {
        let up = -cycles * WAVELENGTH / 2.0 / a;
        for degrees in [43.0_f64, 38.0, 33.0] {
            let b = degrees.to_radians().cos();
            for air in [0.0, 0.003, 0.006] {
                let (mut all, mut hidden, mut found, mut still, mut alarms) = (0, 0, 0, 0, 0);
                for seed in 1..=seeds {
                    let (first, quiet) = track(&network, up * a, air, seed);
                    let (second, _) = track(&network, up * b, air, seed + 1000);
                    let mut flagged = vec![false; SIDE * SIDE];
                    for split in 1..DATES {
                        let d: Vec<f64> = (0..SIDE * SIDE)
                            .map(|k| step_at(&first, split, k) / a - step_at(&second, split, k) / b)
                            .collect();
                        let mut calibration: Vec<f64> = (0..SIDE * SIDE)
                            .filter(|&k| k % SIDE < SIDE / 4 && d[k].is_finite())
                            .map(|k| d[k])
                            .collect();
                        let middle = median(&mut calibration);
                        let mut spread: Vec<f64> =
                            calibration.iter().map(|v| (v - middle).abs()).collect();
                        let sigma = 1.4826 * median(&mut spread);
                        for k in 0..SIDE * SIDE {
                            flagged[k] |= (d[k] - middle).abs() > THRESHOLD * sigma;
                        }
                    }
                    for k in 0..SIDE * SIDE {
                        if moved(k) {
                            all += 1;
                            hidden += usize::from(quiet[k]);
                            found += usize::from(quiet[k] && flagged[k]);
                        } else if k % SIDE >= SIDE / 4 {
                            still += 1;
                            alarms += usize::from(flagged[k]);
                        }
                    }
                }
                println!(
                    "| {cycles} | {degrees} | {:.0} | {} | {} | {} |",
                    1000.0 * air,
                    percent(hidden, all, 0),
                    percent(found, hidden, 1),
                    percent(alarms, still, 2),
                );
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The tables divide by the points that read as still: these dates must give
    /// some. A drop of a whole cycle leaves the phase of still ground.
    #[test]
    fn a_whole_cycle_reads_as_still() {
        let (_, quiet) = track(&network(), -WAVELENGTH / 2.0, 0.0, 1);
        let count = (0..SIDE * SIDE).filter(|&k| moved(k) && quiet[k]).count();
        assert!(count * 10 > SIDE * SIDE / 2 * 9, "{count} read as still");
    }
}
