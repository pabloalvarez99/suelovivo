//! Measure coverage and undetected cycle errors against an analytic scene.

use std::f64::consts::{PI, TAU};
use std::time::Instant;

use suelovivo_types::Raster;
use suelovivo_unwrap::unwrap;

const MM_PER_CYCLE: f64 = 27.7;

#[derive(Clone, Copy)]
enum Terrain {
    Clean,
    Noisy,
    Weak,
    Aliased,
}

impl Terrain {
    fn label(self) -> &'static str {
        match self {
            Self::Clean => "clean basin",
            Self::Noisy => "noisy basin",
            Self::Weak => "weak corridor and masked hole",
            Self::Aliased => "two-cycle discontinuity",
        }
    }

    fn sample(self, x: usize, y: usize, n: usize, random: f64) -> (f64, f64, f32) {
        let col = x as f64 / n as f64;
        let row = y as f64 / n as f64;
        let distance2 = ((col - 0.55) / 0.13).powi(2) + ((row - 0.53) / 0.17).powi(2);
        let basin = -8.0 * TAU * (-0.5 * distance2).exp();
        let hole = ((col - 0.46) / 0.075).powi(2) + ((row - 0.45) / 0.11).powi(2) < 1.0;
        let strip = (col - 0.49 - 0.085 * (TAU * row).sin()).abs() < 0.05;
        let (sigma, coherence) = match self {
            Self::Clean | Self::Aliased => (0.0, 0.98),
            Self::Noisy => (0.48, 0.82),
            Self::Weak if hole => (0.0, f32::NAN),
            Self::Weak if strip => (1.15, 0.46),
            Self::Weak => (0.20, 0.91),
        };
        let jump = if matches!(self, Self::Aliased) && x >= n / 2 {
            2.0 * TAU
        } else {
            0.0
        };
        (basin + jump, sigma * random, coherence)
    }
}

#[derive(Default)]
struct Counts {
    pixels: usize,
    anchored_pixels: usize,
    cycle_error_pixels: usize,
    anchored_edges: usize,
    input_aliased_edges: usize,
    leaked_slips: usize,
    error2: f64,
}

fn measure(n: usize, terrain: Terrain, seed: u32, counts: &mut Counts) {
    let mut state = seed;
    let mut random = || {
        (0..6)
            .map(|_| {
                state ^= state << 13;
                state ^= state >> 17;
                state ^= state << 5;
                f64::from(state >> 8) / 16_777_216.0
            })
            .sum::<f64>()
            .mul_add(2.0_f64.sqrt(), -3.0 * 2.0_f64.sqrt())
    };
    let (mut truth, mut noisy, mut phase, mut coherence) = (vec![], vec![], vec![], vec![]);
    for k in 0..n * n {
        let (t, noise, c) = terrain.sample(k % n, k / n, n, random());
        let observed = t + noise;
        truth.push(t);
        noisy.push(observed);
        phase.push(((observed + PI).rem_euclid(TAU) - PI) as f32);
        coherence.push(c);
    }
    let out = unwrap(
        &Raster {
            width: n,
            height: n,
            data: phase,
        },
        &Raster {
            width: n,
            height: n,
            data: coherence,
        },
    );
    // Use a fixed corner reference for each scene. An unanchored component
    // contributes neither a valid pixel nor a valid edge.
    let labels = &out.component.data;
    let component = labels[0];
    let known = |i: usize| component != 0 && labels[i] == component;
    let bias = f64::from(out.phase.data[0]) - noisy[0];
    counts.pixels += n * n;
    for k in 0..n * n {
        if known(k) {
            let error = f64::from(out.phase.data[k]) - bias - truth[k];
            counts.anchored_pixels += 1;
            let cycle_error = (f64::from(out.phase.data[k]) - bias - noisy[k]) / TAU;
            counts.cycle_error_pixels += usize::from(cycle_error.round() != 0.0);
            counts.error2 += (error * MM_PER_CYCLE / TAU).powi(2);
        }
        let right = (k % n != n - 1).then_some(k + 1);
        let down = (k + n < n * n).then_some(k + n);
        for j in [right, down].into_iter().flatten() {
            let aliased = (noisy[j] - noisy[k]).abs() > PI;
            counts.input_aliased_edges += usize::from(aliased);
            if known(k) && known(j) {
                let observed = f64::from(out.phase.data[j]) - f64::from(out.phase.data[k]);
                let error = (observed - (noisy[j] - noisy[k])) / TAU;
                counts.anchored_edges += 1;
                counts.leaked_slips += usize::from(error.round() != 0.0);
            }
        }
    }
}

fn main() {
    let mut args = std::env::args().skip(1);
    let n = args.next().map_or(96, |v| v.parse::<usize>().unwrap());
    let seeds = args.next().map_or(8, |v| v.parse::<u32>().unwrap());
    let filter = args.next();
    let first_seed = args.next().map_or(1, |v| v.parse::<u32>().unwrap());
    assert!(n >= 96 && seeds >= 1 && first_seed >= 1);
    let end_seed = first_seed.checked_add(seeds).unwrap();
    for terrain in [
        Terrain::Clean,
        Terrain::Noisy,
        Terrain::Weak,
        Terrain::Aliased,
    ] {
        if filter
            .as_ref()
            .is_some_and(|f| !terrain.label().starts_with(f))
        {
            continue;
        }
        let mut counts = Counts::default();
        let start = Instant::now();
        for seed in first_seed..end_seed {
            measure(n, terrain, seed, &mut counts);
        }
        let rms = (counts.error2 / counts.anchored_pixels as f64).sqrt();
        println!(
            "{} ({n}² × {seeds}, {:.3} s): coverage {}/{}, wrong pixels {}/{},              unmarked jumps {}/{} published edges and {}/{} input slips, RMS {rms:.2} mm",
            terrain.label(),
            start.elapsed().as_secs_f64(),
            counts.anchored_pixels,
            counts.pixels,
            counts.cycle_error_pixels,
            counts.anchored_pixels,
            counts.leaked_slips,
            counts.anchored_edges,
            counts.leaked_slips,
            counts.input_aliased_edges,
        );
        assert!(counts.anchored_pixels > 0, "no anchored output");
        if matches!(terrain, Terrain::Clean) {
            assert_eq!(counts.anchored_pixels, counts.pixels);
            assert_eq!(counts.cycle_error_pixels, 0);
            assert_eq!(counts.leaked_slips, 0);
        }
    }
}
