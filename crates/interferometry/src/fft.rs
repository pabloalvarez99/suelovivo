//! Power-of-two FFT (Stockham autosort, split real/imaginary so that the
//! compiler vectorises the butterflies).

use std::f64::consts::PI;
use suelovivo_types::Complex32;

/// A plan for transforms of one length.
pub struct Fft {
    n: usize,
    cos: Vec<f32>,
    sin: Vec<f32>,
}

impl Fft {
    /// # Panics
    /// If `n` is not a power of two.
    pub fn new(n: usize) -> Self {
        assert!(n.is_power_of_two(), "FFT length must be a power of two");
        let angle = |k: usize| -2.0 * PI * k as f64 / n as f64;
        Self {
            n,
            cos: (0..n / 2).map(|k| libm::cos(angle(k)) as f32).collect(),
            sin: (0..n / 2).map(|k| libm::sin(angle(k)) as f32).collect(),
        }
    }

    /// `X[k] = sum x[j] exp(-2πi jk/n)`.
    pub fn forward(&self, data: &mut [Complex32]) {
        self.run(data, 1.0);
    }

    /// Inverse of [`Fft::forward`], including the `1/n` factor.
    pub fn inverse(&self, data: &mut [Complex32]) {
        self.run(data, -1.0);
        let scale = 1.0 / self.n as f32;
        for v in data {
            v.re *= scale;
            v.im *= scale;
        }
    }

    fn run(&self, data: &mut [Complex32], direction: f32) {
        assert_eq!(data.len(), self.n);
        let mut re: Vec<f32> = data.iter().map(|v| v.re).collect();
        let mut im: Vec<f32> = data.iter().map(|v| v.im).collect();
        let mut out_re = vec![0.0; self.n];
        let mut out_im = vec![0.0; self.n];
        let half = self.n / 2;
        let mut stride = 1;
        while stride < self.n {
            let groups = half / stride;
            for p in 0..groups {
                let wr = self.cos[p * stride];
                let wi = direction * self.sin[p * stride];
                let (ar, br) = (
                    &re[stride * p..][..stride],
                    &re[stride * (p + groups)..][..stride],
                );
                let (ai, bi) = (
                    &im[stride * p..][..stride],
                    &im[stride * (p + groups)..][..stride],
                );
                let (sum_r, dif_r) = out_re[2 * stride * p..][..2 * stride].split_at_mut(stride);
                let (sum_i, dif_i) = out_im[2 * stride * p..][..2 * stride].split_at_mut(stride);
                for q in 0..stride {
                    let (dr, di) = (ar[q] - br[q], ai[q] - bi[q]);
                    sum_r[q] = ar[q] + br[q];
                    sum_i[q] = ai[q] + bi[q];
                    dif_r[q] = dr * wr - di * wi;
                    dif_i[q] = dr * wi + di * wr;
                }
            }
            std::mem::swap(&mut re, &mut out_re);
            std::mem::swap(&mut im, &mut out_im);
            stride *= 2;
        }
        for (v, (r, i)) in data.iter_mut().zip(re.into_iter().zip(im)) {
            *v = Complex32::new(r, i);
        }
    }

    /// Transforms an `n × n` row-major square in both directions.
    pub fn square(&self, data: &mut [Complex32], inverse: bool) {
        let n = self.n;
        assert_eq!(data.len(), n * n);
        for _ in 0..2 {
            for row in data.chunks_mut(n) {
                if inverse {
                    self.inverse(row);
                } else {
                    self.forward(row);
                }
            }
            for i in 0..n {
                for j in i + 1..n {
                    data.swap(i * n + j, j * n + i);
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn signal(n: usize) -> Vec<Complex32> {
        (0..n)
            .map(|i| {
                Complex32::new(
                    ((i * 37 % 101) as f32) / 101.0 - 0.5,
                    ((i * 53 % 97) as f32) / 97.0,
                )
            })
            .collect()
    }

    #[test]
    fn matches_the_direct_transform() {
        for n in [1, 2, 4, 8, 64, 256] {
            let x = signal(n);
            let mut fast = x.clone();
            Fft::new(n).forward(&mut fast);
            for (k, got) in fast.iter().enumerate() {
                let (mut re, mut im) = (0.0f64, 0.0f64);
                for (j, v) in x.iter().enumerate() {
                    let a = -2.0 * PI * (j * k % n) as f64 / n as f64;
                    re += f64::from(v.re) * a.cos() - f64::from(v.im) * a.sin();
                    im += f64::from(v.re) * a.sin() + f64::from(v.im) * a.cos();
                }
                assert!((f64::from(got.re) - re).abs() < 2e-4, "n={n} k={k}");
                assert!((f64::from(got.im) - im).abs() < 2e-4, "n={n} k={k}");
            }
        }
    }

    #[test]
    fn square_round_trip() {
        let x = signal(32 * 32);
        let fft = Fft::new(32);
        let mut y = x.clone();
        fft.square(&mut y, false);
        fft.square(&mut y, true);
        for (a, b) in x.iter().zip(&y) {
            assert!((a.re - b.re).abs() < 1e-5 && (a.im - b.im).abs() < 1e-5);
        }
    }
}
