//! A stack must not repeat from date to date what is random in nature:
//! otherwise a time series looks better than it could ever be.

use suelovivo_synth::{Acquisition, Atmosphere, Deformation, History, Scene};
use suelovivo_types::{Raster, Slc};

/// Flat scene on identical grids, so images compare pixel to pixel.
fn flat() -> Scene {
    Scene {
        lines: 128,
        samples: 256,
        hills: Vec::new(),
        grid_shift: (0.0, 0.0),
        deformation: Vec::new(),
        snr_db: None,
        ..Scene::default()
    }
}

fn dates(days: &[f64]) -> Vec<Acquisition> {
    days.iter()
        .map(|&day| Acquisition {
            day,
            progress: day / 365.25,
            baseline: 0.0,
        })
        .collect()
}

/// Sum of `a · conj(b) · exp(-i·phase)` over a window, and both powers.
fn sums(
    a: &Slc,
    b: &Slc,
    phase: impl Fn(usize) -> f64,
    (rows, columns): (std::ops::Range<usize>, std::ops::Range<usize>),
) -> (f64, f64, f64) {
    let (mut re, mut im, mut pa, mut pb) = (0.0, 0.0, 0.0, 0.0);
    for i in rows {
        for j in columns.clone() {
            let p = i * a.samples.width + j;
            let (x, y) = (a.samples.data[p], b.samples.data[p]);
            let (xr, xi, yr, yi) = (
                f64::from(x.re),
                f64::from(x.im),
                f64::from(y.re),
                f64::from(y.im),
            );
            let (cr, ci) = (xr * yr + xi * yi, xi * yr - xr * yi);
            let (s, c) = phase(p).sin_cos();
            re += cr * c + ci * s;
            im += ci * c - cr * s;
            pa += xr * xr + xi * xi;
            pb += yr * yr + yi * yi;
        }
    }
    (re.hypot(im) / (pa * pb).sqrt(), re, im)
}

fn coherence(a: &Slc, b: &Slc) -> f64 {
    sums(a, b, |_| 0.0, (0..128, 0..256)).0
}

#[test]
fn coherence_fades_with_the_interval_between_any_two_dates() {
    let stack = flat().stack(History {
        acquisitions: dates(&[0.0, 12.0, 60.0, 72.0]),
        coherence_days: 50.0,
        persistent: 0.2,
    });
    let images: Vec<Slc> = (0..4).map(|n| stack.images(n).remove(0)).collect();
    for i in 0..4 {
        for j in i + 1..4 {
            let got = coherence(&images[i], &images[j]);
            let want = f64::from(stack.coherence(i, j));
            assert!((got - want).abs() < 0.03, "{i} {j}: {got} {want}");
        }
    }
    assert!(stack.coherence(0, 1) > stack.coherence(0, 3) + 0.3);
}

/// With nothing changing on the ground, only the noise separates two dates,
/// including two that are not the reference.
#[test]
fn noise_is_new_on_every_date() {
    let stack = Scene {
        snr_db: Some(3.0),
        ..flat()
    }
    .stack(History {
        acquisitions: dates(&[0.0, 1.0, 2.0]),
        coherence_days: 1e12,
        persistent: 0.0,
    });
    let images: Vec<Slc> = (0..3).map(|n| stack.images(n).remove(0)).collect();
    let want = f64::from(stack.coherence(1, 2));
    assert!(want < 0.7);
    for (i, j) in [(0, 1), (0, 2), (1, 2)] {
        let got = coherence(&images[i], &images[j]);
        assert!((got - want).abs() < 0.03, "{i} {j}: {got} {want}");
    }
}

#[test]
fn images_carry_the_stated_motion_and_water_vapour() {
    let scene = Scene {
        deformation: vec![Deformation::Gaussian {
            east: 0.0,
            north: 0.0,
            radius: 300.0,
            peak: [0.0, 0.0, -0.02],
        }],
        atmosphere: Some(Atmosphere {
            rms: 0.004,
            outer_scale: 4000.0,
            inner_scale: 400.0,
        }),
        ..flat()
    };
    let stack = scene.stack(History {
        acquisitions: dates(&[0.0, 365.25, 730.5]),
        coherence_days: 1e12,
        persistent: 0.0,
    });
    let reference = stack.images(0).remove(0);
    let truths: Vec<_> = (0..3).map(|n| stack.truth(n).remove(0)).collect();
    for (n, truth) in truths.iter().enumerate().skip(1) {
        let image = stack.images(n).remove(0);
        let phase = |p: usize| {
            f64::from(truth.deformation_phase.data[p]) + f64::from(truth.atmosphere_phase.data[p])
        };
        for top in (0..128).step_by(16) {
            for left in (0..256).step_by(32) {
                let (g, re, im) = sums(&reference, &image, phase, (top..top + 16, left..left + 32));
                assert!(g > 0.9, "{g}");
                assert!(
                    im.atan2(re).abs() < 0.15,
                    "{n} {top} {left}: {}",
                    im.atan2(re)
                );
            }
        }
    }
    // Twice the time, twice the motion.
    for (once, twice) in truths[1]
        .displacement
        .data
        .iter()
        .zip(&truths[2].displacement.data)
    {
        assert!((2.0 * once - twice).abs() < 1e-5);
    }
    assert!(truths[1].displacement.data.iter().any(|d| d.abs() > 0.01));
    // Each date has its own atmosphere.
    let rms = |r: &Raster<f32>, s: &Raster<f32>| {
        let sum: f32 = r
            .data
            .iter()
            .zip(&s.data)
            .map(|(a, b)| (a - b).powi(2))
            .sum();
        (sum / r.data.len() as f32).sqrt()
    };
    let zero = Raster {
        data: vec![0.0; 128 * 256],
        ..truths[0].atmosphere_phase.clone()
    };
    assert_eq!(truths[0].atmosphere_phase, zero);
    let (a, b) = (&truths[1].atmosphere_phase, &truths[2].atmosphere_phase);
    assert!(rms(a, b) > 0.3 * rms(a, &zero));
}

/// Two dates with the pair's baseline have the pair's geometry.
#[test]
fn geometry_matches_the_pair() {
    let scene = Scene {
        lines: 64,
        samples: 128,
        ..Scene::default()
    };
    let pair = scene.generate();
    let stack = scene.stack(History {
        acquisitions: vec![
            Acquisition {
                day: 0.0,
                progress: 0.0,
                baseline: 500.0,
            },
            Acquisition {
                day: 12.0,
                progress: 1.0,
                baseline: 500.0 + scene.perpendicular_baseline,
            },
        ],
        coherence_days: 30.0,
        persistent: 0.0,
    });
    let (a, b) = (&pair.truth[0], &stack.truth(1)[0]);
    assert_eq!(a.geometric_phase, b.geometric_phase);
    assert_eq!(a.displacement, b.displacement);
    assert_eq!(a.line_offset, b.line_offset);
    assert_eq!(a.sample_offset, b.sample_offset);
}

#[test]
fn any_thread_count_gives_the_same_stack() {
    let run = |threads| {
        let scene = Scene {
            lines: 64,
            samples: 96,
            threads,
            ..Scene::default()
        };
        let stack = scene.stack(History {
            acquisitions: dates(&[0.0, 12.0, 24.0]),
            coherence_days: 40.0,
            persistent: 0.1,
        });
        stack.images(2).remove(0).samples
    };
    assert_eq!(run(1), run(5));
}
