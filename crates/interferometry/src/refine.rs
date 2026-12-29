//! Corrections to the geometric coregistration measured from the images.

use crate::coregister::rotate;
use crate::fft::Fft;
use crate::par;
use crate::tops::Ramp;
use std::f64::consts::PI;
use suelovivo_types::{Complex32, Raster, Slc};

const WINDOW: usize = 64;
/// The median of this many windows is already far finer than one of them;
/// measuring every window of a large image only costs time.
const MOST_WINDOWS: usize = 400;

/// (line, sample) correction to add to the shift given to
/// [`crate::resample_secondary`], from amplitude cross-correlation of windows
/// across the image. `None` if no window has a clear peak.
pub fn amplitude_shift(reference: &Slc, secondary: &Raster<Complex32>) -> Option<(f64, f64)> {
    let ramp = Ramp::new(reference);
    let (small, big) = (Fft::new(WINDOW), Fft::new(2 * WINDOW));
    let n = 2 * WINDOW;
    // Amplitude has twice the bandwidth of the signal, so the window is
    // oversampled by two, at baseband, before taking it.
    let window = |image: &Raster<Complex32>, top: usize, left: usize| {
        let mut z: Vec<Complex32> = (0..WINDOW * WINDOW)
            .map(|k| {
                let (line, sample) = (top + k / WINDOW, left + k % WINDOW);
                let v = image.row(line)[sample];
                match &ramp {
                    Some(r) => rotate(v, -r.phase(r.column(sample as f64), line as f64)),
                    None => v,
                }
            })
            .collect();
        small.square(&mut z, false);
        let mut wide = vec![Complex32::default(); n * n];
        let place = |k: usize| if k < WINDOW / 2 { k } else { k + WINDOW };
        for (k, v) in z.into_iter().enumerate() {
            wide[place(k / WINDOW) * n + place(k % WINDOW)] = v;
        }
        big.square(&mut wide, true);
        for v in &mut wide {
            *v = Complex32::new(libm::hypotf(v.re, v.im), 0.0);
        }
        let mean = wide.iter().map(|v| v.re).sum::<f32>() / wide.len() as f32;
        for v in &mut wide {
            v.re -= mean;
        }
        big.square(&mut wide, false);
        wide
    };
    let mut corners = Vec::new();
    for top in (0..=reference.samples.height.checked_sub(WINDOW)?).step_by(WINDOW) {
        for left in (0..=reference.samples.width.checked_sub(WINDOW)?).step_by(WINDOW) {
            corners.push((top, left));
        }
    }
    if corners.len() > MOST_WINDOWS {
        // Spread evenly over the whole image.
        corners = (0..MOST_WINDOWS)
            .map(|k| corners[k * corners.len() / MOST_WINDOWS])
            .collect();
    }
    // The offset one window measures, if it has a clear peak.
    let measure = |top: usize, left: usize| {
        let a = window(&reference.samples, top, left);
        let b = window(secondary, top, left);
        let mut c: Vec<Complex32> = a
            .iter()
            .zip(&b)
            .map(|(a, b)| Complex32::new(a.re * b.re + a.im * b.im, a.re * b.im - a.im * b.re))
            .collect();
        let energy = |z: &[Complex32]| z.iter().map(|v| v.re * v.re + v.im * v.im).sum::<f32>();
        let norm = (energy(&a) * energy(&b)).sqrt() / (n * n) as f32;
        big.square(&mut c, true);
        let best = (0..c.len()).max_by(|&i, &j| c[i].re.total_cmp(&c[j].re))?;
        if c[best].re.partial_cmp(&(0.2 * norm)) != Some(std::cmp::Ordering::Greater) {
            return None;
        }
        let (y, x) = (best / n, best % n);
        let at = |y: usize, x: usize| f64::from(c[(y % n) * n + x % n].re);
        let peak = |low: f64, mid: f64, high: f64| {
            let curve = low - 2.0 * mid + high;
            if curve < 0.0 {
                0.5 * (low - high) / curve
            } else {
                0.0
            }
        };
        let signed = |v: usize| {
            if v < n / 2 {
                v as f64
            } else {
                v as f64 - n as f64
            }
        };
        Some((
            (signed(y) + peak(at(y + n - 1, x), at(y, x), at(y + 1, x))) / 2.0,
            (signed(x) + peak(at(y, x + n - 1), at(y, x), at(y, x + 1))) / 2.0,
        ))
    };
    let mut found = vec![None; corners.len()];
    par::rows(&mut found, 1, |k, one| {
        one[0] = measure(corners[k].0, corners[k].1);
    });
    let (lines, samples): (Vec<f64>, Vec<f64>) = found.into_iter().flatten().unzip();
    Some((median(lines)?, median(samples)?))
}

fn median(mut v: Vec<f64>) -> Option<f64> {
    v.sort_by(f64::total_cmp);
    let n = v.len();
    (n > 0).then(|| (v[(n - 1) / 2] + v[n / 2]) / 2.0)
}

/// One side of a burst overlap: the reference burst and the secondary already
/// resampled onto it.
pub struct Look<'a> {
    pub reference: &'a Slc,
    pub secondary: &'a Raster<Complex32>,
    /// Row of this burst that images the first row of the overlap.
    pub first_line: usize,
}

/// What the overlap says about the azimuth alignment.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Diversity {
    /// Correction in lines to add to the azimuth shift used to resample both
    /// secondaries.
    pub lines: f64,
    /// How well the pixels agree on it, 0 to 1. Near zero the overlap has
    /// decorrelated and the correction is noise.
    pub agreement: f64,
}

/// Hz; Sentinel-1 IW bursts are kilohertz apart where they overlap.
const MIN_SEPARATION: f64 = 100.0;

/// Enhanced spectral diversity over the overlap of two consecutive bursts.
/// `None` if either burst is not TOPS or has fewer rows than asked for, or if
/// the two looks are not at different Doppler frequencies.
/// The correction is unambiguous only for errors below half a cycle of the
/// Doppler separation (a few hundredths of a line for Sentinel-1 IW).
pub fn spectral_diversity(early: &Look, late: &Look, lines: usize) -> Option<Diversity> {
    let rows = |look: &Look| look.reference.samples.height.min(look.secondary.height);
    if early.first_line + lines > rows(early) || late.first_line + lines > rows(late) {
        return None;
    }
    let ramps = (Ramp::new(early.reference)?, Ramp::new(late.reference)?);
    let width = early
        .reference
        .samples
        .width
        .min(late.reference.samples.width)
        .min(early.secondary.width)
        .min(late.secondary.width);
    let product = |look: &Look, line: usize, sample: usize| {
        let a = look.reference.samples.row(look.first_line + line)[sample];
        let b = look.secondary.row(look.first_line + line)[sample];
        (
            f64::from(a.re * b.re + a.im * b.im),
            f64::from(a.im * b.re - a.re * b.im),
        )
    };
    let (mut re, mut im, mut weight, mut separation) = (0.0, 0.0, 0.0, 0.0);
    for sample in 0..width {
        let columns = (ramps.0.column(sample as f64), ramps.1.column(sample as f64));
        for line in 0..lines {
            let (a, b) = (product(early, line, sample), product(late, line, sample));
            let (r, i) = (a.0 * b.0 + a.1 * b.1, a.1 * b.0 - a.0 * b.1);
            let w = libm::hypot(r, i);
            re += r;
            im += i;
            weight += w;
            separation += w
                * (ramps
                    .0
                    .frequency(columns.0, (early.first_line + line) as f64)
                    - ramps
                        .1
                        .frequency(columns.1, (late.first_line + line) as f64));
        }
    }
    // Two looks at nearly one Doppler frequency cannot tell a timing error.
    let separation = separation / weight;
    (weight > 0.0 && separation.abs() >= MIN_SEPARATION).then(|| Diversity {
        lines: libm::atan2(im, re)
            / (2.0 * PI * separation * early.reference.geometry.line_interval),
        agreement: libm::hypot(re, im) / weight,
    })
}
