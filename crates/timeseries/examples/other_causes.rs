//! The coherence warning against causes that are not sinking. The rule is in
//! `docs/sudden-steps.md`.
//!
//! `cargo run --release -p suelovivo-timeseries --example other_causes -- [seeds]`

use std::f64::consts::TAU;
use suelovivo_interferometry::{GeometryMap, interferogram, resample_secondary};
use suelovivo_synth::{Atmosphere, Deformation, Pair, Scene};
use suelovivo_types::{Complex32, Slc};

#[path = "common/share.rs"]
#[allow(dead_code)]
mod share;

const LOOKS: (usize, usize) = (4, 16);
const WAVELENGTH: f64 = 0.055_465_76;

fn scene(seed: u64, sink_cycles: f64) -> Scene {
    let base = Scene::default();
    let peak = sink_cycles * WAVELENGTH / 2.0 / base.incidence.to_radians().cos();
    Scene {
        seed,
        deformation: vec![Deformation::Gaussian {
            east: 0.0,
            north: 0.0,
            radius: 100.0,
            peak: [0.0, 0.0, -peak],
        }],
        atmosphere: Some(Atmosphere {
            rms: 0.003,
            outer_scale: 4000.0,
            inner_scale: 400.0,
        }),
        temporal_coherence: 0.9,
        threads: 2,
        ..base
    }
}

/// Metres east and north of the centre of each full-resolution pixel.
fn ground(scene: &Scene, pair: &Pair) -> Vec<(f64, f64)> {
    let truth = &pair.truth[0];
    let east = 111_320.0 * scene.latitude.to_radians().cos();
    truth
        .longitude
        .data
        .iter()
        .zip(&truth.latitude.data)
        .map(|(lon, lat)| {
            (
                (lon - scene.longitude) * east,
                (lat - scene.latitude) * 111_320.0,
            )
        })
        .collect()
}

/// The second pass with `change(east, north)` applied: the likeness kept of
/// each pixel and the cycles its phase moves.
fn altered(
    second: &Slc,
    other: &Slc,
    place: &[(f64, f64)],
    change: &dyn Fn(f64, f64) -> (f64, f64),
) -> Slc {
    let mut out = second.clone();
    for (k, value) in out.samples.data.iter_mut().enumerate() {
        let (keep, cycles) = change(place[k].0, place[k].1);
        let fresh = other.samples.data[k];
        let rest = (1.0 - keep * keep).max(0.0).sqrt() as f32;
        let mixed = Complex32::new(
            keep as f32 * value.re + rest * fresh.re,
            keep as f32 * value.im + rest * fresh.im,
        );
        let (sin, cos) = (TAU * cycles).sin_cos();
        let (sin, cos) = (sin as f32, cos as f32);
        *value = Complex32::new(
            mixed.re * cos - mixed.im * sin,
            mixed.re * sin + mixed.im * cos,
        );
    }
    out
}

/// Whether the disc of radius `disc` at the centre warns.
fn warns(scene: &Scene, pair: &Pair, second: &Slc, disc: f64) -> bool {
    let a = &pair.reference[0];
    let map = GeometryMap::new(a, second, &pair.dem, 4, 8);
    let resampled = resample_secondary(a, second, &map, (0.0, 0.0));
    let out = interferogram(a, &resampled, &map, LOOKS);
    let place = ground(scene, pair);
    let (mut background, mut inside) = (Vec::new(), Vec::new());
    for j in 0..out.coherence.height {
        for i in 0..out.coherence.width {
            let value = out.coherence.data[j * out.coherence.width + i];
            if value.is_nan() || value <= 0.0 {
                continue;
            }
            let k = (j * LOOKS.0 + LOOKS.0 / 2) * scene.samples + i * LOOKS.1 + LOOKS.1 / 2;
            let away = place[k].0.hypot(place[k].1);
            if away < disc {
                inside.push(value);
            } else if away > 450.0 {
                background.push(value);
            }
        }
    }
    background.sort_by(f32::total_cmp);
    let threshold = background[background.len() / 100];
    inside.iter().filter(|v| **v < threshold).count() >= 4
}

/// Likeness `keep` inside `radius`, fading to 1 over another fifth of it.
fn patch(east: f64, north: f64, radius: f64, keep: f64) -> f64 {
    let past = ((east.hypot(north) - radius) / (0.2 * radius)).clamp(0.0, 1.0);
    keep + (1.0 - keep) * past
}

fn square(east: f64, north: f64, side: f64) -> bool {
    east.abs() < side / 2.0 && north.abs() < side / 2.0
}

type Change = Box<dyn Fn(f64, f64) -> (f64, f64)>;

fn main() {
    let seeds: u64 = std::env::args()
        .nth(1)
        .map_or(8, |a| a.parse().expect("seeds"));
    share::some(seeds);
    // Name, whether it is sinking, bowl cycles, what else changes, disc radius.
    let mut cases: Vec<(String, bool, f64, Change, f64)> = vec![(
        "nothing".into(),
        false,
        0.0,
        Box::new(|_, _| (1.0, 0.0)),
        300.0,
    )];
    for radius in [150.0, 600.0] {
        for keep in [0.7, 0.4] {
            cases.push((
                format!("vegetation, radius {radius} m, likeness {keep}"),
                false,
                0.0,
                Box::new(move |e, n| (patch(e, n, radius, keep), 0.0)),
                300.0,
            ));
        }
    }
    cases.push((
        "rain everywhere".into(),
        false,
        0.0,
        Box::new(|_, _| (0.6, 0.0)),
        300.0,
    ));
    cases.push((
        "rain cell, radius 600 m".into(),
        false,
        0.0,
        Box::new(|e, n| (patch(e, n, 600.0, 0.6), 0.0)),
        300.0,
    ));
    cases.push((
        "works, 150 m square".into(),
        false,
        0.0,
        Box::new(|e, n| (if square(e, n, 150.0) { 0.0 } else { 1.0 }, 0.0)),
        300.0,
    ));
    for cycles in [0.25, 0.5, 1.0, 2.0] {
        cases.push((
            format!("sharp block sinking {cycles} cycles"),
            true,
            0.0,
            Box::new(move |e, n| (1.0, if square(e, n, 300.0) { cycles } else { 0.0 })),
            300.0,
        ));
    }
    for cycles in [1.0, 2.0] {
        cases.push((
            format!("bowl of {cycles} cycles"),
            true,
            cycles,
            Box::new(|_, _| (1.0, 0.0)),
            200.0,
        ));
        cases.push((
            format!("bowl of {cycles} cycles under rain"),
            true,
            cycles,
            Box::new(|_, _| (0.6, 0.0)),
            200.0,
        ));
        cases.push((
            format!("bowl of {cycles} cycles in vegetation"),
            true,
            cycles,
            Box::new(|e, n| (patch(e, n, 600.0, 0.7), 0.0)),
            200.0,
        ));
    }

    let mut warned = vec![0; cases.len()];
    for seed in 1..=seeds {
        let other = scene(seed + 1000, 0.0).generate();
        for cycles in [0.0, 1.0, 2.0] {
            let this = scene(seed, cycles);
            let pair = this.generate();
            let place = ground(&this, &pair);
            for (n, (_, _, bowl, change, disc)) in cases.iter().enumerate() {
                if *bowl == cycles {
                    let second = altered(&pair.secondary[0], &other.secondary[0], &place, change);
                    warned[n] += u64::from(warns(&this, &pair, &second, *disc));
                }
            }
        }
    }
    println!("| cause | sinking | scenes that warn |\n|---|---|---|");
    for ((name, sinking, ..), n) in cases.iter().zip(warned) {
        let sinking = if *sinking { "yes" } else { "no" };
        println!("| {name} | {sinking} | {n}/{seeds} |");
    }
}
