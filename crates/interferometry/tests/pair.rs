//! End to end on a pair whose orbit, terrain, ramp and displacement are known.
//!
//! The secondary is built from the reference scatterers with its own
//! interpolator, not the library's. The offsets use `geo`, which has its own
//! tests here; an independent forward model is `synth`'s job.

use std::f64::consts::PI;
use suelovivo_interferometry::fft::Fft;
use suelovivo_interferometry::geo::{self, Geodetic};
use suelovivo_interferometry::*;
use suelovivo_types::*;

const N: usize = 256;
const WAVELENGTH: f64 = 0.055_465_76;
const LINE_INTERVAL: f64 = 0.002_055_6;
const SPACING: f64 = 2.329_562;
const LON: f64 = -67.0;

/// Circular orbit in a meridian plane, heading south, so right is west.
fn orbit(radius: f64, lon: f64) -> Vec<StateVector> {
    let rate = (3.986_004_418e14f64 / radius.powi(3)).sqrt();
    let (cl, sl) = (lon.to_radians().cos(), lon.to_radians().sin());
    (-6..=6)
        .map(|k| {
            let time = f64::from(k) * 10.0;
            let lat = (-31.5f64).to_radians() - rate * time;
            let (s, c) = (lat.sin(), lat.cos());
            StateVector {
                time,
                position: [radius * c * cl, radius * c * sl, radius * s],
                velocity: [
                    radius * rate * s * cl,
                    radius * rate * s * sl,
                    -radius * rate * c,
                ],
            }
        })
        .collect()
}

fn hill(lat: f64, lon: f64) -> f64 {
    let r2 = ((lat + 31.5) / 0.008).powi(2) + ((lon + 71.3) / 0.006).powi(2);
    800.0 + 400.0 * (-r2).exp()
}

fn dem() -> Dem {
    let step = 0.000_25;
    let n = 401;
    let (north, west) = (-31.45, -71.35);
    let mut height = Raster::<f32>::new(n, n);
    for j in 0..n {
        for i in 0..n {
            height.data[j * n + i] = hill(north - j as f64 * step, west + i as f64 * step) as f32;
        }
    }
    Dem {
        north,
        west,
        lat_step: step,
        lon_step: step,
        height,
    }
}

fn geometry(radius: f64, lon: f64) -> RadarGeometry {
    let orbit = orbit(radius, lon);
    let centre = geo::to_ecef(Geodetic {
        lat: -31.5,
        lon: -71.3,
        height: 1000.0,
    });
    let (t, r) = geo::geo_to_radar(&orbit, centre, 0.0).unwrap();
    RadarGeometry {
        wavelength: WAVELENGTH,
        near_range: r - N as f64 / 2.0 * SPACING,
        range_spacing: SPACING,
        first_line_time: t - N as f64 / 2.0 * LINE_INTERVAL,
        line_interval: LINE_INTERVAL,
        orbit,
    }
}

fn burst(g: &RadarGeometry) -> TopsBurst {
    let tau = geo::range_time(g.near_range + N as f64 / 2.0 * g.range_spacing);
    TopsBurst {
        steering_rate: 1.59f64.to_radians(),
        fm_rate: RangePolynomial {
            tau0: tau,
            c: [-2300.0, 4.0e5, 0.0],
        },
        doppler_centroid: RangePolynomial {
            tau0: tau,
            c: [30.0, -2.0e4, 0.0],
        },
        // Away from the burst centre, where the ramp is steep.
        mid_time: g.first_line_time - 0.8,
        mid_range_time: tau,
    }
}

/// Band-limited complex noise, periodic in N.
fn speckle() -> Vec<Complex32> {
    let mut state = 0x2545_f491u64;
    let mut uniform = move || {
        state ^= state << 13;
        state ^= state >> 7;
        state ^= state << 17;
        (state >> 40) as f32 / 16_777_216.0 - 0.5
    };
    let mut z: Vec<Complex32> = (0..N * N)
        .map(|_| Complex32::new(uniform(), uniform()))
        .collect();
    let fft = Fft::new(N);
    fft.square(&mut z, false);
    let kept = |k: usize| k.min(N - k) as f64 <= 0.35 * N as f64;
    for (k, v) in z.iter_mut().enumerate() {
        if !(kept(k / N) && kept(k % N)) {
            *v = Complex32::default();
        }
    }
    fft.square(&mut z, true);
    z
}

/// Line-of-sight displacement toward the satellite, m.
fn displacement(line: f64, sample: f64) -> f64 {
    let r2 = ((line - 128.0) / 45.0).powi(2) + ((sample - 100.0) / 45.0).powi(2);
    0.03 * (-r2).exp()
}

/// Secondary minus reference (line, sample, range difference) at a reference pixel.
fn truth(a: &RadarGeometry, b: &RadarGeometry, dem: &Dem, line: f64, sample: f64) -> [f64; 3] {
    let (t, r) = geo::pixel_to_radar(a, line, sample);
    let p = geo::radar_to_geo(&a.orbit, t, r, |la, lo| geo::dem_height(dem, la, lo)).unwrap();
    let (t2, r2) = geo::geo_to_radar(&b.orbit, geo::to_ecef(p), t).unwrap();
    let (l2, s2) = geo::radar_to_pixel(b, t2, r2);
    [l2 - line, s2 - sample, r2 - r]
}

struct Truth {
    step: usize,
    nodes: Vec<[f64; 3]>,
    side: usize,
}

impl Truth {
    fn at(&self, line: f64, sample: f64) -> [f64; 3] {
        let (y, x) = (
            line / self.step as f64 + 2.0,
            sample / self.step as f64 + 2.0,
        );
        let (j, i) = (
            (y as usize).min(self.side - 2),
            (x as usize).min(self.side - 2),
        );
        let (fy, fx) = (y - j as f64, x - i as f64);
        std::array::from_fn(|k| {
            let v = |j: usize, i: usize| self.nodes[j * self.side + i][k];
            (v(j, i) * (1.0 - fx) + v(j, i + 1) * fx) * (1.0 - fy)
                + (v(j + 1, i) * (1.0 - fx) + v(j + 1, i + 1) * fx) * fy
        })
    }
}

struct Pair {
    reference: Slc,
    secondary: Slc,
    dem: Dem,
}

/// `shift_error` moves the secondary by a sub-pixel the orbits do not know of.
fn pair(shift_error: (f64, f64)) -> Pair {
    let dem = dem();
    let a = geometry(7_071_000.0, LON);
    let mut b = geometry(7_071_080.0, LON + 0.000_8);
    // Start the secondary a few pixels away, as two real passes do.
    b.first_line_time += 2.3 * LINE_INTERVAL;
    b.near_range -= 3.6 * SPACING;
    let step = 4;
    let side = N / step + 5;
    let at = |k: usize| (k as f64 - 2.0) * step as f64;
    let nodes = (0..side * side)
        .map(|k| truth(&a, &b, &dem, at(k / side), at(k % side)))
        .collect();
    let truth = Truth { step, nodes, side };

    let empty = |g: &RadarGeometry| Slc {
        samples: Raster::new(N, N),
        geometry: g.clone(),
        tops: Some(burst(g)),
    };
    let (mut reference, mut secondary) = (empty(&a), empty(&b));
    secondary.tops.as_mut().unwrap().mid_time += 0.001;
    let scatterers = speckle();
    let (ramp_a, ramp_b) = (
        Ramp::new(&reference).unwrap(),
        Ramp::new(&secondary).unwrap(),
    );
    let phasor = |p: f64| (p.cos(), p.sin());
    let mut image_a = vec![Complex32::default(); N * N];
    for (k, out) in image_a.iter_mut().enumerate() {
        let (l, s) = (k / N, k % N);
        let (c, d) = phasor(ramp_a.phase(ramp_a.column(s as f64), l as f64));
        let v = scatterers[k];
        *out = Complex32::new(
            (f64::from(v.re) * c - f64::from(v.im) * d) as f32,
            (f64::from(v.re) * d + f64::from(v.im) * c) as f32,
        );
    }

    let sinc = |x: f64| {
        if x == 0.0 {
            1.0
        } else {
            (PI * x).sin() / (PI * x)
        }
    };
    let taps = 16isize;
    let kernel = |x: f64| sinc(x) * (0.5 + 0.5 * (PI * x / taps as f64).cos());
    let mut image_b = vec![Complex32::default(); N * N];
    for (k, out) in image_b.iter_mut().enumerate() {
        let (l2, s2) = ((k / N) as f64, (k % N) as f64);
        // The reference position that lands on this secondary pixel.
        let (mut l, mut s) = (l2, s2);
        for _ in 0..4 {
            let t = truth.at(l, s);
            (l, s) = (l2 - t[0] - shift_error.0, s2 - t[1] - shift_error.1);
        }
        let (l0, s0) = (l.floor() as isize, s.floor() as isize);
        let (mut re, mut im) = (0.0, 0.0);
        for j in l0 - taps + 1..=l0 + taps {
            for i in s0 - taps + 1..=s0 + taps {
                let w = kernel(l - j as f64) * kernel(s - i as f64);
                let v = scatterers
                    [j.rem_euclid(N as isize) as usize * N + i.rem_euclid(N as isize) as usize];
                let (jf, i_f) = (j as f64, i as f64);
                let t = truth.at(jf, i_f);
                let range_difference = t[2] - displacement(jf, i_f);
                let ramp_at_a = ramp_a.phase(ramp_a.column(i_f), jf);
                let s_b = i_f + t[1] + shift_error.1;
                let ramp_at_b = ramp_b.phase(ramp_b.column(s_b), jf + t[0] + shift_error.0);
                let (c, d) =
                    phasor(ramp_at_a - ramp_at_b - 4.0 * PI * range_difference / WAVELENGTH);
                re += w * (f64::from(v.re) * c - f64::from(v.im) * d);
                im += w * (f64::from(v.re) * d + f64::from(v.im) * c);
            }
        }
        let (c, d) = phasor(ramp_b.phase(ramp_b.column(s2), l2));
        *out = Complex32::new((re * c - im * d) as f32, (re * d + im * c) as f32);
    }
    reference.samples.data = image_a;
    secondary.samples.data = image_b;
    Pair {
        reference,
        secondary,
        dem,
    }
}

/// RMS error of the recovered displacement (m) and mean coherence, away from the
/// borders where the resampling kernel leaves the image.
fn score(out: &Interferogram, phase: &Raster<f32>, looks: (usize, usize)) -> (f64, f64) {
    let (mut sum, mut coherence, mut n) = (0.0, 0.0, 0.0);
    for j in 24 / looks.0..(N - 24) / looks.0 {
        for i in 24 / looks.1..(N - 24) / looks.1 {
            let line = (j * looks.0) as f64 + (looks.0 - 1) as f64 / 2.0;
            let sample = (i * looks.1) as f64 + (looks.1 - 1) as f64 / 2.0;
            let k = j * phase.width + i;
            let expected = -4.0 * PI * displacement(line, sample) / WAVELENGTH;
            let e = f64::from(phase.data[k]) - expected;
            let e = e.sin().atan2(e.cos()) * WAVELENGTH / (4.0 * PI);
            sum += e * e;
            coherence += f64::from(out.coherence.data[k]);
            n += 1.0;
        }
    }
    ((sum / n).sqrt(), coherence / n)
}

#[test]
fn geometry_round_trips() {
    let g = geometry(7_071_000.0, LON);
    let dem = dem();
    for (line, sample) in [(0.0, 0.0), (128.0, 17.0), (255.0, 255.0)] {
        let (t, r) = geo::pixel_to_radar(&g, line, sample);
        let p = geo::radar_to_geo(&g.orbit, t, r, |a, b| geo::dem_height(&dem, a, b)).unwrap();
        assert!((p.height - hill(p.lat, p.lon)).abs() < 0.2, "{p:?}");
        assert!(p.lon < -71.0, "a southbound right-looking radar sees west");
        let (t2, r2) = geo::geo_to_radar(&g.orbit, geo::to_ecef(p), 0.0).unwrap();
        assert!((t2 - t).abs() < 1e-8 && (r2 - r).abs() < 1e-4);
        let back = geo::to_geodetic(geo::to_ecef(p));
        assert!((back.lat - p.lat).abs() < 1e-10 && (back.height - p.height).abs() < 1e-6);
    }
}

#[test]
fn zero_doppler_converges_with_times_from_a_distant_epoch() {
    // Real orbits count seconds from an epoch years back, where an `f64` time
    // only resolves about 0.1 µs.
    const EPOCH: f64 = 8.0e8;
    let mut g = geometry(7_071_000.0, LON);
    let dem = dem();
    let (t, r) = geo::pixel_to_radar(&g, 128.0, 17.0);
    let p = geo::radar_to_geo(&g.orbit, t, r, |a, b| geo::dem_height(&dem, a, b)).unwrap();
    for state in &mut g.orbit {
        state.time += EPOCH;
    }
    let (t2, r2) = geo::geo_to_radar(&g.orbit, geo::to_ecef(p), EPOCH).unwrap();
    assert!((t2 - EPOCH - t).abs() < 1e-5 && (r2 - r).abs() < 1e-4);
}

#[test]
fn recovers_a_known_displacement() {
    let p = pair((0.0, 0.0));
    let map = GeometryMap::new(&p.reference, &p.secondary, &p.dem, 4, 8);
    let secondary = resample_secondary(&p.reference, &p.secondary, &map, (0.0, 0.0));
    let looks = (2, 8);
    let out = interferogram(&p.reference, &secondary, &map, looks);
    let (rms, coherence) = score(&out, &out.phase, looks);
    println!("rms {:.3} mm, coherence {coherence:.4}", rms * 1e3);
    assert!(rms < 0.6e-3, "{rms}");
    assert!(coherence > 0.95, "{coherence}");
}

#[test]
fn measures_a_coregistration_error_and_corrects_it() {
    let error = (0.31, -0.42);
    let p = pair(error);
    let map = GeometryMap::new(&p.reference, &p.secondary, &p.dem, 4, 8);
    let first = resample_secondary(&p.reference, &p.secondary, &map, (0.0, 0.0));
    let shift = amplitude_shift(&p.reference, &first).unwrap();
    println!("shift {shift:?}");
    assert!(
        (shift.0 - error.0).abs() < 0.05 && (shift.1 - error.1).abs() < 0.05,
        "{shift:?}"
    );
    let looks = (2, 8);
    let coherence_of = |shift| {
        let secondary = resample_secondary(&p.reference, &p.secondary, &map, shift);
        let out = interferogram(&p.reference, &secondary, &map, looks);
        score(&out, &out.phase, looks).1
    };
    let (before, after) = (coherence_of((0.0, 0.0)), coherence_of(shift));
    assert!(after > 0.95 && after > before + 0.1, "{before} -> {after}");
}

#[test]
fn geocoded_output_is_north_up_and_in_place() {
    let p = pair((0.0, 0.0));
    let map = GeometryMap::new(&p.reference, &p.secondary, &p.dem, 4, 8);
    let secondary = resample_secondary(&p.reference, &p.secondary, &map, (0.0, 0.0));
    let out = interferogram(&p.reference, &secondary, &map, (2, 8));
    let grid = geocode(&out, 30.0).unwrap();
    let [west, south, east, north] = grid.bounds;
    let (w, h) = (grid.height.width, grid.height.height);
    let mut seen = 0;
    for j in 0..h {
        for i in 0..w {
            let v = grid.height.data[j * w + i];
            if v.is_finite() {
                let lat = north - (j as f64 + 0.5) * (north - south) / h as f64;
                let lon = west + (i as f64 + 0.5) * (east - west) / w as f64;
                // The slope facing the radar is foreshortened: one multilooked column
                // spans over 100 m of ground there, and the chord misses by metres.
                assert!(
                    (f64::from(v) - hill(lat, lon)).abs() < 8.0,
                    "{v} at {lat} {lon}"
                );
                seen += 1;
            }
        }
    }
    assert!(seen > w * h / 2, "{seen} of {}", w * h);
    // Seen from the east by a southbound right-looking radar.
    let g = &p.reference.geometry;
    let los = line_of_sight(
        g,
        Geodetic {
            lat: -31.5,
            lon: -71.3,
            height: 1000.0,
        },
    )
    .unwrap();
    assert!(
        los[0] > 0.4 && los[1].abs() < 0.1 && los[2] > 0.7,
        "{los:?}"
    );
    assert!((los.iter().map(|v| v * v).sum::<f64>() - 1.0).abs() < 1e-9);
}

#[test]
fn samples_missing_from_either_image_do_not_lower_the_coherence() {
    let mut p = pair((0.0, 0.0));
    let map = GeometryMap::new(&p.reference, &p.secondary, &p.dem, 4, 8);
    let secondary = resample_secondary(&p.reference, &p.secondary, &map, (0.0, 0.0));
    // An invalid strip that ends in the middle of a block of 8 columns.
    for line in 0..N {
        for sample in 0..100 {
            p.reference.samples.data[line * N + sample] = Complex32::default();
        }
    }
    let out = interferogram(&p.reference, &secondary, &map, (2, 8));
    for j in 12..116 {
        let k = j * out.coherence.width + 100 / 8;
        assert!(out.coherence.data[k] > 0.9, "{}", out.coherence.data[k]);
    }
}
