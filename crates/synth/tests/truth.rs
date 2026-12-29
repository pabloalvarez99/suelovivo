//! The simulator is what everything else is judged against, so it is judged
//! first: with geometry from `suelovivo-sar` (validated against ESA), with the
//! closed form of the Mogi source and with the images themselves.

use suelovivo_sar::{geodesy, orbit};
use suelovivo_synth::{Atmosphere, Deformation, Pair, Scene};
use suelovivo_types::{Complex32, Raster, SPEED_OF_LIGHT, Slc};

fn small() -> Scene {
    Scene {
        lines: 96,
        samples: 160,
        ..Scene::default()
    }
}

/// Flat scene, identical orbits and grids: the images are aligned pixel to pixel.
fn aligned() -> Scene {
    Scene {
        lines: 128,
        samples: 256,
        hills: Vec::new(),
        perpendicular_baseline: 0.0,
        grid_shift: (0.0, 0.0),
        deformation: Vec::new(),
        temporal_coherence: 1.0,
        snr_db: None,
        ..Scene::default()
    }
}

#[test]
fn truth_positions_satisfy_the_radar_equations() {
    let pair = small().generate();
    let (slc, truth) = (&pair.reference[0], &pair.truth[0]);
    let g = &slc.geometry;
    for (i, j) in [(0, 0), (0, 159), (95, 0), (95, 159), (40, 77)] {
        let p = i * truth.latitude.width + j;
        let ground = geodesy::to_ecef(
            truth.latitude.data[p],
            truth.longitude.data[p],
            f64::from(truth.height.data[p]),
        );
        let time = g.first_line_time + i as f64 * g.line_interval;
        let state = orbit::interpolate(&g.orbit, time).unwrap();
        let look: [f64; 3] = std::array::from_fn(|a| ground[a] - state.position[a]);
        let range = look.iter().map(|v| v * v).sum::<f64>().sqrt();
        let along = look
            .iter()
            .zip(state.velocity)
            .map(|(a, b)| a * b)
            .sum::<f64>()
            / state.velocity.iter().map(|v| v * v).sum::<f64>().sqrt();
        // Heights are stored in single precision.
        assert!((range - g.near_range - j as f64 * g.range_spacing).abs() < 1e-3);
        assert!(along.abs() < 1e-2, "{along}");
    }
}

#[test]
fn mogi_matches_its_closed_form() {
    let source = Deformation::Mogi {
        east: 100.0,
        north: -50.0,
        depth: 2000.0,
        volume: 1e6,
    };
    // Vertical over the source: (1 - ν) ΔV / (π d²).
    let [e, n, u] = source.at(100.0, -50.0);
    assert!((u - 0.75e6 / (std::f64::consts::PI * 4e6)).abs() < 1e-15);
    assert_eq!((e, n), (0.0, 0.0));
    // At one depth away the displacement points 45 degrees up and out.
    let [e, _, u] = source.at(2100.0, -50.0);
    assert!((e - u).abs() < 1e-15 && e > 0.0);
}

fn coherence_and_phase(a: &Slc, b: &Slc, remove: impl Fn(usize) -> f64) -> (f64, f64) {
    let (mut re, mut im, mut pa, mut pb) = (0.0, 0.0, 0.0, 0.0);
    for (p, (x, y)) in a.samples.data.iter().zip(&b.samples.data).enumerate() {
        let (x, y) = (
            (f64::from(x.re), f64::from(x.im)),
            (f64::from(y.re), f64::from(y.im)),
        );
        let z = (x.0 * y.0 + x.1 * y.1, x.1 * y.0 - x.0 * y.1);
        let (s, c) = (-remove(p)).sin_cos();
        re += z.0 * c - z.1 * s;
        im += z.0 * s + z.1 * c;
        pa += x.0 * x.0 + x.1 * x.1;
        pb += y.0 * y.0 + y.1 * y.1;
    }
    (re.hypot(im) / (pa * pb).sqrt(), im.atan2(re))
}

#[test]
fn coherence_follows_surface_change_and_noise() {
    for (temporal, snr_db) in [
        (1.0, None),
        (0.7, None),
        (1.0, Some(3.0)),
        (0.8, Some(10.0)),
    ] {
        let pair = Scene {
            temporal_coherence: temporal,
            snr_db,
            ..aligned()
        }
        .generate();
        let (got, phase) = coherence_and_phase(&pair.reference[0], &pair.secondary[0], |_| 0.0);
        let want = f64::from(pair.truth[0].coherence);
        assert!(
            (got - want).abs() < 0.02,
            "{temporal} {snr_db:?}: {got} {want}"
        );
        assert!(phase.abs() < 0.03, "{phase}");
    }
}

/// With no baseline the interferogram is the deformation and the atmosphere.
#[test]
fn interferogram_carries_the_injected_phase() {
    let scene = Scene {
        deformation: vec![Deformation::Gaussian {
            east: 0.0,
            north: 0.0,
            radius: 300.0,
            peak: [0.02, 0.0, -0.05],
        }],
        atmosphere: Some(Atmosphere {
            rms: 0.008,
            outer_scale: 8000.0,
            inner_scale: 500.0,
        }),
        ..aligned()
    };
    let pair = scene.generate();
    let t = &pair.truth[0];
    let phase = |p: usize| {
        t.geometric_phase.data[p]
            + f64::from(t.deformation_phase.data[p])
            + f64::from(t.atmosphere_phase.data[p])
    };
    let span = |r: &Raster<f32>| {
        let max = r.data.iter().fold(f32::MIN, |a, &b| a.max(b));
        max - r.data.iter().fold(f32::MAX, |a, &b| a.min(b))
    };
    assert!(span(&t.deformation_phase) > 5.0);
    let (with, mean) = coherence_and_phase(&pair.reference[0], &pair.secondary[0], phase);
    let (without, _) = coherence_and_phase(&pair.reference[0], &pair.secondary[0], |_| 0.0);
    assert!(with > 0.99 && mean.abs() < 0.02, "{with} {mean}");
    assert!(without < 0.6, "{without}");
    // Subsidence moves ground away from the satellite.
    let centre = t.displacement.data[64 * 256 + 128];
    assert!(centre < -0.02, "{centre}");
}

/// Band-limited resampling at a fractional position, for stripmap images.
fn sample(image: &Raster<Complex32>, line: f64, column: f64) -> Complex32 {
    let kernel = |x: f64| {
        let y = std::f64::consts::PI * x;
        let sinc = if x == 0.0 { 1.0 } else { y.sin() / y };
        sinc * (0.5 + 0.5 * (y / 8.0).cos())
    };
    let (mut re, mut im) = (0.0, 0.0);
    for i in line.floor() as i64 - 7..=line.floor() as i64 + 8 {
        for j in column.floor() as i64 - 7..=column.floor() as i64 + 8 {
            if i >= 0 && j >= 0 && (i as usize) < image.height && (j as usize) < image.width {
                let v = image.data[i as usize * image.width + j as usize];
                let w = kernel(line - i as f64) * kernel(column - j as f64);
                re += w * f64::from(v.re);
                im += w * f64::from(v.im);
            }
        }
    }
    Complex32::new(re as f32, im as f32)
}

/// With a baseline, relief and shifted grids, resampling by the true offsets
/// and removing the true phase must leave nothing.
#[test]
fn offsets_and_topographic_phase_register_the_pair() {
    let pair = Scene {
        lines: 128,
        samples: 256,
        tops: false,
        temporal_coherence: 1.0,
        snr_db: None,
        ..Scene::default()
    }
    .generate();
    let t = &pair.truth[0];
    let mut moved = pair.secondary[0].clone();
    for i in 0..128 {
        for j in 0..256 {
            let p = i * 256 + j;
            moved.samples.data[p] = sample(
                &pair.secondary[0].samples,
                i as f64 + f64::from(t.line_offset.data[p]),
                j as f64 + f64::from(t.sample_offset.data[p]),
            );
        }
    }
    let phase = |p: usize| t.geometric_phase.data[p] + f64::from(t.deformation_phase.data[p]);
    let (got, mean) = coherence_and_phase(&pair.reference[0], &moved, phase);
    // The edges lack neighbours to interpolate from, hence some margin.
    assert!(got > f64::from(t.coherence) - 0.06, "{got} {}", t.coherence);
    assert!(mean.abs() < 0.03, "{mean}");
    // The relief must actually show in the phase.
    let first = t.geometric_phase.data[0];
    assert!(
        t.geometric_phase
            .data
            .iter()
            .any(|v| (v - first).abs() > 20.0)
    );
}

/// The azimuth spectrum of a TOPS burst sits at the steering Doppler, so two
/// bursts see their shared ground with very different centroids: what enhanced
/// spectral diversity relies on.
#[test]
fn doppler_sweeps_across_a_burst() {
    let pair = Scene {
        bursts: 2,
        lines: 1500,
        samples: 32,
        overlap: 150,
        ..aligned()
    }
    .generate();
    // Mean phase step between neighbouring lines gives the centroid, modulo the
    // line rate.
    let centroid = |slc: &Slc, row: usize| {
        let (mut re, mut im) = (0.0f64, 0.0f64);
        for i in row..row + 20 {
            for j in 0..32 {
                let a = slc.samples.data[(i + 1) * 32 + j];
                let b = slc.samples.data[i * 32 + j];
                re += f64::from(a.re * b.re + a.im * b.im);
                im += f64::from(a.im * b.re - a.re * b.im);
            }
        }
        im.atan2(re) / std::f64::consts::TAU / slc.geometry.line_interval
    };
    let slc = &pair.reference[0];
    let rate = 1.0 / slc.geometry.line_interval;
    // Doppler rate expected from the annotation: ka·ks/(ka − ks).
    let tops = slc.tops.unwrap();
    let ks = 2.0 * 7590.0 / slc.geometry.wavelength * tops.steering_rate;
    let ka = tops
        .fm_rate
        .at(2.0 * slc.geometry.near_range / SPEED_OF_LIGHT);
    let kt = ka * ks / (ka - ks);
    assert!((1700.0..1850.0).contains(&kt), "{kt}");
    // 40 lines near the middle, where the change is smaller than the line rate.
    let step = centroid(slc, 760) - centroid(slc, 720);
    let want = kt * 40.0 * slc.geometry.line_interval;
    let error = (step - want + 1.5 * rate) % rate - 0.5 * rate;
    assert!(error.abs() < 15.0, "{step} {want}");
    // Consecutive bursts are placed an overlap apart.
    let gap = pair.reference[1].geometry.first_line_time - slc.geometry.first_line_time;
    assert!((gap - 1350.0 * slc.geometry.line_interval).abs() < 1e-7);
}

#[test]
fn output_does_not_depend_on_threads() {
    let make = |threads| -> Pair { Scene { threads, ..small() }.generate() };
    let (one, five) = (make(1), make(5));
    assert_eq!(one.reference[0].samples, five.reference[0].samples);
    assert_eq!(one.secondary[0].samples, five.secondary[0].samples);
    assert_eq!(one.truth[0], five.truth[0]);
    assert_eq!(one.dem, five.dem);
}

#[test]
fn timing_error_is_only_in_the_metadata() {
    let honest = small().generate();
    let wrong = Scene {
        timing_error: 0.05,
        ..small()
    }
    .generate();
    assert_eq!(honest.secondary[0].samples, wrong.secondary[0].samples);
    let g = |p: &Pair| p.secondary[0].geometry.first_line_time;
    let lines = (g(&wrong) - g(&honest)) / honest.secondary[0].geometry.line_interval;
    assert!((lines - 0.05).abs() < 1e-4);
}
