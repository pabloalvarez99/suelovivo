//! Tries to break the margin of the rate, seasons included. The rule is in
//! `docs/seasonal-fit.md`. The first attack, `docs/margin-attack.md`, ran the
//! version of this program at commit 82b4bce.
//!
//! The histories come from `detect` with `DUMP` set, seeds 31 to 38, as two
//! directories: `dir/full` and `dir/winter` (`MISSING=0`), each holding
//! `seedN`.
//!
//! `cargo run --release -p suelovivo-timeseries --example attack -- dir`

use std::f64::consts::TAU;
use std::path::Path;
use suelovivo_timeseries::{Network, Pair, invert_stack};
use suelovivo_types::Raster;

const MONTHS: [f64; 9] = [6.0, 9.0, 12.0, 15.0, 18.0, 21.0, 24.0, 30.0, 36.0];
/// Starts of the yearly cycle tried, in years.
const PHASES: [f64; 4] = [0.0, 0.25, 0.5, 0.75];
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

/// Form of the yearly cycle of the ground.
#[derive(Clone, Copy, Default, PartialEq)]
enum Shape {
    #[default]
    Sine,
    /// With a half-year harmonic of 30 %.
    Harmonic,
    /// Three months falling, nine recovering.
    FastFall,
}

impl Shape {
    /// Between -1 and 1, `years` from the start of a cycle.
    fn at(self, years: f64) -> f64 {
        let u = years - years.floor();
        let harmonic = |u: f64| (TAU * u).sin() + 0.3 * (2.0 * TAU * u).sin();
        match self {
            Shape::Sine => (TAU * u).sin(),
            Shape::Harmonic => {
                let peak = (0..3600)
                    .map(|i| harmonic(f64::from(i) / 3600.0).abs())
                    .fold(0.0, f64::max);
                harmonic(u) / peak
            }
            Shape::FastFall if u < 0.25 => 1.0 - 8.0 * u,
            Shape::FastFall => -1.0 + (u - 0.25) * 8.0 / 3.0,
        }
    }
}

/// What is added to the ground truth of one history.
#[derive(Clone, Copy, Default)]
struct Attack {
    /// Delay per metre of height: its random spread and its yearly swing.
    air_random: f64,
    air_yearly: f64,
    /// Peak of the yearly motion of the patch, m, and its form.
    season: f64,
    shape: Shape,
}

/// One cell of the tables, summed over seeds.
#[derive(Default, Clone)]
struct Tally {
    all: (usize, usize),
    affected: (usize, usize),
    false_alarms: (usize, usize),
    seen: [(usize, usize); 3],
    half_widths: Vec<f64>,
}

impl Tally {
    fn merge(&mut self, other: &Tally) {
        let sum = |a: &mut (usize, usize), b: (usize, usize)| {
            a.0 += b.0;
            a.1 += b.1;
        };
        sum(&mut self.all, other.all);
        sum(&mut self.affected, other.affected);
        sum(&mut self.false_alarms, other.false_alarms);
        for (a, &b) in self.seen.iter_mut().zip(&other.seen) {
            sum(a, b);
        }
        self.half_widths.extend(&other.half_widths);
    }
}

fn add(t: &mut (usize, usize), hit: bool) {
    t.0 += usize::from(hit);
    t.1 += 1;
}

fn run(history: &History, seed: u64, attack: Attack, phase: f64, tallies: &mut [Tally]) {
    let mut state = seed.wrapping_mul(0xd129_8a7c_4f35_9b61) | 1;
    let mut uniform = move || {
        state ^= state << 13;
        state ^= state >> 7;
        state ^= state << 17;
        (state >> 11) as f64 / (1u64 << 53) as f64
    };
    // Delay per metre of height on each date.
    let gradient: Vec<f64> = history
        .days
        .iter()
        .map(|day| {
            let normal = (-2.0 * (1.0 - uniform()).ln()).sqrt() * (TAU * uniform()).cos();
            attack.air_random * normal + attack.air_yearly * (TAU * (day / 365.25 + phase)).sin()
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
    let swings: Vec<f64> = history
        .days
        .iter()
        .map(|day| attack.season * attack.shape.at(day / 365.25 + phase))
        .collect();
    // Both additions relative to the still area, like the observations.
    let added = |date: usize, k: usize| {
        gradient[date] * (f64::from(up[k]) - base) + swings[date] * (shape[k] - shape_still)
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

    for (&months, tally) in MONTHS.iter().zip(tallies.iter_mut()) {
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
        let series = invert_stack(
            &Network {
                days: history.days[..length].to_vec(),
                pairs: history.pairs[..count].to_vec(),
            },
            &observations[..count],
            &history.coherence[..count],
        );
        for j in 4..history.height - 4 {
            for i in 3..history.width - 3 {
                let k = j * history.width + i;
                let got = f64::from(series.velocity.data[k]);
                let ci = f64::from(series.velocity_ci95.data[k]);
                if series.dates.data[k] < 3 || !ci.is_finite() {
                    continue;
                }
                let hit = (got - f64::from(history.truth[k])).abs() <= ci;
                add(&mut tally.all, hit);
                tally.half_widths.push(ci);
                let relief = attack.air_random != 0.0 && (f64::from(up[k]) - base).abs() >= 100.0;
                let patch = attack.season != 0.0 && from_patch(k) < PATCH.2;
                if relief || patch {
                    add(&mut tally.affected, hit);
                }
                if history.marks[k] & 2 != 0 {
                    add(&mut tally.false_alarms, got.abs() > ci);
                }
                for (b, seen) in tally.seen.iter_mut().enumerate() {
                    if history.marks[k] & (4 << b) != 0 {
                        add(seen, got < -ci);
                    }
                }
            }
        }
    }
}

fn percent(t: (usize, usize)) -> String {
    if t.1 == 0 {
        "-".to_string()
    } else {
        format!("{:.1} %", 100.0 * t.0 as f64 / t.1 as f64)
    }
}

/// The lowest share among the phases.
fn worst(parts: &[Vec<Tally>], length: usize, of: fn(&Tally) -> (usize, usize)) -> String {
    parts
        .iter()
        .map(|p| of(&p[length]))
        .filter(|t| t.1 > 0)
        .min_by(|a, b| (a.0 * b.1).cmp(&(b.0 * a.1)))
        .map_or("-".to_string(), percent)
}

fn main() {
    let root = std::env::args().nth(1).expect("directory of dumps");
    let root = Path::new(&root);
    let load_all = |name: &str| -> Vec<(u64, History)> {
        (31..=38)
            .map(|seed| (seed, load(&root.join(name).join(format!("seed{seed}")))))
            .collect()
    };
    let none = Attack::default();
    let ground = |season: f64, shape: Shape| Attack {
        season,
        shape,
        ..none
    };
    let cases = [
        ("no season", none),
        ("sine 5 mm", ground(0.005, Shape::Sine)),
        ("sine 10 mm", ground(0.010, Shape::Sine)),
        ("sine 15 mm", ground(0.015, Shape::Sine)),
        ("sine 30 mm", ground(0.030, Shape::Sine)),
        (
            "seasonal air",
            Attack {
                air_random: 2e-5,
                air_yearly: 3e-5,
                ..none
            },
        ),
        ("harmonic 15 mm", ground(0.015, Shape::Harmonic)),
        ("fast fall 15 mm", ground(0.015, Shape::FastFall)),
    ];
    println!(
        "| case | months | truth inside, all | affected | worst phase, all | worst phase, affected | false alarms | median half width, mm/yr | points with a rate |"
    );
    println!("|---|---|---|---|---|---|---|---|---|");
    let mut detection = Vec::new();
    let mut evaluated = false;
    for dates in ["full", "winter"] {
        let histories = load_all(dates);
        for (name, attack) in cases {
            let phases = if attack.season == 0.0 && attack.air_yearly == 0.0 {
                &PHASES[..1]
            } else {
                &PHASES[..]
            };
            let parts: Vec<Vec<Tally>> = phases
                .iter()
                .map(|&phase| {
                    let mut tallies = vec![Tally::default(); MONTHS.len()];
                    for (seed, history) in &histories {
                        run(history, *seed, attack, phase, &mut tallies);
                    }
                    tallies
                })
                .collect();
            for (length, months) in MONTHS.iter().enumerate() {
                let mut t = Tally::default();
                for part in &parts {
                    t.merge(&part[length]);
                }
                evaluated |= measured(&t);
                t.half_widths.sort_by(f64::total_cmp);
                let half = t.half_widths.get(t.half_widths.len() / 2);
                println!(
                    "| {name}, {dates} | {months:.0} | {} | {} | {} | {} | {} | {} | {} |",
                    percent(t.all),
                    percent(t.affected),
                    worst(&parts, length, |t| t.all),
                    worst(&parts, length, |t| t.affected),
                    percent(t.false_alarms),
                    half.map_or("-".to_string(), |h| format!("{:.1}", h * 1e3)),
                    t.all.1,
                );
                if attack.season == 0.0 && attack.air_yearly == 0.0 {
                    detection.push(format!(
                        "| {dates} | {months:.0} | {} | {} | {} |",
                        percent(t.seen[0]),
                        percent(t.seen[1]),
                        percent(t.seen[2]),
                    ));
                }
            }
        }
    }
    println!("\n| dates | months | 5 mm/yr seen | 10 mm/yr seen | 20 mm/yr seen |");
    println!("|---|---|---|---|---|");
    for row in detection {
        println!("{row}");
    }
    if !evaluated {
        eprintln!("no row has a point with a margin: nothing was evaluated");
        std::process::exit(1);
    }
}

/// Whether a row had any point with a margin to hold against the truth.
fn measured(t: &Tally) -> bool {
    t.all.1 > 0
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_row_without_a_point_with_a_margin_evaluated_nothing() {
        // Dates too short for a rate: every share of the row is "-".
        let history = History {
            width: 7,
            height: 9,
            days: vec![0.0, 12.0, 24.0],
            pairs: vec![Pair {
                first: 0,
                second: 1,
            }],
            observations: vec![vec![0.0; 63]],
            coherence: vec![Raster {
                width: 7,
                height: 9,
                data: vec![0.9; 63],
            }],
            truth: vec![0.0; 63],
            marks: vec![1; 63],
            place: [vec![0.0; 63], vec![0.0; 63], vec![0.0; 63]],
        };
        let mut tallies = vec![Tally::default(); MONTHS.len()];
        run(&history, 31, Attack::default(), 0.0, &mut tallies);
        assert!(!tallies.iter().any(measured));
        tallies[0].all = (0, 1);
        assert!(measured(&tallies[0]));
    }
}
