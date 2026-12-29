//! How many passes it takes to see a slow subsidence through the atmosphere,
//! and how often the stated interval holds the truth.
//!
//! `cargo run --release -p suelovivo-timeseries --example detect -- [seeds]
//! [atmosphere_mm]`. `FIRST` sets the first seed; `STEPS` how many passes apart
//! the interferograms are formed (default `1,2`). `COPIAPO=cache_dir` uses the
//! real relief around Copiapó and the descending passes of 2023 to 2025 over it
//! (with nominal geometry and made-up baselines), not a pass every 12 days.
//!
//! Each seed is one synthetic history: three bowls of 5, 10 and 20 mm/year, a
//! pass every 12 days for three years, new atmosphere and noise on every pass.
//! The margin is computed from the series alone: nothing the simulator
//! injected is given to it.

use std::f64::consts::PI;
use suelovivo_interferometry::{GeometryMap, interferogram, resample_secondary};
use suelovivo_sar::dem::{self, Area};
use suelovivo_synth::{Acquisition, Atmosphere, Deformation, History, Scene, copiapo};
use suelovivo_timeseries::{Network, Pair, invert_stack, reference_to};
use suelovivo_types::{Raster, Slc};

const LOOKS: (usize, usize) = (4, 16);
const DAYS: f64 = 12.0;
/// Lengths of history reported.
const MONTHS: [f64; 5] = [3.0, 6.0, 12.0, 24.0, 36.0];
/// Days in a month.
const MONTH: f64 = 30.44;
/// East, north (m) and rate at the centre (m/year).
const BOWLS: [(f64, f64, f64); 3] = [
    (0.0, 700.0, -0.005),
    (700.0, -300.0, -0.010),
    (-500.0, -600.0, -0.020),
];
/// The area taken as still: east, north and radius, m.
const REFERENCE: (f64, f64, f64) = (-900.0, 700.0, 400.0);

#[derive(Default)]
struct Tally {
    seen: [(usize, usize); 3],
    covered: (usize, usize),
    false_alarms: (usize, usize),
    half_width: f64,
    /// Points with a rate but no margin, left out of every figure above.
    no_margin: (usize, usize),
    error2: f64,
}

fn add(t: &mut (usize, usize), hit: bool) {
    t.0 += usize::from(hit);
    t.1 += 1;
}

fn percent(t: (usize, usize)) -> f64 {
    100.0 * t.0 as f64 / t.1 as f64
}

fn passes_within(days: &[f64], months: f64) -> usize {
    days.iter().take_while(|&&d| d <= months * MONTH).count()
}

fn run(seed: u64, atmosphere: f64, steps: &[usize], days: &[f64], tallies: &mut [Tally; 5]) {
    let dates = days.len();
    let mut scene = Scene {
        seed,
        grid_shift: (0.0, 0.0),
        deformation: BOWLS
            .iter()
            .map(|&(east, north, up)| Deformation::Gaussian {
                east,
                north,
                radius: 300.0,
                peak: [0.0, 0.0, up],
            })
            .collect(),
        atmosphere: Some(Atmosphere {
            rms: atmosphere,
            outer_scale: 4000.0,
            inner_scale: 400.0,
        }),
        ..Scene::default()
    };
    if let Some(cache) = std::env::var_os("COPIAPO") {
        scene.latitude = copiapo::CENTRE.0;
        scene.longitude = copiapo::CENTRE.1;
        scene.heading = copiapo::DESCENDING_HEADING;
        scene.incidence = copiapo::INCIDENCE;
        scene.hills = Vec::new();
        let (north, west, south, east) = scene.footprint(600.0);
        let area = Area {
            north,
            west,
            south,
            east,
        };
        scene.terrain = Some(dem::load(area, 1.0 / 3600.0, cache.as_ref()).expect("relief"));
    }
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
    let images: Vec<Slc> = (0..dates).map(|n| stack.images(n).remove(0)).collect();

    // True rate along the line of sight and ground position of each cell.
    let truth = stack.truth(dates - 1).remove(0);
    let years = days[dates - 1] / 365.25;
    let (width, height) = (scene.samples / LOOKS.1, scene.lines / LOOKS.0);
    let mut rate = Raster::<f32>::new(width, height);
    let mut ground = vec![(0.0, 0.0); width * height];
    const DEGREE: f64 = 6_371_000.0 * PI / 180.0;
    for j in 0..height {
        for i in 0..width {
            let mut sum = 0.0;
            for y in 0..LOOKS.0 {
                for x in 0..LOOKS.1 {
                    let k = (j * LOOKS.0 + y) * scene.samples + i * LOOKS.1 + x;
                    sum += f64::from(truth.displacement.data[k]);
                }
            }
            rate.data[j * width + i] = (sum / (LOOKS.0 * LOOKS.1) as f64 / years) as f32;
            let k = (j * LOOKS.0 + LOOKS.0 / 2) * scene.samples + i * LOOKS.1 + LOOKS.1 / 2;
            ground[j * width + i] = (
                (truth.longitude.data[k] - scene.longitude)
                    * DEGREE
                    * scene.latitude.to_radians().cos(),
                (truth.latitude.data[k] - scene.latitude) * DEGREE,
            );
        }
    }
    let away = |k: usize, (e, n): (f64, f64)| (ground[k].0 - e).hypot(ground[k].1 - n);
    let still = Raster {
        width,
        height,
        data: (0..width * height)
            .map(|k| away(k, (REFERENCE.0, REFERENCE.1)) < REFERENCE.2)
            .collect(),
    };
    assert!(
        still.data.iter().filter(|&&s| s).count() > 50,
        "the reference area is outside the image"
    );
    reference_to(std::slice::from_mut(&mut rate), &still);

    let mut pairs = Vec::new();
    let mut observations = Vec::new();
    let mut coherence = Vec::new();
    // Ordered by the later date, so that a shorter history is a prefix.
    for second in 1..dates {
        for first in steps.iter().filter_map(|&step| second.checked_sub(step)) {
            let (a, b) = (&images[first], &images[second]);
            let map = GeometryMap::new(a, b, stack.dem(), 4, 8);
            let resampled = resample_secondary(a, b, &map, (0.0, 0.0));
            let out = interferogram(a, &resampled, &map, LOOKS);
            let metres = -a.geometry.wavelength / (4.0 * PI);
            let mut displacement = out.phase;
            for v in &mut displacement.data {
                *v = (f64::from(*v) * metres) as f32;
            }
            reference_to(std::slice::from_mut(&mut displacement), &still);
            pairs.push(Pair { first, second });
            observations.push(displacement);
            coherence.push(out.coherence);
        }
    }

    for (&months, tally) in MONTHS.iter().zip(tallies) {
        let length = passes_within(days, months);
        let count = pairs.iter().take_while(|p| p.second < length).count();
        let series = invert_stack(
            &Network {
                days: days[..length].to_vec(),
                pairs: pairs[..count].to_vec(),
            },
            &observations[..count],
            &coherence[..count],
        );
        for j in 4..height - 4 {
            for i in 3..width - 3 {
                let k = j * width + i;
                let got = f64::from(series.velocity.data[k]);
                let ci = f64::from(series.velocity_ci95.data[k]);
                let want = f64::from(rate.data[k]);
                if !got.is_finite() {
                    continue;
                }
                add(&mut tally.no_margin, !ci.is_finite());
                if !ci.is_finite() {
                    continue;
                }
                add(&mut tally.covered, (got - want).abs() <= ci);
                tally.half_width += ci;
                tally.error2 += (got - want).powi(2);
                let quiet = BOWLS.iter().all(|&(e, n, _)| away(k, (e, n)) > 600.0);
                if quiet {
                    add(&mut tally.false_alarms, got.abs() > ci);
                }
                for (b, &(e, n, _)) in BOWLS.iter().enumerate() {
                    if away(k, (e, n)) < 100.0 {
                        add(&mut tally.seen[b], got < -ci);
                    }
                }
            }
        }
    }
}

fn main() {
    let mut args = std::env::args().skip(1);
    let seeds: u64 = args.next().map_or(20, |a| a.parse().expect("seeds"));
    let atmosphere: f64 = args
        .next()
        .map_or(3.0, |a| a.parse().expect("atmosphere, mm"));
    let steps: Vec<usize> = std::env::var("STEPS")
        .unwrap_or_else(|_| "1,2".into())
        .split(',')
        .map(|v| v.parse().expect("steps"))
        .collect();
    let days: Vec<f64> = if std::env::var_os("COPIAPO").is_some() {
        copiapo::DESCENDING_DAYS
            .iter()
            .map(|&d| f64::from(d - copiapo::DESCENDING_DAYS[0]))
            .collect()
    } else {
        (0..91).map(|n| f64::from(n) * DAYS).collect()
    };
    let mut tallies: [Tally; 5] = Default::default();
    let first: u64 = std::env::var("FIRST").map_or(1, |v| v.parse().expect("seed"));
    for seed in first..first + seeds {
        run(seed, atmosphere * 1e-3, &steps, &days, &mut tallies);
        eprintln!("seed {seed} of {seeds}");
    }
    println!(
        "seeds {first} to {}, atmosphere {atmosphere} mm rms per pass, interferograms {steps:?} passes apart\n",
        first + seeds - 1
    );
    println!(
        "| passes | months | 5 mm/yr seen | 10 mm/yr seen | 20 mm/yr seen | false alarms | truth inside the 95 % interval | mean half width, mm/yr | rate RMS error, mm/yr | no margin |"
    );
    println!("|---|---|---|---|---|---|---|---|---|---|");
    for (&months, t) in MONTHS.iter().zip(&tallies) {
        let length = passes_within(&days, months);
        let n = t.covered.1 as f64;
        println!(
            "| {length} | {months:.0} | {:.0} % | {:.0} % | {:.0} % | {:.1} % | {:.1} % | {:.1} | {:.1} | {:.1} % |",
            percent(t.seen[0]),
            percent(t.seen[1]),
            percent(t.seen[2]),
            percent(t.false_alarms),
            percent(t.covered),
            t.half_width / n * 1e3,
            (t.error2 / n).sqrt() * 1e3,
            percent(t.no_margin),
        );
    }
}
