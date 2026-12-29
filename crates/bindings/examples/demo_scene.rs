//! Builds the viewer's demo: a simulated radar pair (`synth`) over invented
//! ground, run through the same chain a real pair would take
//! (`interferometry`), and written in the viewer's scene format.
//!
//! Rings become millimetres with a provisional unwrapper (below), to be
//! replaced by the `unwrap` crate. The simulator's truth is used to check the
//! result and its margin, never to fill anything in.

use std::collections::BinaryHeap;
use std::f64::consts::{PI, TAU};
use std::path::PathBuf;

use suelovivo_bindings::scene::{Layer, Scene, Source};
use suelovivo_interferometry::geo::Geodetic;
use suelovivo_interferometry::*;
use suelovivo_synth::{Atmosphere, Deformation, Hill, Scene as Ground};
use suelovivo_types::Raster;

/// Atmospheric delay injected, root mean square, m.
const ATMOSPHERE_M: f64 = 0.003;
/// Radius of the area taken as still, m.
const REFERENCE_M: f64 = 600.0;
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
            rms: ATMOSPHERE_M,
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
    let mut product = geocode(&image, CELL_M).expect("nothing to geocode");

    let geometry = &reference.geometry;
    let (width, height) = (product.phase.width, product.phase.height);
    // A patch with no signal, as water or dense vegetation would leave: the
    // viewer has to show it as unknown, not as still.
    let radius = width / 12;
    for (k, c) in product.coherence.data.iter_mut().enumerate() {
        let (dx, dy) = (
            (k % width).abs_diff(width * 3 / 4),
            (k / width).abs_diff(height / 4),
        );
        if dx * dx + 2 * dy * dy <= radius * radius && !c.is_nan() {
            *c = 0.1;
        }
    }
    let unwrapped = unwrap(&product.phase, &product.coherence);

    // South-west of the source, well inside the footprint.
    let zone = disc(width, height, (width / 5, height * 7 / 10));
    let zero = mean(zone.iter().map(|&k| unwrapped[k]));
    assert!(zero.is_finite(), "the reference area has no data");
    // Phase falls as ground approaches the satellite.
    let to_mm = -geometry.wavelength * 1000.0 / (4.0 * PI);
    let los: Vec<f32> = unwrapped
        .iter()
        .map(|&p| (f64::from(p - zero as f32) * to_mm) as f32)
        .collect();
    // Phase noise of the multilooked pixel (half the looks taken as
    // independent) and the atmosphere at the point and at the reference.
    let looks = (LOOKS.0 * LOOKS.1) as f64 / 2.0;
    let sigma: Vec<f32> = product
        .coherence
        .data
        .iter()
        .zip(&los)
        .map(|(&c, &d)| {
            let g2 = f64::from(c * c).clamp(0.01, 0.99);
            let noise = ((1.0 - g2) / (2.0 * looks * g2)).sqrt() * to_mm;
            let air = ATMOSPHERE_M * 1000.0;
            if d.is_finite() {
                (noise * noise + 2.0 * air * air).sqrt() as f32
            } else {
                f32::NAN
            }
        })
        .collect();

    let covered = coverage(
        &image,
        &pair.truth[0],
        geometry.wavelength,
        (&product, &los, &sigma, &zone),
    );
    eprintln!("truth inside 2 sigma: {:.1} %", covered * 100.0);
    assert!(covered >= 0.95, "the margin is too narrow");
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
        width,
        height,
        pixel_m: CELL_M,
        wavelength_m: geometry.wavelength,
        los_enu,
        attribution: Vec::new(),
        reference: Some((width / 5, height * 7 / 10, REFERENCE_M)),
        stack: None,
        layers: vec![
            (Layer::Phase, product.phase.data),
            (Layer::Los, los),
            (Layer::Sigma, sigma),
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

fn mean(values: impl Iterator<Item = f32>) -> f64 {
    let (sum, n) = values
        .filter(|v| v.is_finite())
        .fold((0.0, 0usize), |(s, n), v| (s + f64::from(v), n + 1));
    sum / n as f64
}

/// Indices of the pixels within [`REFERENCE_M`] of a pixel.
fn disc(width: usize, height: usize, (cx, cy): (usize, usize)) -> Vec<usize> {
    let r = REFERENCE_M / CELL_M;
    (0..width * height)
        .filter(|k| {
            let (dx, dy) = (
                (k % width) as f64 - cx as f64,
                (k / width) as f64 - cy as f64,
            );
            dx * dx + dy * dy <= r * r
        })
        .collect()
}

/// Provisional quality-guided unwrapping: grows from the most coherent pixel,
/// always taking the most coherent neighbour next, and adds whole cycles so
/// that no step between neighbours exceeds half a cycle. NaN where coherence
/// is too low or the region is not connected to the start.
fn unwrap(phase: &Raster<f32>, coherence: &Raster<f32>) -> Vec<f32> {
    let width = phase.width;
    let usable = |k: usize| coherence.data[k] > 0.3 && phase.data[k].is_finite();
    let rank = |k: usize| (coherence.data[k] * 1e6) as u32;
    let mut out = vec![f32::NAN; phase.data.len()];
    let Some(start) = (0..out.len())
        .filter(|&k| usable(k))
        .max_by_key(|&k| rank(k))
    else {
        return out;
    };
    out[start] = phase.data[start];
    let mut front = BinaryHeap::from([(rank(start), start)]);
    while let Some((_, k)) = front.pop() {
        let (x, y) = (k % width, k / width);
        let neighbours = [
            (x > 0).then(|| k - 1),
            (x + 1 < width).then(|| k + 1),
            (y > 0).then(|| k - width),
            (y + 1 < phase.height).then(|| k + width),
        ];
        for n in neighbours.into_iter().flatten() {
            if usable(n) && out[n].is_nan() {
                let turns = ((out[k] - phase.data[n]) / std::f32::consts::TAU).round();
                out[n] = phase.data[n] + turns * std::f32::consts::TAU;
                front.push((rank(n), n));
            }
        }
    }
    out
}

/// Fraction of pixels whose true movement, relative to the reference area, is
/// within two sigma of the measured one. The truth is carried to the map grid
/// the same way the measurement was.
fn coverage(
    image: &Interferogram,
    truth: &suelovivo_synth::Truth,
    wavelength: f64,
    (product, los, sigma, zone): (&Geocoded, &[f32], &[f32], &[usize]),
) -> f64 {
    let columns = truth.displacement.width;
    let mut injected = image.phase.clone();
    let k = 4.0 * PI / wavelength;
    for (p, out) in injected.data.iter_mut().enumerate() {
        let (x, y) = (p % image.phase.width, p / image.phase.width);
        let line = y * LOOKS.0 + LOOKS.0 / 2;
        let sample = x * LOOKS.1 + LOOKS.1 / 2;
        *out = (-k * f64::from(truth.displacement.data[line * columns + sample])) as f32;
    }
    let carried = geocode(
        &Interferogram {
            phase: injected,
            coherence: image.coherence.clone(),
            latitude: image.latitude.clone(),
            longitude: image.longitude.clone(),
            height: image.height.clone(),
        },
        CELL_M,
    )
    .expect("nothing to geocode");
    let expected = unwrap(&carried.phase, &product.coherence);
    let zero = mean(zone.iter().map(|&p| expected[p]));
    let to_mm = -1000.0 / k;
    let (mut inside, mut total) = (0usize, 0usize);
    for p in 0..los.len() {
        let want = (f64::from(expected[p]) - zero) * to_mm;
        if want.is_finite() && los[p].is_finite() {
            total += 1;
            inside += usize::from((f64::from(los[p]) - want).abs() <= 2.0 * f64::from(sigma[p]));
        }
    }
    assert!(total > los.len() / 2, "mostly unmeasured");
    inside as f64 / total as f64
}
