//! Band-limited interpolation of complex images.

use std::f64::consts::PI;
use suelovivo_types::{Complex32, Raster};

const TAPS: usize = 12;
const STEPS: usize = 2048;

/// Windowed-sinc weights tabulated by sub-pixel position.
pub struct Sinc {
    table: Vec<[f32; TAPS]>,
}

impl Default for Sinc {
    fn default() -> Self {
        Self::new()
    }
}

fn bessel_i0(x: f64) -> f64 {
    let (mut sum, mut term) = (1.0, 1.0);
    for k in 1..30 {
        term *= (x / (2.0 * f64::from(k))) * (x / (2.0 * f64::from(k)));
        sum += term;
    }
    sum
}

impl Sinc {
    pub fn new() -> Self {
        let beta = 4.0;
        let table = (0..=STEPS)
            .map(|s| {
                let frac = s as f64 / STEPS as f64;
                let mut w = [0.0f64; TAPS];
                for (k, w) in w.iter_mut().enumerate() {
                    let x = frac - (k as f64 - (TAPS / 2 - 1) as f64);
                    let sinc = if x == 0.0 {
                        1.0
                    } else {
                        libm::sin(PI * x) / (PI * x)
                    };
                    let u = (2.0 * x / TAPS as f64).clamp(-1.0, 1.0);
                    *w = sinc * bessel_i0(beta * (1.0 - u * u).sqrt()) / bessel_i0(beta);
                }
                let total: f64 = w.iter().sum();
                w.map(|v| (v / total) as f32)
            })
            .collect();
        Self { table }
    }

    /// Value at a fractional position, `None` if the kernel leaves the image.
    pub fn at(&self, image: &Raster<Complex32>, line: f64, sample: f64) -> Option<Complex32> {
        let back = (TAPS / 2 - 1) as isize;
        let l0 = line.floor() as isize - back;
        let s0 = sample.floor() as isize - back;
        if !(line.is_finite() && sample.is_finite())
            || l0 < 0
            || s0 < 0
            || l0 as usize + TAPS > image.height
            || s0 as usize + TAPS > image.width
        {
            return None;
        }
        let pick = |x: f64| &self.table[((x - x.floor()) * STEPS as f64).round() as usize];
        let (wl, ws) = (pick(line), pick(sample));
        let (mut re, mut im) = (0.0f32, 0.0f32);
        for (i, a) in wl.iter().enumerate() {
            let row = &image.row(l0 as usize + i)[s0 as usize..][..TAPS];
            let (mut r, mut m) = (0.0f32, 0.0f32);
            for (v, b) in row.iter().zip(ws) {
                r += v.re * b;
                m += v.im * b;
            }
            re += r * a;
            im += m * a;
        }
        Some(Complex32::new(re, im))
    }
}
