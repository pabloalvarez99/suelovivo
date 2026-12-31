//! Synthetic stack to velocity: images, interferograms, inversion.
//!
//! Intervals are short and the motion moderate, so that no phase wraps and no
//! unwrapping is involved.

use std::f64::consts::PI;
use suelovivo_interferometry::{GeometryMap, interferogram, resample_secondary};
use suelovivo_synth::{Acquisition, Atmosphere, Deformation, History, Scene};
use suelovivo_timeseries::{Network, Pair, invert_stack, reference_to};
use suelovivo_types::{Raster, Slc};

const LOOKS: (usize, usize) = (4, 16);
const DATES: usize = 16;
const DAYS: f64 = 24.0;

fn rms(values: &[f64]) -> f64 {
    (values.iter().map(|v| v * v).sum::<f64>() / values.len() as f64).sqrt()
}

/// Misclosure that no noise explains, m: a wrong cycle is 28 mm.
const WRONG_CYCLE: f64 = 0.010;

/// Whether the interferograms themselves show a wrong cycle at cell `k`: some
/// three of them, between the same three dates, do not add up. It looks only at
/// what went into the inversion, never at what came out.
fn wrong_cycle(pairs: &[Pair], observations: &[Raster<f32>], k: usize) -> bool {
    let between = |first, second| {
        let n = pairs.iter().position(|&p| p == Pair { first, second });
        f64::from(observations[n.expect("a pair of the network")].data[k])
    };
    (0..DATES - 2).any(|d| {
        let sum = between(d, d + 1) + between(d + 1, d + 2) - between(d, d + 2);
        sum.abs() > WRONG_CYCLE
    })
}

/// Errors of one realisation of noise and atmosphere.
struct Score {
    rms: f64,
    simple: f64,
    half_width: f64,
    coverage: f64,
}

fn run(seed: u64) -> Score {
    let scene = Scene {
        seed,
        grid_shift: (0.0, 0.0),
        deformation: vec![Deformation::Gaussian {
            east: 0.0,
            north: 0.0,
            radius: 500.0,
            peak: [0.0, 0.0, -0.06],
        }],
        atmosphere: Some(Atmosphere {
            rms: 0.002,
            outer_scale: 4000.0,
            inner_scale: 400.0,
        }),
        ..Scene::default()
    };
    let days: Vec<f64> = (0..DATES).map(|n| n as f64 * DAYS).collect();
    let stack = scene.stack(History {
        acquisitions: days
            .iter()
            .enumerate()
            .map(|(n, &day)| Acquisition {
                day,
                progress: day / 365.25,
                baseline: 40.0 * ((n * 7 % 5) as f64 - 2.0),
            })
            .collect(),
        coherence_days: 100.0,
        persistent: 0.2,
    });
    let images: Vec<Slc> = (0..DATES).map(|n| stack.images(n).remove(0)).collect();
    let pairs: Vec<Pair> = (1..=2)
        .flat_map(|step| {
            (0..DATES - step).map(move |first| Pair {
                first,
                second: first + step,
            })
        })
        .collect();

    let truth = stack.truth(DATES - 1).remove(0);
    let years = days[DATES - 1] / 365.25;
    let (width, height) = (scene.samples / LOOKS.1, scene.lines / LOOKS.0);
    let mut expected = Raster::<f32>::new(width, height);
    for j in 0..height {
        for i in 0..width {
            let mut sum = 0.0;
            for y in 0..LOOKS.0 {
                for x in 0..LOOKS.1 {
                    let k = (j * LOOKS.0 + y) * scene.samples + i * LOOKS.1 + x;
                    sum += f64::from(truth.displacement.data[k]);
                }
            }
            expected.data[j * width + i] = (sum / (LOOKS.0 * LOOKS.1) as f64 / years) as f32;
        }
    }
    // Ground that the truth says barely moves stands for a known stable area.
    let stable = Raster {
        width,
        height,
        data: expected.data.iter().map(|v| v.abs() < 0.002).collect(),
    };

    let mut observations = Vec::new();
    let mut coherence = Vec::new();
    for p in &pairs {
        let (a, b) = (&images[p.first], &images[p.second]);
        let map = GeometryMap::new(a, b, stack.dem(), 4, 8);
        let resampled = resample_secondary(a, b, &map, (0.0, 0.0));
        let out = interferogram(a, &resampled, &map, LOOKS);
        let metres = -a.geometry.wavelength / (4.0 * PI);
        let mut displacement = out.phase.clone();
        for v in &mut displacement.data {
            *v = (f64::from(*v) * metres) as f32;
        }
        assert!(reference_to(
            std::slice::from_mut(&mut displacement),
            &stable
        ));
        observations.push(displacement);
        coherence.push(out.coherence);
    }
    let series = invert_stack(
        &Network {
            days: days.clone(),
            pairs: pairs.clone(),
        },
        &observations,
        &coherence,
    );
    reference_to(std::slice::from_mut(&mut expected), &stable);

    // The simple method: add the consecutive interferograms and divide by time.
    let (mut error, mut simple, mut covered, mut half) = (Vec::new(), Vec::new(), 0, 0.0);
    let mut peak = (0.0f64, 0.0f64);
    let mut unknown = 0;
    for j in 4..height - 4 {
        for i in 3..width - 3 {
            let k = j * width + i;
            let (got, want) = (
                f64::from(series.velocity.data[k]),
                f64::from(expected.data[k]),
            );
            if !got.is_finite() {
                // The only excuse for having no rate, fixed beforehand.
                assert!(
                    wrong_cycle(&pairs, &observations, k),
                    "seed {seed}: no rate at {j},{i}, where every triplet closes"
                );
                unknown += 1;
                continue;
            }
            let ci = f64::from(series.velocity_ci95.data[k]);
            let sum: f64 = observations[..DATES - 1]
                .iter()
                .map(|r| f64::from(r.data[k]))
                .sum();
            error.push(got - want);
            simple.push(sum / years - want);
            covered += usize::from((got - want).abs() <= ci);
            half += ci;
            if want < peak.0 {
                peak = (want, got);
            }
        }
    }
    let n = error.len() as f64;
    // Each of them with a wrong cycle in its interferograms, and still rare.
    assert!(unknown * 100 <= error.len(), "{unknown} without a rate");
    println!(
        "seed {seed}: rate rms {:.1} mm/yr, simple {:.1}, mean half width {:.1}, \
         coverage {:.3}, peak {:.1} recovered {:.1}, {unknown} without a rate",
        rms(&error) * 1e3,
        rms(&simple) * 1e3,
        half / n * 1e3,
        covered as f64 / n,
        peak.0 * 1e3,
        peak.1 * 1e3,
    );
    Score {
        rms: rms(&error),
        simple: rms(&simple),
        half_width: half / n,
        coverage: covered as f64 / n,
    }
}

/// The atmosphere dominates and differs on every date, so one realisation says
/// little: the claims are on the mean over several.
#[test]
#[cfg_attr(
    debug_assertions,
    ignore = "minutes without optimisation; ci.sh runs it in release"
)]
fn recovers_a_subsidence_rate_and_states_an_honest_interval() {
    let scores: Vec<Score> = (1..=4).map(run).collect();
    let mean = |f: fn(&Score) -> f64| scores.iter().map(f).sum::<f64>() / scores.len() as f64;
    let (error, simple) = (mean(|s| s.rms), mean(|s| s.simple));
    let (coverage, half) = (mean(|s| s.coverage), mean(|s| s.half_width));
    println!(
        "mean: rms {:.2} mm/yr, simple {:.2}, half width {:.2}, coverage {coverage:.3}",
        error * 1e3,
        simple * 1e3,
        half * 1e3
    );
    assert!(error < 5e-3, "{error}");
    assert!(error < simple, "{error} against {simple}");
    // Measured 0.93 over eight realisations: a little short of the 0.95 stated.
    assert!(coverage > 0.85, "{coverage}");
    // An interval wide enough to always contain the truth would say nothing.
    assert!(half < 10e-3, "{half}");
}
