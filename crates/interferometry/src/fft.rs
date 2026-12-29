//! Power-of-two FFT (Stockham autosort).
//!
//! Real and imaginary parts are kept apart and several transforms advance
//! together, one per lane, so that the compiler vectorises the butterflies at
//! every stage with no `unsafe` and no target-specific code. Each lane performs
//! the same operations as a lone transform: the results match to the bit.

use std::f64::consts::PI;
use suelovivo_types::Complex32;

/// Rows or columns of a square transformed together.
const LANES: usize = 8;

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
        let mut work = Work::<1>::new(self.n);
        work.load(|j, _| data[j]);
        self.stages(&mut work, direction);
        for (j, v) in data.iter_mut().enumerate() {
            *v = work.get(j, 0);
        }
    }

    /// Unscaled transform of every lane of `work`.
    fn stages<const L: usize>(&self, work: &mut Work<L>, direction: f32) {
        let half = self.n / 2;
        let mut stride = 1;
        while stride < self.n {
            let groups = half / stride;
            for p in 0..groups {
                let wr = self.cos[p * stride];
                let wi = direction * self.sin[p * stride];
                let (ar, br) = (
                    &work.re[stride * p..][..stride],
                    &work.re[stride * (p + groups)..][..stride],
                );
                let (ai, bi) = (
                    &work.im[stride * p..][..stride],
                    &work.im[stride * (p + groups)..][..stride],
                );
                let (sum_r, dif_r) =
                    work.out_re[2 * stride * p..][..2 * stride].split_at_mut(stride);
                let (sum_i, dif_i) =
                    work.out_im[2 * stride * p..][..2 * stride].split_at_mut(stride);
                for q in 0..stride {
                    for l in 0..L {
                        let (dr, di) = (ar[q][l] - br[q][l], ai[q][l] - bi[q][l]);
                        sum_r[q][l] = ar[q][l] + br[q][l];
                        sum_i[q][l] = ai[q][l] + bi[q][l];
                        dif_r[q][l] = dr * wr - di * wi;
                        dif_i[q][l] = dr * wi + di * wr;
                    }
                }
            }
            std::mem::swap(&mut work.re, &mut work.out_re);
            std::mem::swap(&mut work.im, &mut work.out_im);
            stride *= 2;
        }
    }

    /// Transforms an `n × n` row-major square in both directions.
    pub fn square(&self, data: &mut [Complex32], inverse: bool) {
        assert_eq!(data.len(), self.n * self.n);
        if self.n < LANES {
            self.passes::<1>(data, inverse);
        } else {
            self.passes::<LANES>(data, inverse);
        }
    }

    /// Every row, then every column, `L` at a time.
    fn passes<const L: usize>(&self, data: &mut [Complex32], inverse: bool) {
        let n = self.n;
        let direction = if inverse { -1.0 } else { 1.0 };
        let scale = if inverse { 1.0 / n as f32 } else { 1.0 };
        let mut work = Work::<L>::new(n);
        // Element `j` of line `i` is at `i * line + j * step`.
        for (line, step) in [(n, 1), (1, n)] {
            for first in (0..n).step_by(L) {
                work.load(|j, l| data[(first + l) * line + j * step]);
                self.stages(&mut work, direction);
                for j in 0..n {
                    for l in 0..L {
                        let v = work.get(j, l);
                        data[(first + l) * line + j * step] =
                            Complex32::new(v.re * scale, v.im * scale);
                    }
                }
            }
        }
    }
}

/// `L` signals of one length, interleaved, and room for the other half of each
/// stage.
struct Work<const L: usize> {
    re: Vec<[f32; L]>,
    im: Vec<[f32; L]>,
    out_re: Vec<[f32; L]>,
    out_im: Vec<[f32; L]>,
}

impl<const L: usize> Work<L> {
    fn new(n: usize) -> Self {
        let zeros = || vec![[0.0; L]; n];
        Self {
            re: zeros(),
            im: zeros(),
            out_re: zeros(),
            out_im: zeros(),
        }
    }

    /// Fills element `j` of lane `l` with `value(j, l)`.
    fn load(&mut self, value: impl Fn(usize, usize) -> Complex32) {
        for (j, (re, im)) in self.re.iter_mut().zip(&mut self.im).enumerate() {
            for l in 0..L {
                let v = value(j, l);
                (re[l], im[l]) = (v.re, v.im);
            }
        }
    }

    fn get(&self, j: usize, l: usize) -> Complex32 {
        Complex32::new(self.re[j][l], self.im[j][l])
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
    fn lanes_give_the_bits_of_lone_transforms() {
        for n in [4, 8, 32, 64] {
            let x = signal(n * n);
            let fft = Fft::new(n);
            for inverse in [false, true] {
                let mut together = x.clone();
                fft.square(&mut together, inverse);
                let mut alone = x.clone();
                let one = |line: &mut [Complex32]| {
                    if inverse {
                        fft.inverse(line);
                    } else {
                        fft.forward(line);
                    }
                };
                alone.chunks_mut(n).for_each(one);
                for i in 0..n {
                    let mut column: Vec<_> = (0..n).map(|j| alone[j * n + i]).collect();
                    one(&mut column);
                    for (j, v) in column.into_iter().enumerate() {
                        alone[j * n + i] = v;
                    }
                }
                let bits = |v: &[Complex32]| -> Vec<(u32, u32)> {
                    v.iter().map(|c| (c.re.to_bits(), c.im.to_bits())).collect()
                };
                assert_eq!(bits(&together), bits(&alone), "n={n} inverse={inverse}");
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
