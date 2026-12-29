//! Builds the viewer's series demo: a year of acquisitions over ground that
//! swells steadily. The unwrapped interferograms are simulated directly (no
//! radar chain) and inverted with `suelovivo-timeseries`; the injected truth
//! is used to check the result and its margins, never to fill anything in.
//!
//! `cargo run --release -p suelovivo-bindings --example demo_series -- <out-dir>`

use std::error::Error;
use std::f64::consts::{PI, TAU};
use std::path::PathBuf;

use suelovivo_bindings::scene::{Layer, Scene, Source, Stack};
use suelovivo_synth::Deformation;
use suelovivo_timeseries::{Network, Pair, invert_stack};
use suelovivo_types::Raster;

const SIDE: usize = 160;
const CELL_M: f64 = 60.0;
/// Days between acquisitions and number of them: one year of Sentinel-1.
const REVISIT: f64 = 12.0;
const DATES: usize = 31;
/// Atmospheric delay of each date, root mean square, mm.
const ATMOSPHERE_MM: f64 = 3.0;
/// Independent looks behind each pixel, for the phase noise of a pair.
const LOOKS: f64 = 32.0;
const COHERENCE: f32 = 0.8;
/// Independent years simulated to check the margins; the first is published.
const WORLDS: u64 = 12;
const WAVELENGTH_M: f64 = 0.055_465_76;
const REFERENCE: (usize, usize) = (30, 130);
const REFERENCE_M: f64 = 600.0;
const LOS_ENU: [f64; 3] = [0.545, -0.124, 0.829];

/// Deterministic uniform numbers in [0, 1) (SplitMix64).
fn uniform(seed: u64) -> impl FnMut() -> f64 {
    let mut state = seed;
    move || {
        state = state.wrapping_add(0x9e37_79b9_7f4a_7c15);
        let mut z = state;
        z = (z ^ (z >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
        ((z ^ (z >> 31)) >> 11) as f64 / (1_u64 << 53) as f64
    }
}

/// Plane waves of 2 to 12 km with random directions and phases, scaled to the
/// wanted root mean square: the atmosphere of one date.
fn atmosphere(seed: u64) -> impl Fn(f64, f64) -> f64 {
    const WAVES: u64 = 48;
    let mut random = uniform(seed);
    let waves: Vec<[f64; 3]> = (0..WAVES)
        .map(|_| {
            let k = TAU / (2000.0 * libm::pow(6.0, random()));
            let direction = TAU * random();
            [
                k * libm::cos(direction),
                k * libm::sin(direction),
                TAU * random(),
            ]
        })
        .collect();
    let amplitude = ATMOSPHERE_MM * (2.0 / WAVES as f64).sqrt();
    move |e, n| {
        waves
            .iter()
            .map(|w| amplitude * libm::cos(w[0] * e + w[1] * n + w[2]))
            .sum()
    }
}

/// Mean over the reference disc.
fn zero(values: &[f64]) -> f64 {
    let r = REFERENCE_M / CELL_M;
    let inside: Vec<f64> = (0..SIDE * SIDE)
        .filter(|k| {
            let dx = (k % SIDE) as f64 - REFERENCE.0 as f64;
            let dy = (k / SIDE) as f64 - REFERENCE.1 as f64;
            dx * dx + dy * dy <= r * r
        })
        .map(|k| values[k])
        .collect();
    inside.iter().sum::<f64>() / inside.len() as f64
}

fn main() -> Result<(), Box<dyn Error>> {
    let out = PathBuf::from(
        std::env::args()
            .nth(1)
            .ok_or("usage: demo_series <out-dir>")?,
    );
    let ground = Deformation::Mogi {
        east: 0.0,
        north: 0.0,
        depth: 2500.0,
        volume: 1.2e6,
    };
    let position = |k: usize| {
        let half = SIDE as f64 / 2.0;
        (
            ((k % SIDE) as f64 + 0.5 - half) * CELL_M,
            (half - (k / SIDE) as f64 - 0.5) * CELL_M,
        )
    };
    // Line-of-sight movement after one year, mm, positive toward the satellite.
    let yearly: Vec<f64> = (0..SIDE * SIDE)
        .map(|k| {
            let (e, n) = position(k);
            let d = ground.at(e, n);
            1000.0 * (d[0] * LOS_ENU[0] + d[1] * LOS_ENU[1] + d[2] * LOS_ENU[2])
        })
        .collect();
    let days: Vec<f64> = (0..DATES).map(|i| i as f64 * REVISIT).collect();
    // Two atmospheres per value (its date and the first) at two places (the
    // point and the reference area) make each date uncertain by about twice
    // the delay of one; the first date is zero by construction.
    let sigma_date: Vec<f64> = (0..DATES)
        .map(|i| if i == 0 { 0.0 } else { 2.0 * ATMOSPHERE_MM })
        .collect();
    let still = zero(&yearly);
    // Neighbouring pixels share their atmosphere, so one year says little about
    // how often the margins hold: repeat it with other weather.
    let mut inside = [0.0; 2];
    let mut published = None;
    for world in 0..WORLDS {
        // What each date would see: movement so far plus its own atmosphere.
        let seen: Vec<Vec<f64>> = days
            .iter()
            .enumerate()
            .map(|(i, &day)| {
                let air = atmosphere(100 + world * 1000 + i as u64);
                (0..SIDE * SIDE)
                    .map(|k| {
                        let (e, n) = position(k);
                        yearly[k] * day / 365.25 + air(e, n)
                    })
                    .collect()
            })
            .collect();

        // Each date paired with the next two.
        let pairs: Vec<Pair> = (0..DATES)
            .flat_map(|first| {
                (first + 1..DATES.min(first + 3)).map(move |second| Pair { first, second })
            })
            .collect();
        // Cramer-Rao phase noise of a multilooked pixel. It is independent between
        // interferograms, so inverting the network accumulates it from date to
        // date: the rate margin does not model that, hence the check below.
        let g2 = f64::from(COHERENCE * COHERENCE);
        let noise_rad = ((1.0 - g2) / (2.0 * LOOKS * g2)).sqrt();
        let noise_mm = noise_rad * WAVELENGTH_M * 1000.0 / (4.0 * PI);
        let observations: Vec<Raster<f32>> = pairs
            .iter()
            .enumerate()
            .map(|(p, pair)| {
                let mut random = uniform(2015 + world * 1000 + p as u64);
                let mut data: Vec<f64> = (0..SIDE * SIDE)
                    .map(|k| {
                        // Box-Muller.
                        let radius = (-2.0 * libm::log(1.0 - random())).sqrt();
                        let noise = radius * libm::cos(TAU * random());
                        seen[pair.second][k] - seen[pair.first][k] + noise_mm * noise
                    })
                    .collect();
                let still = zero(&data);
                data.iter_mut().for_each(|v| *v -= still);
                Raster {
                    width: SIDE,
                    height: SIDE,
                    // Metres, as the inversion expects.
                    data: data.iter().map(|v| (v / 1000.0) as f32).collect(),
                }
            })
            .collect();
        let coherence = vec![
            Raster {
                width: SIDE,
                height: SIDE,
                data: vec![COHERENCE; SIDE * SIDE],
            };
            pairs.len()
        ];
        let series = invert_stack(
            &Network {
                days: days.clone(),
                pairs: pairs.clone(),
            },
            &observations,
            &coherence,
        );

        let mut counts = (0, 0);
        for k in 0..SIDE * SIDE {
            let want = yearly[k] - still;
            let got = f64::from(series.velocity.data[k]) * 1000.0;
            let margin = f64::from(series.velocity_ci95.data[k]) * 1000.0;
            counts.0 += usize::from((got - want).abs() <= margin);
            for (i, date) in series.displacement.iter().enumerate().skip(1) {
                let truth = want * days[i] / 365.25;
                let value = f64::from(date.data[k]) * 1000.0;
                counts.1 += usize::from((value - truth).abs() <= 2.0 * sigma_date[i]);
            }
        }
        inside[0] += counts.0 as f64 / (SIDE * SIDE * WORLDS as usize) as f64;
        inside[1] += counts.1 as f64 / (SIDE * SIDE * (DATES - 1) * WORLDS as usize) as f64;
        if world == 0 {
            published = Some(series);
        }
    }
    let [rate, dated] = inside;
    eprintln!(
        "truth inside the margin over {WORLDS} years: rate {:.1} %, dates {:.1} %",
        rate * 100.0,
        dated * 100.0
    );
    assert!(rate >= 0.92 && dated >= 0.92, "margins are too narrow");
    let mut series = published.ok_or("no year simulated")?;
    // A patch with no signal, as water or dense vegetation would leave: the
    // viewer has to show it as unknown, not as still.
    let lost: Vec<bool> = (0..SIDE * SIDE)
        .map(|k| {
            let (dx, dy) = ((k % SIDE) as f64 - 125.0, (k / SIDE) as f64 - 38.0);
            dx * dx + 2.0 * dy * dy <= 17.0 * 17.0
        })
        .collect();
    let blank = |r: &mut Raster<f32>| {
        for (v, _) in r.data.iter_mut().zip(&lost).filter(|(_, lost)| **lost) {
            *v = f32::NAN;
        }
    };
    blank(&mut series.velocity);
    blank(&mut series.velocity_ci95);
    series.displacement.iter_mut().for_each(blank);

    let millimetres = |r: &Raster<f32>| r.data.iter().map(|v| v * 1000.0).collect::<Vec<f32>>();
    let height: Vec<f32> = (0..SIDE * SIDE)
        .map(|k| {
            let (e, n) = position(k);
            (600.0 + 90.0 * libm::sin(e / 900.0) * libm::cos(n / 1400.0) + 0.02 * e) as f32
        })
        .collect();
    let scene = Scene {
        id: "simulated-series".to_owned(),
        title_es: "Ejemplo simulado: un año de un suelo que se infla".to_owned(),
        title_en: "Simulated example: a year of ground that swells".to_owned(),
        width: SIDE,
        height: SIDE,
        pixel_m: CELL_M,
        wavelength_m: WAVELENGTH_M,
        los_enu: LOS_ENU,
        source: Source::Synthetic,
        attribution: Vec::new(),
        reference: Some((REFERENCE.0, REFERENCE.1, REFERENCE_M)),
        layers: vec![
            (
                Layer::Coherence,
                lost.iter()
                    .map(|&lost| if lost { 0.1 } else { COHERENCE })
                    .collect(),
            ),
            (Layer::Height, height),
            (Layer::Velocity, millimetres(&series.velocity)),
            (Layer::VelocityCi95, millimetres(&series.velocity_ci95)),
            (
                Layer::Used,
                series.dates.data.iter().map(|&n| n as f32).collect(),
            ),
            (Layer::Misfit, millimetres(&series.misfit)),
        ],
        stack: Some(Stack {
            days,
            sigma_date,
            displacement: series.displacement.iter().map(millimetres).collect(),
        }),
    };
    scene.write(&out)?;
    Ok(())
}
