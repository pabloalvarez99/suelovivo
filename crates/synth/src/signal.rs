//! From scatterers in radar coordinates to a sampled complex image.

use suelovivo_types::{Complex32, Raster, TopsBurst};

use crate::{math::Random, parallel_rows};

/// Half width of the impulse response, samples.
pub const REACH: usize = 8;

/// A sinc of the given bandwidth (fraction of the sampling rate) under a
/// Hamming taper of `REACH` samples.
pub fn response(offset: f64, bandwidth: f64) -> f64 {
    use std::f64::consts::PI;
    let reach = REACH as f64;
    if offset.abs() >= reach {
        return 0.0;
    }
    let x = PI * bandwidth * offset;
    let sinc = if x == 0.0 { 1.0 } else { libm::sin(x) / x };
    sinc * (0.54 + 0.46 * libm::cos(PI * offset / reach))
}

/// Mean power of `response` summed over a unit density of scatterers.
pub fn response_energy(bandwidth: f64) -> f64 {
    const STEPS: i32 = 4096;
    let step = 2.0 * REACH as f64 / f64::from(STEPS);
    (0..STEPS)
        .map(|i| {
            let v = response(-(REACH as f64) + (f64::from(i) + 0.5) * step, bandwidth);
            v * v * step
        })
        .sum()
}

/// One scatterer as one acquisition sees it.
#[derive(Clone, Copy)]
pub struct Target {
    /// Fractional row and column.
    pub line: f64,
    pub sample: f64,
    /// Complex amplitude, already carrying the two-way path phase.
    pub re: f64,
    pub im: f64,
}

/// The TOPS azimuth history of one burst, after ESA COPE-GSEG-EOPG-TN-14-0025.
#[derive(Clone, Copy)]
pub struct Sweep {
    pub tops: TopsBurst,
    /// Rate at which steering moves the Doppler centroid, Hz/s.
    pub steering_doppler_rate: f64,
    /// Two-way time of column 0 and between columns, s.
    pub near_tau: f64,
    pub tau_step: f64,
    pub line_interval: f64,
    /// Row at the middle of the burst.
    pub middle_line: f64,
}

impl Sweep {
    /// Doppler centroid, Hz, of a target at this fractional row and column.
    pub fn doppler(&self, line: f64, sample: f64) -> f64 {
        let tau = self.near_tau + sample * self.tau_step;
        let ka = self.tops.fm_rate.at(tau);
        let ks = self.steering_doppler_rate;
        let kt = ka * ks / (ka - ks);
        let fc = self.tops.doppler_centroid.at(tau);
        let beam_centre =
            |tau: f64| -self.tops.doppler_centroid.at(tau) / self.tops.fm_rate.at(tau);
        let reference = beam_centre(tau) - beam_centre(self.tops.mid_range_time);
        fc + kt * ((line - self.middle_line) * self.line_interval - reference)
    }
}

/// Focused image of `targets`, plus white noise of `noise_power` per pixel.
#[allow(clippy::too_many_arguments)]
pub fn focus(
    targets: &mut [Target],
    width: usize,
    height: usize,
    bandwidth: (f64, f64),
    sweep: Option<Sweep>,
    noise_power: f64,
    noise: (u64, u64),
    threads: usize,
) -> Raster<Complex32> {
    // Sorting fixes the summation order, whatever produced the list.
    targets.sort_by(|a, b| {
        a.line
            .total_cmp(&b.line)
            .then(a.sample.total_cmp(&b.sample))
    });
    let targets = &*targets;
    let mut image = Raster::<Complex32>::new(width, height);
    let reach = REACH as f64;
    parallel_rows(&mut image.data, width, threads, |row, out| {
        let from = targets.partition_point(|t| t.line <= row as f64 - reach);
        let to = targets.partition_point(|t| t.line < row as f64 + reach);
        let mut sum = vec![(0.0f64, 0.0f64); width];
        for t in &targets[from..to] {
            let dl = row as f64 - t.line;
            let mut weight = response(dl, bandwidth.0);
            let (mut re, mut im) = (t.re, t.im);
            if let Some(sweep) = sweep {
                let phase = std::f64::consts::TAU
                    * sweep.doppler(t.line, t.sample)
                    * dl
                    * sweep.line_interval;
                let (s, c) = (libm::sin(phase), libm::cos(phase));
                (re, im) = (re * c - im * s, re * s + im * c);
            }
            (re, im) = (re * weight, im * weight);
            let first = (t.sample - reach).floor() + 1.0;
            for k in 0..2 * REACH {
                let column = first + k as f64;
                if column >= 0.0 && column < width as f64 {
                    weight = response(column - t.sample, bandwidth.1);
                    let p = &mut sum[column as usize];
                    p.0 += re * weight;
                    p.1 += im * weight;
                }
            }
        }
        let sigma = libm::sqrt(noise_power);
        for (column, (pixel, s)) in out.iter_mut().zip(sum).enumerate() {
            let mut r = Random::new(noise.0, noise.1, (row * width + column) as u64);
            let (nr, ni) = r.complex_gaussian();
            *pixel = Complex32::new((s.0 + sigma * nr) as f32, (s.1 + sigma * ni) as f32);
        }
    });
    image
}
