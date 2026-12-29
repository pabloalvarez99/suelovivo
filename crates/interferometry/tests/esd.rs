//! Spectral diversity on an overlap with a known azimuth error.

use std::f64::consts::PI;
use suelovivo_interferometry::geo::{self, Geodetic};
use suelovivo_interferometry::*;
use suelovivo_types::*;

const N: usize = 96;
const LINE_INTERVAL: f64 = 0.002_055_6;

fn geometry() -> RadarGeometry {
    let (radius, lon) = (7_071_000.0f64, -67.0f64.to_radians());
    let rate = (3.986_004_418e14 / radius.powi(3)).sqrt();
    let orbit: Vec<StateVector> = (-6..=6)
        .map(|k| {
            let time = f64::from(k) * 10.0;
            let (s, c) = ((-31.5f64).to_radians() - rate * time).sin_cos();
            StateVector {
                time,
                position: [radius * c * lon.cos(), radius * c * lon.sin(), radius * s],
                velocity: [
                    radius * rate * s * lon.cos(),
                    radius * rate * s * lon.sin(),
                    -radius * rate * c,
                ],
            }
        })
        .collect();
    let centre = geo::to_ecef(Geodetic {
        lat: -31.5,
        lon: -71.3,
        height: 0.0,
    });
    let (t, r) = geo::geo_to_radar(&orbit, centre, 0.0).unwrap();
    RadarGeometry {
        wavelength: 0.055_465_76,
        near_range: r - 100.0,
        range_spacing: 2.329_562,
        first_line_time: t - 0.1,
        line_interval: LINE_INTERVAL,
        orbit,
    }
}

/// An image of the common scatterers as one burst sees them, `shift` lines late.
fn look(scatterers: &[(f64, f64)], mid_offset: f64, shift: f64) -> Slc {
    let geometry = geometry();
    let tau = geo::range_time(geometry.near_range);
    let tops = TopsBurst {
        steering_rate: 1.59f64.to_radians(),
        fm_rate: RangePolynomial {
            tau0: tau,
            c: [-2300.0, 0.0, 0.0],
        },
        doppler_centroid: RangePolynomial {
            tau0: tau,
            c: [30.0, 0.0, 0.0],
        },
        mid_time: geometry.first_line_time + mid_offset,
        mid_range_time: tau,
    };
    let mut slc = Slc {
        samples: Raster::new(N, N),
        geometry,
        tops: Some(tops),
    };
    let ramp = Ramp::new(&slc).unwrap();
    let mut samples = vec![Complex32::default(); N * N];
    for (k, out) in samples.iter_mut().enumerate() {
        let (line, sample) = (k / N, k % N);
        let column = ramp.column(sample as f64);
        let x = line as f64 - shift;
        let (mut re, mut im) = (0.0, 0.0);
        for t in x.floor() as isize - 15..=x.floor() as isize + 16 {
            // Low-passed to 0.7 of the sampled band.
            let u = x - t as f64;
            let sinc = if u == 0.0 {
                1.0
            } else {
                (0.7 * PI * u).sin() / (0.7 * PI * u)
            };
            let weight = 0.7 * sinc * (0.5 + 0.5 * (PI * u / 17.0).cos());
            let (a, b) = scatterers[(t + 32) as usize * N + sample];
            let phase = ramp.phase(column, line as f64) - ramp.phase(column, t as f64 + shift);
            let (s, c) = phase.sin_cos();
            re += weight * (a * c - b * s);
            im += weight * (a * s + b * c);
        }
        *out = Complex32::new(re as f32, im as f32);
    }
    slc.samples.data = samples;
    slc
}

#[test]
fn recovers_an_azimuth_error_of_a_fiftieth_of_a_line() {
    let mut state = 0x9e37_79b9u64;
    let mut uniform = move || {
        state ^= state << 13;
        state ^= state >> 7;
        state ^= state << 17;
        (state >> 40) as f64 / 16_777_216.0 - 0.5
    };
    let scatterers: Vec<_> = (0..(N + 64) * N).map(|_| (uniform(), uniform())).collect();
    let flat = Dem {
        north: -31.4,
        west: -71.4,
        lat_step: 0.01,
        lon_step: 0.01,
        height: Raster::new(21, 21),
    };
    for error in [0.02, -0.035] {
        // The two bursts see this ground one burst cycle apart.
        let bursts = [1.35, -1.35].map(|mid| {
            let reference = look(&scatterers, mid, 0.0);
            let secondary = look(&scatterers, mid, error);
            let map = GeometryMap::new(&reference, &secondary, &flat, 8, 8);
            let resampled = resample_secondary(&reference, &secondary, &map, (0.0, 0.0));
            (reference, resampled)
        });
        let [early, late] = bursts.each_ref().map(|(reference, secondary)| Look {
            reference,
            secondary,
            first_line: 8,
        });
        let got = spectral_diversity(&early, &late, N - 16).unwrap().lines;
        println!("error {error} recovered {got:.5}");
        assert!((got - error).abs() < 0.002, "{error}: {got}");
    }
}
