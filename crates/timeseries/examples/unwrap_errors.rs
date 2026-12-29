//! How often unwrapping is off by a whole cycle, against synthetic truth.
//!
//! `cargo run --release -p suelovivo-timeseries --example unwrap_errors -- [seeds]`
//!
//! One pair of dates: a bowl that sank between them, 3 mm rms of atmosphere on
//! the difference, noise and temporal decorrelation. A point is wrong when the
//! phase given for it is more than half a cycle from the truth, after removing
//! the whole cycles of the component that covers the still ground.

use std::f64::consts::{PI, TAU};
use suelovivo_interferometry::{GeometryMap, interferogram, resample_secondary};
use suelovivo_synth::{Atmosphere, Deformation, Scene};
use suelovivo_types::Raster;

const LOOKS: (usize, usize) = (4, 16);
/// Radius of the bowl, m, as `synth` takes it.
const RADIUS: f64 = 300.0;

#[derive(Default)]
struct Count {
    points: usize,
    kept: usize,
    wrong: usize,
    bowl: usize,
    bowl_kept: usize,
    bowl_wrong: usize,
    /// The same figures for the wrapped phase taken as it is.
    wrapped_wrong: usize,
    scenes: usize,
    scenes_with_errors: usize,
}

fn run(seed: u64, sink: f64, coherence_time: f64, count: &mut Count) {
    let scene = Scene {
        seed,
        deformation: vec![Deformation::Gaussian {
            east: 0.0,
            north: 0.0,
            radius: RADIUS,
            peak: [0.0, 0.0, -sink],
        }],
        atmosphere: Some(Atmosphere {
            rms: 0.003,
            outer_scale: 4000.0,
            inner_scale: 400.0,
        }),
        temporal_coherence: coherence_time,
        ..Scene::default()
    };
    let pair = scene.generate();
    let (a, b) = (&pair.reference[0], &pair.secondary[0]);
    let map = GeometryMap::new(a, b, &pair.dem, 4, 8);
    let resampled = resample_secondary(a, b, &map, (0.0, 0.0));
    let out = interferogram(a, &resampled, &map, LOOKS);
    let solved = suelovivo_unwrap::unwrap(&out.phase, &out.coherence);

    let truth = &pair.truth[0];
    let (width, height) = (out.phase.width, out.phase.height);
    let mut want = Raster::<f32>::new(width, height);
    let mut distance = vec![0.0; width * height];
    const DEGREE: f64 = 6_371_000.0 * PI / 180.0;
    for j in 0..height {
        for i in 0..width {
            let mut sum = 0.0;
            for y in 0..LOOKS.0 {
                for x in 0..LOOKS.1 {
                    let k = (j * LOOKS.0 + y) * scene.samples + i * LOOKS.1 + x;
                    sum += f64::from(truth.deformation_phase.data[k])
                        + f64::from(truth.atmosphere_phase.data[k]);
                }
            }
            want.data[j * width + i] = (sum / (LOOKS.0 * LOOKS.1) as f64) as f32;
            let k = (j * LOOKS.0 + LOOKS.0 / 2) * scene.samples + i * LOOKS.1 + LOOKS.1 / 2;
            distance[j * width + i] = ((truth.longitude.data[k] - scene.longitude)
                * DEGREE
                * scene.latitude.to_radians().cos())
            .hypot((truth.latitude.data[k] - scene.latitude) * DEGREE);
        }
    }
    // The component that covers most of the still ground is the only one whose
    // cycles can be known.
    let still: Vec<usize> = (0..width * height)
        .filter(|&k| distance[k] > 3.0 * RADIUS)
        .collect();
    let mut sizes = std::collections::BTreeMap::new();
    for &k in &still {
        if solved.component.data[k] != 0 {
            *sizes.entry(solved.component.data[k]).or_insert(0_usize) += 1;
        }
    }
    let main = sizes.iter().max_by_key(|(_, n)| **n).map(|(&c, _)| c);
    let offset = |values: &[f32], use_point: &dyn Fn(usize) -> bool| {
        let mut off: Vec<f64> = still
            .iter()
            .filter(|&&k| use_point(k))
            .map(|&k| f64::from(values[k]) - f64::from(want.data[k]))
            .filter(|v| v.is_finite())
            .collect();
        off.sort_by(f64::total_cmp);
        off.get(off.len() / 2)
            .map_or(0.0, |m| (m / TAU).round() * TAU)
    };
    let solved_offset = offset(&solved.phase.data, &|k| {
        Some(solved.component.data[k]) == main
    });
    let wrapped_offset = offset(&out.phase.data, &|_| true);
    let mut errors = 0;
    for k in 0..width * height {
        let bowl = distance[k] < 2.0 * RADIUS;
        let kept = Some(solved.component.data[k]) == main;
        let wrong = kept
            && (f64::from(solved.phase.data[k]) - solved_offset - f64::from(want.data[k])).abs()
                > PI;
        count.points += 1;
        count.kept += usize::from(kept);
        count.wrong += usize::from(wrong);
        count.bowl += usize::from(bowl);
        count.bowl_kept += usize::from(bowl && kept);
        count.bowl_wrong += usize::from(bowl && wrong);
        count.wrapped_wrong += usize::from(
            bowl && (f64::from(out.phase.data[k]) - wrapped_offset - f64::from(want.data[k])).abs()
                > PI,
        );
        errors += usize::from(wrong);
    }
    count.scenes += 1;
    count.scenes_with_errors += usize::from(errors > 0);
}

fn main() {
    let seeds: u64 = std::env::args()
        .nth(1)
        .map_or(10, |a| a.parse().expect("seeds"));
    println!("{seeds} scenes per row\n");
    println!(
        "| sank, cm | temporal coherence | kept | wrong among kept | scenes with any wrong | near the bowl: kept | near the bowl: wrong among kept | near the bowl: wrong without unwrapping |"
    );
    println!("|---|---|---|---|---|---|---|---|");
    for coherence in [0.9, 0.6] {
        for sink in [0.0, 0.02, 0.05, 0.10, 0.14, 0.17, 0.20, 0.30] {
            let mut c = Count::default();
            for seed in 1..=seeds {
                run(seed, sink, coherence, &mut c);
            }
            let percent = |a: usize, b: usize| 100.0 * a as f64 / b.max(1) as f64;
            println!(
                "| {:.0} | {coherence} | {:.1} % | {:.3} % | {}/{} | {:.1} % | {:.3} % | {:.1} % |",
                sink * 100.0,
                percent(c.kept, c.points),
                percent(c.wrong, c.kept),
                c.scenes_with_errors,
                c.scenes,
                percent(c.bowl_kept, c.bowl),
                percent(c.bowl_wrong, c.bowl_kept),
                percent(c.wrapped_wrong, c.bowl),
            );
        }
    }
}
