//! Goldstein–Werner adaptive phase filter (Geophys. Res. Lett. 25, 1998).

use crate::fft::Fft;
use crate::par;
use suelovivo_types::{Complex32, Raster};

const PATCH: usize = 32;
const STEP: usize = 8;
const BAND: usize = 32;

/// Filters a wrapped phase. `alpha` from 0 (no change) to 1 (strong). NaN
/// pixels stay NaN.
pub fn goldstein(phase: &Raster<f32>, alpha: f32) -> Raster<f32> {
    let (width, height) = (phase.width, phase.height);
    let unit: Vec<Complex32> = phase
        .data
        .iter()
        .map(|&p| {
            if p.is_finite() {
                Complex32::new(libm::cosf(p), libm::sinf(p))
            } else {
                Complex32::default()
            }
        })
        .collect();
    let fft = Fft::new(PATCH);
    // Patch origins start before the image so that every pixel is covered by
    // the same number of patches.
    let origins = |n: usize| {
        (0..(n + PATCH - STEP).div_ceil(STEP))
            .map(|k| (k * STEP) as isize - (PATCH - STEP) as isize)
    };
    let columns: Vec<isize> = origins(width).collect();
    let rows: Vec<isize> = origins(height).collect();
    let taper = |k: usize| 1.0 - ((k as f32 + 0.5) / PATCH as f32 * 2.0 - 1.0).abs();
    let mut sum = vec![Complex32::default(); width * height];
    // A band of patch rows at a time: keeping every patch would take some
    // 130 bytes per pixel.
    for band_rows in rows.chunks(BAND) {
        let mut patches = vec![Vec::new(); columns.len() * band_rows.len()];
        par::rows(&mut patches, columns.len(), |j, out| {
            for (i, out) in out.iter_mut().enumerate() {
                let mut z = vec![Complex32::default(); PATCH * PATCH];
                for y in 0..PATCH {
                    for x in 0..PATCH {
                        let (py, px) = (band_rows[j] + y as isize, columns[i] + x as isize);
                        if py >= 0 && px >= 0 && (py as usize) < height && (px as usize) < width {
                            z[y * PATCH + x] = unit[py as usize * width + px as usize];
                        }
                    }
                }
                fft.square(&mut z, false);
                let magnitude: Vec<f32> = z.iter().map(|v| libm::hypotf(v.re, v.im)).collect();
                let smooth: Vec<f32> = (0..PATCH * PATCH)
                    .map(|k| {
                        let (y, x) = (k / PATCH, k % PATCH);
                        let mut sum = 0.0;
                        for dy in [PATCH - 1, 0, 1] {
                            for dx in [PATCH - 1, 0, 1] {
                                sum += magnitude[(y + dy) % PATCH * PATCH + (x + dx) % PATCH];
                            }
                        }
                        sum / 9.0
                    })
                    .collect();
                let peak = smooth.iter().copied().fold(f32::MIN_POSITIVE, f32::max);
                for (v, s) in z.iter_mut().zip(smooth) {
                    let gain = libm::powf(s / peak, alpha);
                    v.re *= gain;
                    v.im *= gain;
                }
                fft.square(&mut z, true);
                *out = z;
            }
        });
        for (j, &top) in band_rows.iter().enumerate() {
            for (i, &left) in columns.iter().enumerate() {
                let z = &patches[j * columns.len() + i];
                for y in 0..PATCH {
                    for x in 0..PATCH {
                        let (py, px) = (top + y as isize, left + x as isize);
                        if py >= 0 && px >= 0 && (py as usize) < height && (px as usize) < width {
                            let w = taper(x) * taper(y);
                            let out = &mut sum[py as usize * width + px as usize];
                            out.re += w * z[y * PATCH + x].re;
                            out.im += w * z[y * PATCH + x].im;
                        }
                    }
                }
            }
        }
    }
    Raster {
        width,
        height,
        data: sum
            .iter()
            .zip(&phase.data)
            .map(|(v, p)| {
                if p.is_finite() {
                    libm::atan2f(v.im, v.re)
                } else {
                    f32::NAN
                }
            })
            .collect(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rms_error(a: &Raster<f32>, truth: &[f32]) -> f32 {
        let sum: f32 = a
            .data
            .iter()
            .zip(truth)
            .map(|(a, t)| libm::atan2f(libm::sinf(a - t), libm::cosf(a - t)).powi(2))
            .sum();
        (sum / truth.len() as f32).sqrt()
    }

    #[test]
    fn reduces_noise_on_a_fringe_pattern_and_alpha_zero_changes_nothing() {
        let n = 96;
        let wrap = |p: f32| libm::atan2f(libm::sinf(p), libm::cosf(p));
        let truth: Vec<f32> = (0..n * n)
            .map(|k| wrap(0.35 * (k % n) as f32 + 0.2 * (k / n) as f32))
            .collect();
        let mut state = 7u32;
        let noisy = Raster {
            width: n,
            height: n,
            data: truth
                .iter()
                .map(|t| {
                    state = state.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
                    wrap(t + ((state >> 8) as f32 / 16_777_216.0 - 0.5) * 3.0)
                })
                .collect(),
        };
        let before = rms_error(&noisy, &truth);
        let after = rms_error(&goldstein(&noisy, 0.8), &truth);
        assert!(after < 0.4 * before, "{before} -> {after}");
        assert!(rms_error(&goldstein(&noisy, 0.0), &noisy.data) < 1e-3);
    }
}
