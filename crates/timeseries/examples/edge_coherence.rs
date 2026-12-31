//! Whether loss of coherence at the rim of a narrow sinking warns that
//! something changed. The rule is in `docs/sudden-steps.md`.
//!
//! `cargo run --release -p suelovivo-timeseries --example edge_coherence -- [seeds]`

use suelovivo_interferometry::{GeometryMap, interferogram, resample_secondary};
use suelovivo_synth::{Atmosphere, Deformation, Scene};

#[path = "common/share.rs"]
#[allow(dead_code)]
mod share;

const LOOKS: (usize, usize) = (4, 16);
const WAVELENGTH: f64 = 0.055_465_76;
/// Metres east of the centre of the scene where the control disc sits.
const CONTROL: f64 = 900.0;

/// Low pixels and pixels in the disc over the bowl, then in the control disc.
fn run(seed: u64, radius: f64, cycles: f64) -> [usize; 4] {
    let base = Scene::default();
    let peak = cycles * WAVELENGTH / 2.0 / base.incidence.to_radians().cos();
    let scene = Scene {
        seed,
        deformation: vec![Deformation::Gaussian {
            east: 0.0,
            north: 0.0,
            radius,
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
    };
    let pair = scene.generate();
    let (a, b) = (&pair.reference[0], &pair.secondary[0]);
    let map = GeometryMap::new(a, b, &pair.dem, 4, 8);
    let resampled = resample_secondary(a, b, &map, (0.0, 0.0));
    let out = interferogram(a, &resampled, &map, LOOKS);
    let truth = &pair.truth[0];
    let disc = (2.0 * radius).max(150.0);
    let still = (3.0 * radius).max(450.0);
    let (mut background, mut bowl, mut control) = (Vec::new(), Vec::new(), Vec::new());
    for j in 0..out.coherence.height {
        for i in 0..out.coherence.width {
            let value = out.coherence.data[j * out.coherence.width + i];
            let k = (j * LOOKS.0 + LOOKS.0 / 2) * scene.samples + i * LOOKS.1 + LOOKS.1 / 2;
            let east = (truth.longitude.data[k] - scene.longitude)
                * 111_320.0
                * scene.latitude.to_radians().cos();
            let north = (truth.latitude.data[k] - scene.latitude) * 111_320.0;
            // Zero is no data.
            if value.is_nan() || value <= 0.0 {
                continue;
            }
            if east.hypot(north) < disc {
                bowl.push(value);
            } else if (east - CONTROL).hypot(north) < disc {
                control.push(value);
            } else if east.hypot(north) > still {
                background.push(value);
            }
        }
    }
    background.sort_by(f32::total_cmp);
    let threshold = background[background.len() / 100];
    let low = |disc: &[f32]| disc.iter().filter(|v| **v < threshold).count();
    [low(&bowl), bowl.len(), low(&control), control.len()]
}

fn main() {
    let seeds: u64 = std::env::args()
        .nth(1)
        .map_or(8, |a| a.parse().expect("seeds"));
    share::some(seeds);
    println!("{seeds} scenes per row; one or two cycles of line of sight at the centre\n");
    println!(
        "| radius, m | cycles | scenes that warn | control discs that warn | low pixels in the disc | pixels in the disc |"
    );
    println!("|---|---|---|---|---|---|");
    for radius in [300.0, 100.0, 50.0] {
        for cycles in [0.0, 1.0, 2.0] {
            let runs: Vec<[usize; 4]> = (1..=seeds).map(|s| run(s, radius, cycles)).collect();
            let mean = |i: usize| runs.iter().map(|r| r[i]).sum::<usize>() as f64 / seeds as f64;
            println!(
                "| {radius} | {cycles} | {}/{seeds} | {}/{seeds} | {:.1} | {:.0} |",
                runs.iter().filter(|r| r[0] >= 4).count(),
                runs.iter().filter(|r| r[2] >= 4).count(),
                mean(0),
                mean(1),
            );
        }
    }
}
