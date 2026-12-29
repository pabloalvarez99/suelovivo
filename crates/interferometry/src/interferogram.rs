//! Flattened, multilooked interferogram and its coherence.

use crate::coregister::{GeometryMap, rotate};
use crate::par;
use std::f64::consts::PI;
use suelovivo_types::{Complex32, Raster, Slc};

/// One multilooked product on the reference grid.
pub struct Interferogram {
    /// Wrapped phase in (−π, π], radians, with the orbit and terrain part
    /// removed. NaN where there is no data.
    pub phase: Raster<f32>,
    /// 0 to 1; NaN where there is no data.
    pub coherence: Raster<f32>,
    /// Centre of each output pixel, degrees.
    pub latitude: Raster<f64>,
    pub longitude: Raster<f64>,
    /// Terrain height above the ellipsoid at each output pixel, m.
    pub height: Raster<f32>,
}

/// `reference · conj(secondary)` averaged over blocks of `looks` (lines,
/// samples). `secondary` must already be on the reference grid.
pub fn interferogram(
    reference: &Slc,
    secondary: &Raster<Complex32>,
    map: &GeometryMap,
    looks: (usize, usize),
) -> Interferogram {
    let width = reference.samples.width / looks.1;
    let height = reference.samples.height / looks.0;
    let wavenumber = 4.0 * PI / reference.geometry.wavelength;
    let mut cells = Raster::<[f64; 4]>::new(width, height);
    par::rows(&mut cells.data, width, |j, row| {
        for (i, cell) in row.iter_mut().enumerate() {
            let (mut re, mut im, mut p1, mut p2) = (0.0f64, 0.0f64, 0.0f64, 0.0f64);
            for line in j * looks.0..(j + 1) * looks.0 {
                for sample in i * looks.1..(i + 1) * looks.1 {
                    let a = reference.samples.row(line)[sample];
                    let b = secondary.row(line)[sample];
                    let node = map.at(line as f64, sample as f64);
                    let missing = |v: Complex32| v.re == 0.0 && v.im == 0.0;
                    if missing(a) || missing(b) || !node.range_difference.is_finite() {
                        continue;
                    }
                    let product =
                        Complex32::new(a.re * b.re + a.im * b.im, a.im * b.re - a.re * b.im);
                    let flat = rotate(product, -wavenumber * node.range_difference);
                    re += f64::from(flat.re);
                    im += f64::from(flat.im);
                    p1 += f64::from(a.re * a.re + a.im * a.im);
                    p2 += f64::from(b.re * b.re + b.im * b.im);
                }
            }
            *cell = [re, im, p1, p2];
        }
    });
    let mut out = Interferogram {
        phase: Raster::new(width, height),
        coherence: Raster::new(width, height),
        latitude: Raster::new(width, height),
        longitude: Raster::new(width, height),
        height: Raster::new(width, height),
    };
    for (k, &[re, im, p1, p2]) in cells.data.iter().enumerate() {
        let (i, j) = (k % width, k / width);
        let node = map.at(
            (j * looks.0) as f64 + (looks.0 - 1) as f64 / 2.0,
            (i * looks.1) as f64 + (looks.1 - 1) as f64 / 2.0,
        );
        out.latitude.data[k] = node.lat;
        out.longitude.data[k] = node.lon;
        out.height.data[k] = node.height as f32;
        let power = (p1 * p2).sqrt();
        (out.phase.data[k], out.coherence.data[k]) = if power > 0.0 {
            (
                libm::atan2(im, re) as f32,
                (libm::hypot(re, im) / power).min(1.0) as f32,
            )
        } else {
            (f32::NAN, f32::NAN)
        };
    }
    out
}
