//! The chain against `synth`, whose forward model shares no code with it.

use suelovivo_interferometry::*;
use suelovivo_synth::{Pair, Scene, Truth};

const LOOKS: (usize, usize) = (2, 8);

/// RMS difference (m) from the true line-of-sight phase and mean coherence.
fn score(out: &Interferogram, truth: &Truth, wavelength: f64) -> (f64, f64) {
    let (mut sum, mut coherence, mut n) = (0.0, 0.0, 0.0);
    let (w, h) = (out.phase.width, out.phase.height);
    for j in 8..h - 8 {
        for i in 3..w - 3 {
            let mut expected = 0.0;
            for y in 0..LOOKS.0 {
                for x in 0..LOOKS.1 {
                    let k = (j * LOOKS.0 + y) * truth.deformation_phase.width + i * LOOKS.1 + x;
                    expected += f64::from(truth.deformation_phase.data[k]);
                }
            }
            expected /= (LOOKS.0 * LOOKS.1) as f64;
            assert!(out.phase.data[j * w + i].is_finite(), "no data at {j},{i}");
            let e = f64::from(out.phase.data[j * w + i]) - expected;
            let e = e.sin().atan2(e.cos()) * wavelength / (4.0 * std::f64::consts::PI);
            sum += e * e;
            coherence += f64::from(out.coherence.data[j * w + i]);
            n += 1.0;
        }
    }
    ((sum / n).sqrt(), coherence / n)
}

fn chain(
    pair: &Pair,
    burst: usize,
    shift: (f64, f64),
) -> (
    GeometryMap,
    suelovivo_types::Raster<suelovivo_types::Complex32>,
) {
    let (reference, secondary) = (&pair.reference[burst], &pair.secondary[burst]);
    let map = GeometryMap::new(reference, secondary, &pair.dem, 4, 8);
    let resampled = resample_secondary(reference, secondary, &map, shift);
    (map, resampled)
}

#[test]
fn recovers_the_subsidence_of_a_synthetic_scene() {
    let scene = Scene::default();
    let pair = scene.generate();
    let (map, resampled) = chain(&pair, 0, (0.0, 0.0));
    let truth = &pair.truth[0];
    let mut worst = (0.0f64, 0.0f64);
    for line in (16..scene.lines - 16).step_by(17) {
        for sample in (16..scene.samples - 16).step_by(31) {
            let node = map.at(line as f64, sample as f64);
            let k = line * scene.samples + sample;
            // `max` would silently drop a NaN.
            assert!(
                node.line_offset.is_finite(),
                "no geometry at {line},{sample}"
            );
            worst.0 = worst
                .0
                .max((node.line_offset - f64::from(truth.line_offset.data[k])).abs());
            worst.1 = worst
                .1
                .max((node.sample_offset - f64::from(truth.sample_offset.data[k])).abs());
        }
    }
    println!(
        "worst offset error {:.4} lines, {:.4} samples",
        worst.0, worst.1
    );
    let out = interferogram(&pair.reference[0], &resampled, &map, LOOKS);
    let wavelength = pair.reference[0].geometry.wavelength;
    let (rms, coherence) = score(&out, truth, wavelength);
    println!(
        "rms {:.3} mm, coherence {coherence:.3} (expected {:.3})",
        rms * 1e3,
        truth.coherence
    );
    assert!(worst.0 < 0.02 && worst.1 < 0.02, "{worst:?}");
    // Phase noise of a 16-look window at this coherence is about 0.46 mm.
    assert!(rms < 0.8e-3, "{rms}");
    assert!(
        (coherence - f64::from(truth.coherence)).abs() < 0.06,
        "{coherence}"
    );
}

#[test]
fn finds_a_timing_error_between_bursts() {
    let scene = Scene {
        bursts: 2,
        timing_error: 0.02,
        ..Scene::default()
    };
    let pair = scene.generate();
    let (_, first) = chain(&pair, 0, (0.0, 0.0));
    let (_, second) = chain(&pair, 1, (0.0, 0.0));
    let early = Look {
        reference: &pair.reference[0],
        secondary: &first,
        first_line: scene.lines - scene.overlap,
    };
    let late = Look {
        reference: &pair.reference[1],
        secondary: &second,
        first_line: 0,
    };
    assert!(spectral_diversity(&early, &late, scene.overlap + 1).is_none());
    // One look twice sees the ground at one Doppler: there is nothing to measure.
    assert!(spectral_diversity(&early, &early, scene.overlap).is_none());
    let found = spectral_diversity(&early, &late, scene.overlap).unwrap();
    let got = found.lines;
    assert!(found.agreement > 0.3, "{found:?}");
    println!(
        "timing error {} lines, correction {got:.5}",
        scene.timing_error
    );
    assert!((got.abs() - scene.timing_error).abs() < 0.004, "{got}");
    // Applying it must remove the error.
    let (_, first) = chain(&pair, 0, (got, 0.0));
    let (_, second) = chain(&pair, 1, (got, 0.0));
    let early = Look {
        secondary: &first,
        ..early
    };
    let late = Look {
        secondary: &second,
        ..late
    };
    let left = spectral_diversity(&early, &late, scene.overlap)
        .unwrap()
        .lines;
    assert!(left.abs() < 0.004, "{left}");
}

/// Synth puts both passes on one clock; real ones are days apart.
#[test]
fn passes_days_apart_give_the_same_geometry() {
    let pair = Scene {
        lines: 128,
        samples: 256,
        ..Scene::default()
    }
    .generate();
    let (reference, secondary) = (&pair.reference[0], &pair.secondary[0]);
    const LATER: f64 = 24.0 * 86_400.0;
    let mut later = secondary.clone();
    later.geometry.first_line_time += LATER;
    for state in &mut later.geometry.orbit {
        state.time += LATER;
    }
    if let Some(tops) = &mut later.tops {
        tops.mid_time += LATER;
    }
    let same = GeometryMap::new(reference, secondary, &pair.dem, 4, 8);
    let days = GeometryMap::new(reference, &later, &pair.dem, 4, 8);
    for line in [0.0, 63.0, 127.0] {
        for sample in [0.0, 128.0, 255.0] {
            let (a, b) = (same.at(line, sample), days.at(line, sample));
            assert!(b.line_offset.is_finite(), "no geometry at {line},{sample}");
            assert!((a.line_offset - b.line_offset).abs() < 1e-3);
            assert!((a.sample_offset - b.sample_offset).abs() < 1e-3);
        }
    }
}
