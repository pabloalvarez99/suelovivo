//! Tries to break the margin of the rate. The rule is in
//! `docs/margin-attack.md`.
//!
//! The histories come from `detect` with `DUMP` set, as three directories:
//! `dir/full`, `dir/winter` (`MISSING=0`) and `dir/thin` (`MISSING=0.3`), each
//! holding `seedN`.
//!
//! `cargo run --release -p suelovivo-timeseries --example attack -- dir`

use std::f64::consts::TAU;
use std::path::Path;
use suelovivo_timeseries::{Network, Pair, invert_stack};
use suelovivo_types::Raster;

const MONTHS: [f64; 3] = [6.0, 12.0, 24.0];
/// Centre and radius of the ground that moves with the seasons, m.
const PATCH: (f64, f64, f64) = (300.0, 0.0, 600.0);

struct History {
    width: usize,
    height: usize,
    days: Vec<f64>,
    pairs: Vec<Pair>,
    observations: Vec<Vec<f32>>,
    coherence: Vec<Raster<f32>>,
    truth: Vec<f32>,
    marks: Vec<u8>,
    /// East, north and height of each cell, m.
    place: [Vec<f32>; 3],
}

fn floats(path: &Path) -> Vec<f32> {
    std::fs::read(path)
        .unwrap_or_else(|e| panic!("{}: {e}", path.display()))
        .as_chunks::<4>()
        .0
        .iter()
        .map(|&b| f32::from_le_bytes(b))
        .collect()
}

fn load(dir: &Path) -> History {
    let meta = std::fs::read_to_string(dir.join("meta.txt")).expect("meta.txt");
    let mut lines = meta.lines();
    let head: Vec<&str> = lines.next().expect("header").split(' ').collect();
    let number = |i: usize| head[i].parse::<usize>().expect("size");
    let (width, height, dates) = (number(0), number(1), number(3));
    let days: Vec<f64> = lines
        .by_ref()
        .take(dates)
        .map(|l| l.parse().expect("day"))
        .collect();
    let pairs: Vec<Pair> = lines
        .map(|l| {
            let (a, b) = l.split_once(' ').expect("pair");
            Pair {
                first: a.parse().expect("date"),
                second: b.parse().expect("date"),
            }
        })
        .collect();
    let cells = width * height;
    let split = |v: Vec<f32>| {
        v.chunks_exact(cells)
            .map(<[f32]>::to_vec)
            .collect::<Vec<_>>()
    };
    let ground = split(floats(&dir.join("ground.f32")));
    History {
        width,
        height,
        days,
        observations: split(floats(&dir.join("observations.f32"))),
        coherence: split(floats(&dir.join("coherence.f32")))
            .into_iter()
            .map(|data| Raster {
                width,
                height,
                data,
            })
            .collect(),
        pairs,
        truth: floats(&dir.join("rate.f32")),
        marks: std::fs::read(dir.join("marks.u8")).expect("marks"),
        place: [ground[0].clone(), ground[1].clone(), ground[2].clone()],
    }
}

/// What is added to the ground truth of one history.
#[derive(Clone, Copy, Default)]
struct Attack {
    /// Delay per metre of height: its random spread and its yearly swing.
    air_random: f64,
    air_yearly: f64,
    /// Amplitude of the yearly motion of the patch, m.
    season: f64,
}

type Case<'a> = (&'a str, &'a [(u64, History)], Attack);

/// One row of the table, summed over seeds.
#[derive(Default)]
struct Tally {
    all: (usize, usize),
    affected: (usize, usize),
    /// Against the slope the true motion has over the dates used.
    slope: (usize, usize),
    false_alarms: (usize, usize),
    no_margin: (usize, usize),
    half_widths: Vec<f64>,
}

fn add(t: &mut (usize, usize), hit: bool) {
    t.0 += usize::from(hit);
    t.1 += 1;
}

fn slope(days: &[f64], values: &[f64]) -> f64 {
    let n = days.len() as f64;
    let mean = days.iter().sum::<f64>() / n / 365.25;
    let (mut top, mut bottom) = (0.0, 0.0);
    for (d, v) in days.iter().zip(values) {
        let t = d / 365.25 - mean;
        top += t * v;
        bottom += t * t;
    }
    top / bottom
}

fn run(history: &History, seed: u64, attack: Attack, tallies: &mut [Tally; 3]) {
    let mut state = seed.wrapping_mul(0xd129_8a7c_4f35_9b61) | 1;
    let mut uniform = move || {
        state ^= state << 13;
        state ^= state >> 7;
        state ^= state << 17;
        (state >> 11) as f64 / (1u64 << 53) as f64
    };
    let air_phase = TAU * uniform();
    let season_phase = TAU * uniform();
    // Delay per metre of height on each date.
    let gradient: Vec<f64> = history
        .days
        .iter()
        .map(|day| {
            let normal = (-2.0 * (1.0 - uniform()).ln()).sqrt() * (TAU * uniform()).cos();
            attack.air_random * normal + attack.air_yearly * (TAU * day / 365.25 + air_phase).sin()
        })
        .collect();
    let cells = history.width * history.height;
    let [east, north, up] = &history.place;
    let still: Vec<usize> = (0..cells).filter(|&k| history.marks[k] & 1 != 0).collect();
    let mean_of =
        |f: &dyn Fn(usize) -> f64| still.iter().map(|&k| f(k)).sum::<f64>() / still.len() as f64;
    let base = mean_of(&|k| f64::from(up[k]));
    let from_patch = |k: usize| (f64::from(east[k]) - PATCH.0).hypot(f64::from(north[k]) - PATCH.1);
    let shape: Vec<f64> = (0..cells)
        .map(|k| (-from_patch(k).powi(2) / (2.0 * PATCH.2 * PATCH.2)).exp())
        .collect();
    let shape_still = mean_of(&|k| shape[k]);
    let swing =
        |date: usize| attack.season * (TAU * history.days[date] / 365.25 + season_phase).sin();
    // Both additions relative to the still area, like the observations.
    let added = |date: usize, k: usize| {
        gradient[date] * (f64::from(up[k]) - base) + swing(date) * (shape[k] - shape_still)
    };
    let observations: Vec<Raster<f32>> = history
        .observations
        .iter()
        .zip(&history.pairs)
        .map(|(values, pair)| Raster {
            width: history.width,
            height: history.height,
            data: (0..cells)
                .map(|k| {
                    (f64::from(values[k]) + added(pair.second, k) - added(pair.first, k)) as f32
                })
                .collect(),
        })
        .collect();

    for (&months, tally) in MONTHS.iter().zip(tallies) {
        let length = history
            .days
            .iter()
            .take_while(|&&d| d <= months * 30.44)
            .count();
        let count = history
            .pairs
            .iter()
            .take_while(|p| p.second < length)
            .count();
        let days = &history.days[..length];
        let series = invert_stack(
            &Network {
                days: days.to_vec(),
                pairs: history.pairs[..count].to_vec(),
            },
            &observations[..count],
            &history.coherence[..count],
        );
        let swings: Vec<f64> = (0..length).map(swing).collect();
        let swing_slope = slope(days, &swings);
        for j in 4..history.height - 4 {
            for i in 3..history.width - 3 {
                let k = j * history.width + i;
                if series.dates.data[k] < 3 {
                    continue;
                }
                let got = f64::from(series.velocity.data[k]);
                let ci = f64::from(series.velocity_ci95.data[k]);
                add(&mut tally.no_margin, !ci.is_finite());
                if !ci.is_finite() {
                    continue;
                }
                let want = f64::from(history.truth[k]);
                let hit = (got - want).abs() <= ci;
                add(&mut tally.all, hit);
                tally.half_widths.push(ci);
                let relief = attack.air_random != 0.0 && (f64::from(up[k]) - base).abs() >= 100.0;
                let patch = attack.season != 0.0 && from_patch(k) < PATCH.2;
                if relief || patch {
                    add(&mut tally.affected, hit);
                }
                if attack.season != 0.0 {
                    let moving = want + swing_slope * (shape[k] - shape_still);
                    add(&mut tally.slope, (got - moving).abs() <= ci);
                }
                if history.marks[k] & 2 != 0 {
                    add(&mut tally.false_alarms, got.abs() > ci);
                }
            }
        }
    }
}

fn main() {
    let root = std::env::args().nth(1).expect("directory of dumps");
    let root = Path::new(&root);
    let load_all = |name: &str| -> Vec<(u64, History)> {
        (21..=26)
            .map(|seed| (seed, load(&root.join(name).join(format!("seed{seed}")))))
            .collect()
    };
    let full = load_all("full");
    let winter = load_all("winter");
    let thin = load_all("thin");
    let none = Attack::default();
    let mild = Attack {
        air_random: 2e-5,
        ..none
    };
    let cases: [Case; 9] = [
        ("none", &full, none),
        ("air follows relief, mild", &full, mild),
        (
            "air follows relief, strong",
            &full,
            Attack {
                air_random: 5e-5,
                ..none
            },
        ),
        (
            "air follows relief, seasonal",
            &full,
            Attack {
                air_yearly: 3e-5,
                ..mild
            },
        ),
        ("no winter images", &winter, none),
        ("no winter, 30 % lost", &thin, none),
        (
            "seasonal ground, 5 mm",
            &full,
            Attack {
                season: 0.005,
                ..none
            },
        ),
        (
            "seasonal ground, 15 mm",
            &full,
            Attack {
                season: 0.015,
                ..none
            },
        ),
        (
            "all together",
            &winter,
            Attack {
                air_yearly: 3e-5,
                season: 0.005,
                ..mild
            },
        ),
    ];
    let percent = |t: (usize, usize)| {
        if t.1 == 0 {
            "-".to_string()
        } else {
            format!("{:.1} %", 100.0 * t.0 as f64 / t.1 as f64)
        }
    };
    println!(
        "| attack | months | truth inside, all | truth inside, affected | against the slope seen | false alarms | median half width, mm/yr | no margin |"
    );
    println!("|---|---|---|---|---|---|---|---|");
    for (name, histories, attack) in cases {
        let mut tallies: [Tally; 3] = Default::default();
        for (seed, history) in histories {
            run(history, *seed, attack, &mut tallies);
        }
        for (months, mut t) in MONTHS.iter().zip(tallies) {
            t.half_widths.sort_by(f64::total_cmp);
            println!(
                "| {name} | {months:.0} | {} | {} | {} | {} | {:.1} | {} |",
                percent(t.all),
                percent(t.affected),
                percent(t.slope),
                percent(t.false_alarms),
                t.half_widths[t.half_widths.len() / 2] * 1e3,
                percent(t.no_margin),
            );
        }
    }
}
