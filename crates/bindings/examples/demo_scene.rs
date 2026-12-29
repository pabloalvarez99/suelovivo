//! Builds the viewer's demo: a simulated radar pair (`synth`) over invented
//! ground, run through the same chain a real pair would take
//! (`interferometry`), and written in the viewer's scene format.
//!
//! The result is wrapped phase only: nothing here turns rings into
//! millimetres, and the simulator's truth is used to check, never to fill in.

use std::f64::consts::{PI, TAU};
use std::path::PathBuf;

use suelovivo_bindings::scene::{Layer, Scene, Source};
use suelovivo_interferometry::geo::Geodetic;
use suelovivo_interferometry::*;
use suelovivo_synth::{Atmosphere, Deformation, Hill, Scene as Ground};

/// Lines and samples averaged into one interferogram pixel (about 60 m).
const LOOKS: (usize, usize) = (4, 16);
const CELL_M: f64 = 60.0;

fn ground() -> Ground {
    let hill = |east, north, radius, height| Hill {
        east,
        north,
        radius,
        height,
    };
    Ground {
        hills: vec![
            hill(-3800.0, 1500.0, 1500.0, 420.0),
            hill(3200.0, -2600.0, 2000.0, 600.0),
            hill(2500.0, 3500.0, 900.0, 250.0),
            hill(-1500.0, -3800.0, 1100.0, 300.0),
        ],
        lines: 1024,
        samples: 3072,
        deformation: vec![Deformation::Mogi {
            east: 0.0,
            north: 0.0,
            depth: 2500.0,
            volume: 2.6e6,
        }],
        atmosphere: Some(Atmosphere {
            rms: 0.003,
            outer_scale: 12_000.0,
            inner_scale: 400.0,
        }),
        temporal_coherence: 0.8,
        seed: 2015,
        ..Ground::default()
    }
}

fn main() {
    let dir: PathBuf = std::env::args_os()
        .nth(1)
        .expect("usage: demo_scene <output directory>")
        .into();
    let ground = ground();
    let pair = ground.generate();
    let (reference, secondary) = (&pair.reference[0], &pair.secondary[0]);

    let map = GeometryMap::new(reference, secondary, &pair.dem, 16, 16);
    let geometric = resample_secondary(reference, secondary, &map, (0.0, 0.0));
    let shift = amplitude_shift(reference, &geometric).expect("no correlation peak");
    let resampled = resample_secondary(reference, secondary, &map, shift);
    let mut image = interferogram(reference, &resampled, &map, LOOKS);

    let error = residual(&image, &pair.truth[0]);
    eprintln!("shift {shift:?} lines/samples, phase error {error:.3} rad rms");
    assert!(error < 0.3, "the chain does not recover the injected phase");

    image.phase = goldstein(&image.phase, 0.5);
    let product = geocode(&image, CELL_M).expect("nothing to geocode");

    let geometry = &reference.geometry;
    let centre = Geodetic {
        lat: ground.latitude,
        lon: ground.longitude,
        height: ground.base_height,
    };
    let los_enu = line_of_sight(geometry, centre).expect("no line of sight");
    // Ellipsoidal heights; phase wrapped; no displacement and so no margin.
    let scene = Scene {
        id: "simulated-pair".into(),
        source: Source::Synthetic,
        title_es: "Ejemplo simulado: un suelo que se infla".into(),
        title_en: "Simulated example: ground that swells".into(),
        width: product.phase.width,
        height: product.phase.height,
        pixel_m: CELL_M,
        wavelength_m: geometry.wavelength,
        los_enu,
        attribution: Vec::new(),
        layers: vec![
            (Layer::Phase, product.phase.data),
            (Layer::Coherence, product.coherence.data),
            (Layer::Height, product.height.data),
        ],
    };
    scene.write(&dir).expect("cannot write the scene");
}

/// Root mean square difference between the interferogram and the phase the
/// simulator injected, over coherent pixels, radians.
fn residual(image: &Interferogram, truth: &suelovivo_synth::Truth) -> f64 {
    let width = truth.deformation_phase.width;
    let (mut sum, mut count) = (0.0, 0usize);
    for (k, (&phase, &coherence)) in image
        .phase
        .data
        .iter()
        .zip(&image.coherence.data)
        .enumerate()
    {
        if coherence.is_nan() || coherence <= 0.3 {
            continue;
        }
        let (x, y) = (k % image.phase.width, k / image.phase.width);
        let mut injected = 0.0;
        for line in y * LOOKS.0..(y + 1) * LOOKS.0 {
            for sample in x * LOOKS.1..(x + 1) * LOOKS.1 {
                let p = line * width + sample;
                injected += f64::from(truth.deformation_phase.data[p])
                    + f64::from(truth.atmosphere_phase.data[p]);
            }
        }
        injected /= (LOOKS.0 * LOOKS.1) as f64;
        let difference = (f64::from(phase) - injected + PI).rem_euclid(TAU) - PI;
        sum += difference * difference;
        count += 1;
    }
    assert!(count > image.phase.data.len() / 2, "mostly incoherent");
    (sum / count as f64).sqrt()
}
