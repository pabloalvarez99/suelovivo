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
//! Lengths under a year give no rate and are left out of the table. A longer one
//! with no point to measure says so in its row; if none has any, it fails.
//!
//! `DUMP=dir` also writes the observations, the truth and the results, for
//! `scripts/compare_mintpy.py` and `examples/attack.rs`. `PASSES` shortens the
//! three years. `MISSING=fraction` takes away every pass of June to August (day
//! 0 is 1 January) and that fraction of the rest; pairs are then formed between
//! the passes left.
//!
//! The margin is computed from the series alone: nothing the simulator
//! injected is given to it.

use std::f64::consts::PI;
use std::path::{Path, PathBuf};

use map::map;
use share::percent;
use suelovivo_interferometry::{GeometryMap, interferogram, resample_secondary};
use suelovivo_sar::dem::{self, Area};
use suelovivo_synth::{Acquisition, Atmosphere, Deformation, History, Scene, copiapo};
use suelovivo_timeseries::{MIN_RATE_DAYS, Network, Pair, invert_stack, reference_to};
use suelovivo_types::{Raster, Slc};

#[path = "common/map.rs"]
mod map;
#[path = "common/share.rs"]
mod share;

const LOOKS: (usize, usize) = (4, 16);
const DAYS: f64 = 12.0;
/// Lengths of history reported.
const MONTHS: [f64; 10] = [3.0, 6.0, 9.0, 12.0, 15.0, 18.0, 21.0, 24.0, 30.0, 36.0];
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
    /// The same, as the map paints it: see `map`.
    painted: [(usize, usize); 3],
    covered: (usize, usize),
    false_alarms: (usize, usize),
    half_widths: Vec<f64>,
    /// Points with a history but no margin, so no rate: left out of every figure.
    no_margin: (usize, usize),
    error2: f64,
}

fn add(t: &mut (usize, usize), hit: bool) {
    t.0 += usize::from(hit);
    t.1 += 1;
}

fn median(values: &[f64]) -> f64 {
    let mut sorted = values.to_vec();
    sorted.sort_by(f64::total_cmp);
    sorted.get(sorted.len() / 2).copied().unwrap_or(f64::NAN)
}

fn passes_within(days: &[f64], months: f64) -> usize {
    days.iter().take_while(|&&d| d <= months * MONTH).count()
}

/// Little-endian samples, one part after the other.
fn write(path: &Path, parts: &[&[f32]]) {
    let bytes: Vec<u8> = parts
        .iter()
        .flat_map(|p| p.iter())
        .flat_map(|v| v.to_le_bytes())
        .collect();
    std::fs::write(path, bytes).expect("dump file");
}

/// The passes left after winter and a random `fraction` of the rest are lost.
fn present(days: &[f64], fraction: f64, seed: u64) -> Vec<f64> {
    let mut state = seed.wrapping_mul(0x9e37_79b9_7f4a_7c15) | 1;
    let mut uniform = move || {
        state ^= state << 13;
        state ^= state >> 7;
        state ^= state << 17;
        (state >> 11) as f64 / (1u64 << 53) as f64
    };
    days.iter()
        .enumerate()
        .filter(|&(n, &day)| {
            let lost = uniform() < fraction;
            n == 0 || (!(151.0..243.0).contains(&(day % 365.25)) && !lost)
        })
        .map(|(_, &day)| day)
        .collect()
}

fn run(
    seed: u64,
    atmosphere: f64,
    steps: &[usize],
    days: &[f64],
    tallies: &mut [Tally; MONTHS.len()],
) {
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
    let scene_wavelength = images[0].geometry.wavelength;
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

    let dump = std::env::var_os("DUMP").map(|d| PathBuf::from(d).join(format!("seed{seed}")));
    if let Some(dir) = &dump {
        std::fs::create_dir_all(dir).expect("dump directory");
        // 0: reference area; bit 1: far from every bowl; bits 2 to 4: a bowl.
        let marks: Vec<u8> = (0..width * height)
            .map(|k| {
                let mut mark = 0;
                if BOWLS.iter().all(|&(e, n, _)| away(k, (e, n)) > 600.0) {
                    mark |= 2;
                }
                for (b, &(e, n, _)) in BOWLS.iter().enumerate() {
                    if away(k, (e, n)) < 100.0 {
                        mark |= 4 << b;
                    }
                }
                mark | u8::from(still.data[k])
            })
            .collect();
        std::fs::write(dir.join("marks.u8"), marks).expect("marks");
        write(&dir.join("rate.f32"), &[&rate.data]);
        // East and north of each cell, m, and the height of the ground there.
        let dem = stack.dem();
        let places: [Vec<f32>; 3] = [
            ground.iter().map(|g| g.0 as f32).collect(),
            ground.iter().map(|g| g.1 as f32).collect(),
            ground
                .iter()
                .map(|&(east, north)| {
                    let lat = scene.latitude + north / DEGREE;
                    let lon = scene.longitude + east / (DEGREE * scene.latitude.to_radians().cos());
                    let row = ((dem.north - lat) / dem.lat_step).round().max(0.0) as usize;
                    let column = ((lon - dem.west) / dem.lon_step).round().max(0.0) as usize;
                    let row = row.min(dem.height.height - 1);
                    let column = column.min(dem.height.width - 1);
                    dem.height.data[row * dem.height.width + column]
                })
                .collect(),
        ];
        write(
            &dir.join("ground.f32"),
            &[&places[0], &places[1], &places[2]],
        );
        let all = |rasters: &[Raster<f32>]| {
            rasters
                .iter()
                .flat_map(|r| r.data.iter().copied())
                .collect::<Vec<_>>()
        };
        write(&dir.join("observations.f32"), &[&all(&observations)]);
        write(&dir.join("coherence.f32"), &[&all(&coherence)]);
        let mut meta = format!("{width} {height} {} {}\n", scene_wavelength, days.len());
        for day in days {
            meta += &format!("{day}\n");
        }
        for p in &pairs {
            meta += &format!("{} {}\n", p.first, p.second);
        }
        std::fs::write(dir.join("meta.txt"), meta).expect("meta");
    }

    let reached = |m: f64| days[dates - 1] >= m * MONTH - 2.0 * DAYS;
    for (&months, tally) in MONTHS.iter().zip(tallies).filter(|(m, _)| reached(**m)) {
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
        if let Some(dir) = &dump {
            write(
                &dir.join(format!("months{months}.f32")),
                &[&series.velocity.data, &series.velocity_ci95.data],
            );
        }
        let map = map(
            &days[..length],
            &series.displacement,
            &series.velocity,
            &series.velocity_ci95,
            &coherence[..count],
        );
        for j in 4..height - 4 {
            for i in 3..width - 3 {
                let k = j * width + i;
                let got = f64::from(series.velocity.data[k]);
                let ci = f64::from(series.velocity_ci95.data[k]);
                let want = f64::from(rate.data[k]);
                if series.dates.data[k] < 3 {
                    continue;
                }
                add(&mut tally.no_margin, !ci.is_finite());
                for (b, &(e, n, _)) in BOWLS.iter().enumerate() {
                    if away(k, (e, n)) < 100.0 {
                        add(
                            &mut tally.painted[b],
                            map.painted(i, j).is_some_and(|v| v < 0.0),
                        );
                    }
                }
                if !ci.is_finite() {
                    continue;
                }
                add(&mut tally.covered, (got - want).abs() <= ci);
                tally.half_widths.push(ci);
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
    share::some(seeds);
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
        let passes = std::env::var("PASSES").map_or(91, |v| v.parse().expect("passes"));
        (0..passes).map(|n| f64::from(n) * DAYS).collect()
    };
    let mut tallies: [Tally; MONTHS.len()] = Default::default();
    let missing: Option<f64> = std::env::var("MISSING")
        .ok()
        .map(|v| v.parse().expect("missing"));
    let first: u64 = std::env::var("FIRST").map_or(1, |v| v.parse().expect("seed"));
    for seed in first..first + seeds {
        let days = match missing {
            Some(fraction) => present(&days, fraction, seed),
            None => days.clone(),
        };
        run(seed, atmosphere * 1e-3, &steps, &days, &mut tallies);
        eprintln!("seed {seed} of {seeds}");
    }
    println!(
        "seeds {first} to {}, atmosphere {atmosphere} mm rms per pass, interferograms {steps:?} passes apart\n",
        first + seeds - 1
    );
    println!(
        "| passes | months | 5 mm/yr seen | 10 mm/yr seen | 20 mm/yr seen | false alarms | truth inside the 95 % interval | median half width, mm/yr | rate RMS error, mm/yr | no margin | 5, 10 and 20 mm/yr painted, of all points |"
    );
    println!("|---|---|---|---|---|---|---|---|---|---|---|");
    let (rows, evaluated) = table(&days, &tallies);
    for row in rows {
        println!("{row}");
    }
    if !evaluated {
        eprintln!("no row has a point with a margin: nothing was evaluated");
        std::process::exit(1);
    }
}

/// A row for every length reached that can give a rate, with points or not, and
/// whether any of them evaluated a margin.
fn table(days: &[f64], tallies: &[Tally; MONTHS.len()]) -> (Vec<String>, bool) {
    let mut rows = Vec::new();
    let mut evaluated = false;
    for (&months, t) in MONTHS.iter().zip(tallies) {
        let length = passes_within(days, months);
        let reached = days
            .last()
            .is_some_and(|&d| d >= months * MONTH - 2.0 * DAYS);
        if !reached || length == 0 || days[length - 1] - days[0] < MIN_RATE_DAYS {
            continue;
        }
        let n = t.covered.1 as f64;
        let share = |(n, of): (usize, usize), digits| percent(n, of, digits);
        let figure = |v: f64| match t.covered.1 {
            0 => "no points".into(),
            _ => format!("{v:.1}"),
        };
        evaluated |= t.covered.1 > 0;
        rows.push(format!(
            "| {length} | {months:.0} | {} | {} | {} | {} | {} | {} | {} | {} | {}, {}, {} |",
            share(t.seen[0], 0),
            share(t.seen[1], 0),
            share(t.seen[2], 0),
            share(t.false_alarms, 1),
            share(t.covered, 1),
            figure(median(&t.half_widths) * 1e3),
            figure((t.error2 / n).sqrt() * 1e3),
            share(t.no_margin, 1),
            share(t.painted[0], 0),
            share(t.painted[1], 0),
            share(t.painted[2], 0),
        ));
    }
    (rows, evaluated)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Whether a rate and margin in m/year are painted, alone in a map.
    fn painted(rate: f32, ci95: f32, coherence: f32, days: &[f64]) -> bool {
        let one = |v| Raster {
            width: 1,
            height: 1,
            data: vec![v],
        };
        let seen: Vec<_> = days.iter().map(|_| one(0.0)).collect();
        let map = map(days, &seen, &one(rate), &one(ci95), &[one(coherence)]);
        map.painted(0, 0).is_some()
    }

    const YEAR: [f64; 5] = [0.0, 90.0, 180.0, 270.0, 360.0];

    #[test]
    fn painted_is_what_the_map_paints() {
        // Stored as -5.5 and read as 6 over a margin of 5; 5.44 is stored as 5.4.
        assert!(painted(-0.00546, 0.0049, 0.9, &YEAR));
        assert!(!painted(-0.00544, 0.0049, 0.9, &YEAR));
        // Nor where the map hatches: noise, no margin, under a year.
        assert!(!painted(-0.020, 0.002, 0.2, &YEAR));
        assert!(!painted(-0.020, f32::NAN, 0.9, &YEAR));
        assert!(!painted(-0.020, 0.002, 0.9, &[0.0, 12.0, 24.0]));
    }

    #[test]
    fn a_table_that_evaluated_nothing_says_so() {
        let days: Vec<f64> = (0..31).map(|n| f64::from(n) * DAYS).collect();
        let mut tallies: [Tally; MONTHS.len()] = Default::default();
        // Consecutive pairs alone: points with a history, none with a margin.
        tallies[3].no_margin = (9, 9);
        let (rows, evaluated) = table(&days, &tallies);
        assert!(!evaluated);
        assert_eq!(rows.len(), 1, "{rows:?}");
        assert!(rows[0].starts_with("| 31 | 12 | no points |"), "{rows:?}");
        assert!(!rows[0].contains("NaN"), "{rows:?}");
        tallies[3].covered = (1, 1);
        assert!(table(&days, &tallies).1);
    }

    #[test]
    #[should_panic(expected = "nothing would be evaluated")]
    fn a_table_of_no_seeds_is_refused() {
        share::some(0);
    }

    #[test]
    fn a_share_of_no_points_is_not_zero() {
        assert_eq!(percent(0, 0, 0), "no points");
        assert_eq!(percent(0, 4, 0), "0 %");
        assert_eq!(percent(1, 3, 1), "33.3 %");
    }
}
