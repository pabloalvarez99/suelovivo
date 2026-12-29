//! Displacement time series with uncertainty.
//!
//! Small-baseline inversion (Berardino et al., IEEE TGRS 40, 2002) of unwrapped
//! interferograms, made robust to unwrapping errors by reweighting. Input and
//! output are line-of-sight displacement in metres, positive toward the
//! satellite, relative to the first date and to whatever reference area the
//! caller subtracted.

mod correct;
mod linear;

pub use correct::{Fit, Trend, reference_to, remove_trend, scatter_in};
use suelovivo_types::Raster;

/// Days in a Julian year.
const YEAR: f64 = 365.25;
/// Residual beyond which an observation starts to lose weight, m.
const OUTLIER: f64 = 0.002;
/// Residual that no noise explains, m: half a wavelength of C band is 28 mm.
const REJECT: f64 = 0.010;
const REWEIGHTINGS: usize = 20;
/// What the disagreement between interferograms says about the rate, scaled up:
/// it only sees the part of their noise that does not close around the network.
/// Set on simulated histories 1 to 8 of `examples/detect.rs`.
const PAIR_NOISE: f64 = 2.5;

/// An interferogram between two acquisition dates, `second` minus `first`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Pair {
    pub first: usize,
    pub second: usize,
}

/// The acquisitions and the interferograms formed between them.
#[derive(Clone, Debug)]
pub struct Network {
    /// Time of each acquisition in days, increasing.
    pub days: Vec<f64>,
    pub pairs: Vec<Pair>,
}

/// The history of one point.
#[derive(Clone, Debug, PartialEq)]
pub struct PixelSeries {
    /// One value per date, m. NaN for dates no usable interferogram ties to the
    /// first one.
    pub displacement: Vec<f64>,
    /// Dates that have a value, the first one included.
    pub dates: usize,
    /// Least-squares linear rate, m/year. NaN with fewer than three dates:
    /// two make a difference, not a trend.
    pub velocity: f64,
    /// One standard error of the rate, m/year: the scatter of the series about
    /// the line, plus the noise of the individual interferograms, which adds up
    /// along the network and leaves little trace in that scatter. Atmosphere
    /// that is correlated in time, and errors in the reference area, are not in
    /// it. NaN if no interferogram is redundant, since that noise is then
    /// unknown.
    pub velocity_sigma: f64,
    /// Half width of the 95 % interval of the rate, m/year: the standard error
    /// times Student's t for `dates - 2` degrees of freedom, or for the number
    /// of redundant interferograms if that is smaller. This is the figure
    /// to show; with few dates it is far wider than two standard errors.
    ///
    /// NaN, and `velocity` with it, when the margin cannot be known: fewer than
    /// three dates, no redundant interferogram, or a date that only rejected
    /// interferograms tie to the rest.
    ///
    /// **It assumes the whole cycles were resolved.** Cycles wrong by the same
    /// count for a date in every interferogram close every triplet and fit as
    /// motion, with no sign in this margin. See the crate's README.
    pub velocity_ci95: f64,
    /// RMS disagreement between the interferograms and the series, m.
    pub misfit: f64,
}

/// Weight of an observation of the given coherence, proportional to the inverse
/// of its phase variance.
pub fn coherence_weight(coherence: f64) -> f64 {
    let g2 = (coherence * coherence).clamp(0.0, 0.99);
    g2 / (1.0 - g2)
}

impl Network {
    fn check(&self) {
        assert!(
            self.days.windows(2).all(|w| w[0] < w[1]),
            "dates must increase"
        );
        assert!(
            self.pairs
                .iter()
                .all(|p| p.first < p.second && p.second < self.days.len()),
            "a pair goes from an earlier to a later date"
        );
    }

    /// Which dates the given pairs connect to the first one.
    fn tied(&self, pairs: &[usize]) -> Vec<bool> {
        let mut tied = vec![false; self.days.len()];
        if let Some(first) = tied.first_mut() {
            *first = true;
        }
        loop {
            let mut grew = false;
            for &k in pairs {
                let p = self.pairs[k];
                if tied[p.first] != tied[p.second] {
                    (tied[p.first], tied[p.second], grew) = (true, true, true);
                }
            }
            if !grew {
                return tied;
            }
        }
    }

    /// Solves one point. Observations with a non-finite value or a weight that
    /// is not positive are ignored. `None` if nothing is tied to the first date.
    pub fn invert(&self, observations: &[f64], weights: &[f64]) -> Option<PixelSeries> {
        self.check();
        assert_eq!(observations.len(), self.pairs.len());
        assert_eq!(weights.len(), self.pairs.len());
        let usable: Vec<usize> = (0..self.pairs.len())
            .filter(|&k| observations[k].is_finite() && weights[k] > 0.0 && weights[k].is_finite())
            .collect();
        let tied = self.tied(&usable);
        let mut column = vec![None; self.days.len()];
        let mut unknowns = 0;
        for date in 1..self.days.len() {
            if tied[date] {
                column[date] = Some(unknowns);
                unknowns += 1;
            }
        }
        if unknowns == 0 {
            return None;
        }
        let used: Vec<usize> = usable
            .into_iter()
            .filter(|&k| tied[self.pairs[k].first])
            .collect();
        let mut robust: Vec<f64> = used.iter().map(|&k| weights[k]).collect();
        let mut solution = vec![0.0; unknowns];
        let mut residuals = vec![0.0; used.len()];
        for pass in 0..REWEIGHTINGS {
            let mut normal = vec![0.0; unknowns * unknowns];
            let mut right = vec![0.0; unknowns];
            for (&k, &w) in used.iter().zip(&robust) {
                let p = self.pairs[k];
                let ends = [(column[p.first], -1.0), (column[p.second], 1.0)];
                for (i, a) in ends {
                    let Some(i) = i else { continue };
                    right[i] += w * a * observations[k];
                    for (j, b) in ends {
                        let Some(j) = j else { continue };
                        normal[i * unknowns + j] += w * a * b;
                    }
                }
            }
            solution = linear::solve_positive(normal, right)?;
            let at = |date: usize| column[date].map_or(0.0, |i| solution[i]);
            for ((r, w), &k) in residuals.iter_mut().zip(&mut robust).zip(&used) {
                let p = self.pairs[k];
                *r = observations[k] - (at(p.second) - at(p.first));
                // Huber weights first, to find the fit; then what is still far
                // from it is all but removed, so that it stops pulling.
                *w = if pass >= REWEIGHTINGS / 2 && r.abs() > REJECT {
                    weights[k] * 1e-9
                } else {
                    weights[k] * (OUTLIER / r.abs()).min(1.0)
                };
            }
        }
        let displacement: Vec<f64> = (0..self.days.len())
            .map(|date| match column[date] {
                Some(i) => solution[i],
                None if date == 0 => 0.0,
                None => f64::NAN,
            })
            .collect();
        let dates = displacement.iter().filter(|v| v.is_finite()).count();
        let (mut velocity, scatter) = rate(&self.days, &displacement);
        // Noise of the interferograms themselves, from what the network cannot
        // reconcile, carried through the inversion into the rate. Those taken
        // for unwrapping errors are left out.
        let kept: Vec<(usize, f64)> = used
            .iter()
            .zip(&residuals)
            .filter(|(_, r)| r.abs() <= REJECT)
            .map(|(&k, &r)| (k, r))
            .collect();
        let redundant = kept.len().saturating_sub(unknowns);
        // A date held only by rejected pairs could be anywhere: its margin is
        // unknown, and the normal equations below would be singular.
        let connected: Vec<usize> = kept.iter().map(|&(k, _)| k).collect();
        let held = self.tied(&connected) == tied;
        let velocity_sigma = if dates < 3 || redundant == 0 || !held {
            f64::NAN
        } else {
            let mut normal = vec![0.0; unknowns * unknowns];
            let mut chi2 = 0.0;
            for &(k, r) in &kept {
                let p = self.pairs[k];
                let ends = [(column[p.first], -1.0), (column[p.second], 1.0)];
                for (i, a) in ends {
                    let Some(i) = i else { continue };
                    for (j, b) in ends {
                        let Some(j) = j else { continue };
                        normal[i * unknowns + j] += weights[k] * a * b;
                    }
                }
                chi2 += weights[k] * r * r;
            }
            // How the rate depends on each date.
            let years: Vec<f64> = (0..self.days.len())
                .filter(|&d| displacement[d].is_finite())
                .map(|d| self.days[d] / YEAR)
                .collect();
            let mean = years.iter().sum::<f64>() / years.len() as f64;
            let sxx: f64 = years.iter().map(|t| (t - mean).powi(2)).sum();
            // The first date has no unknown: it is zero by definition.
            let slope: Vec<f64> = years[1..].iter().map(|t| (t - mean) / sxx).collect();
            linear::solve_positive(normal, slope.clone()).map_or(f64::NAN, |z| {
                let spread: f64 = slope.iter().zip(&z).map(|(a, b)| a * b).sum();
                (scatter * scatter + PAIR_NOISE * chi2 / redundant as f64 * spread).sqrt()
            })
        };
        let velocity_ci95 = if velocity_sigma.is_nan() {
            // No rate without its margin: it would read as a measurement.
            velocity = f64::NAN;
            f64::NAN
        } else {
            velocity_sigma * student95((dates - 2).min(redundant))
        };
        let misfit = (residuals.iter().map(|r| r * r).sum::<f64>() / used.len() as f64).sqrt();
        Some(PixelSeries {
            displacement,
            dates,
            velocity,
            velocity_sigma,
            velocity_ci95,
            misfit,
        })
    }
}

/// Two-sided 95 % point of Student's t: tabulated up to 10 degrees of freedom,
/// then the Cornish-Fisher expansion of the normal value.
fn student95(freedom: usize) -> f64 {
    const TABLE: [f64; 10] = [
        12.706, 4.303, 3.182, 2.776, 2.571, 2.447, 2.365, 2.306, 2.262, 2.228,
    ];
    if let Some(&t) = TABLE.get(freedom - 1) {
        return t;
    }
    let (z, n) = (1.959_964_f64, freedom as f64);
    let (z3, z5) = (z * z * z, z * z * z * z * z);
    z + (z3 + z) / (4.0 * n) + (5.0 * z5 + 16.0 * z3 + 3.0 * z) / (96.0 * n * n)
}

/// Slope per year and its standard error, over the finite values.
fn rate(days: &[f64], values: &[f64]) -> (f64, f64) {
    let points: Vec<(f64, f64)> = days
        .iter()
        .zip(values)
        .filter(|(_, v)| v.is_finite())
        .map(|(&t, &v)| (t / YEAR, v))
        .collect();
    let n = points.len() as f64;
    let mean_t = points.iter().map(|p| p.0).sum::<f64>() / n;
    let mean_v = points.iter().map(|p| p.1).sum::<f64>() / n;
    let sxx: f64 = points.iter().map(|p| (p.0 - mean_t).powi(2)).sum();
    let slope = points
        .iter()
        .map(|p| (p.0 - mean_t) * (p.1 - mean_v))
        .sum::<f64>()
        / sxx;
    let scatter: f64 = points
        .iter()
        .map(|p| (p.1 - mean_v - slope * (p.0 - mean_t)).powi(2))
        .sum();
    let sigma = if points.len() < 3 {
        f64::NAN
    } else {
        (scatter / (n - 2.0) / sxx).sqrt()
    };
    (slope, sigma)
}

/// Every pixel of a stack.
pub struct Series {
    /// One raster per date, m.
    pub displacement: Vec<Raster<f32>>,
    /// m/year.
    pub velocity: Raster<f32>,
    pub velocity_sigma: Raster<f32>,
    pub velocity_ci95: Raster<f32>,
    /// Dates behind each pixel; 0 where nothing could be solved.
    pub dates: Raster<u32>,
    pub misfit: Raster<f32>,
}

/// `f` of every index, in order, spread over the cores. Each point is solved on
/// its own, so the number of threads cannot change a result.
fn parallel<T: Send>(range: std::ops::Range<usize>, f: &(impl Fn(usize) -> T + Sync)) -> Vec<T> {
    #[cfg(not(target_arch = "wasm32"))]
    {
        let threads = std::thread::available_parallelism().map_or(1, |n| n.get());
        let each = range.len().div_ceil(threads).max(1);
        std::thread::scope(|scope| {
            let parts: Vec<_> = range
                .clone()
                .step_by(each)
                .map(|from| {
                    let to = (from + each).min(range.end);
                    scope.spawn(move || (from..to).map(f).collect::<Vec<_>>())
                })
                .collect();
            parts
                .into_iter()
                .flat_map(|p| p.join().unwrap_or_else(|e| std::panic::resume_unwind(e)))
                .collect()
        })
    }
    #[cfg(target_arch = "wasm32")]
    range.map(f).collect()
}

/// [`Network::invert`] over rasters: one of displacement and one of coherence
/// per pair. NaN where a pixel cannot be solved.
pub fn invert_stack(
    network: &Network,
    observations: &[Raster<f32>],
    coherence: &[Raster<f32>],
) -> Series {
    assert_eq!(observations.len(), network.pairs.len());
    assert_eq!(coherence.len(), network.pairs.len());
    let (width, height) = observations.first().map_or((0, 0), |r| (r.width, r.height));
    assert!(
        observations
            .iter()
            .chain(coherence)
            .all(|r| r.width == width && r.height == height),
        "rasters of one stack share a size"
    );
    let blank = || Raster {
        width,
        height,
        data: vec![f32::NAN; width * height],
    };
    let mut out = Series {
        displacement: network.days.iter().map(|_| blank()).collect(),
        velocity: blank(),
        velocity_sigma: blank(),
        velocity_ci95: blank(),
        dates: Raster::new(width, height),
        misfit: blank(),
    };
    let solve = |k: usize| {
        let values: Vec<f64> = observations.iter().map(|r| f64::from(r.data[k])).collect();
        let weights: Vec<f64> = coherence
            .iter()
            .map(|r| coherence_weight(f64::from(r.data[k])))
            .collect();
        network.invert(&values, &weights)
    };
    // A block at a time, so that the histories waiting to be copied stay small.
    const BLOCK: usize = 1 << 14;
    for start in (0..width * height).step_by(BLOCK) {
        let block = parallel(start..(start + BLOCK).min(width * height), &solve);
        for (k, pixel) in (start..).zip(block) {
            let Some(pixel) = pixel else { continue };
            for (raster, v) in out.displacement.iter_mut().zip(&pixel.displacement) {
                raster.data[k] = *v as f32;
            }
            out.velocity.data[k] = pixel.velocity as f32;
            out.velocity_sigma.data[k] = pixel.velocity_sigma as f32;
            out.velocity_ci95.data[k] = pixel.velocity_ci95 as f32;
            out.dates.data[k] = pixel.dates as u32;
            out.misfit.data[k] = pixel.misfit as f32;
        }
    }
    out
}

/// Triplets of interferograms checked at each pixel.
pub struct Closure {
    /// Triplets with all three phases.
    pub tested: Raster<u32>,
    /// Those of them that fail to close by half a cycle or more.
    pub failed: Raster<u32>,
}

/// For each pixel, the triplets of unwrapped interferograms (radians) that fail
/// to close: the signature of an unwrapping error. Smaller misclosures are
/// expected from multilooking. No failure where nothing was tested says nothing.
pub fn closure_errors(network: &Network, unwrapped: &[Raster<f32>]) -> Closure {
    network.check();
    assert_eq!(unwrapped.len(), network.pairs.len());
    let (width, height) = unwrapped.first().map_or((0, 0), |r| (r.width, r.height));
    let mut tested = Raster::<u32>::new(width, height);
    let mut failed = Raster::<u32>::new(width, height);
    for (i, ab) in network.pairs.iter().enumerate() {
        for (j, bc) in network.pairs.iter().enumerate() {
            if ab.second != bc.first {
                continue;
            }
            let closing = Pair {
                first: ab.first,
                second: bc.second,
            };
            let Some(k) = network.pairs.iter().position(|p| *p == closing) else {
                continue;
            };
            for (p, (tested, failed)) in tested.data.iter_mut().zip(&mut failed.data).enumerate() {
                let miss = unwrapped[i].data[p] + unwrapped[j].data[p] - unwrapped[k].data[p];
                *tested += u32::from(miss.is_finite());
                *failed += u32::from(miss.abs() > std::f32::consts::PI);
            }
        }
    }
    Closure { tested, failed }
}

/// A series from wrapped interferograms: each is unwrapped, tied to the ground
/// marked `still` (see [`anchor`]) and turned into displacement toward the
/// satellite for a radar of `wavelength` metres, then inverted.
///
/// A point has no rate, and no history, where a triplet of its interferograms
/// does not close: some cycle there is wrong and nothing says which. It also has
/// no rate if the last date is unresolved, because a rate fitted to the calm
/// dates before the ground got too fast to unwrap would read as still.
///
/// The limit on whole cycles in [`PixelSeries::velocity_ci95`] applies.
///
/// # Panics
///
/// If the counts or sizes of the rasters do not match the network and `still`.
pub fn invert_wrapped(
    network: &Network,
    phase: &[Raster<f32>],
    coherence: &[Raster<f32>],
    wavelength: f64,
    still: &[bool],
) -> (Series, Closure) {
    network.check();
    assert_eq!(phase.len(), network.pairs.len());
    assert_eq!(coherence.len(), network.pairs.len());
    let radians: Vec<Raster<f32>> = phase
        .iter()
        .zip(coherence)
        .map(|(phase, coherence)| {
            let solved = suelovivo_unwrap::unwrap(phase, coherence);
            anchor(&solved.phase, &solved.component, still)
        })
        .collect();
    // Phase grows with range, and motion toward the satellite shortens it.
    let scale = (-wavelength / (4.0 * std::f64::consts::PI)) as f32;
    let metres: Vec<Raster<f32>> = radians
        .iter()
        .map(|r| Raster {
            width: r.width,
            height: r.height,
            data: r.data.iter().map(|&p| p * scale).collect(),
        })
        .collect();
    let mut series = invert_stack(network, &metres, coherence);
    let closure = closure_errors(network, &radians);
    let last = series.displacement.len() - 1;
    for k in 0..still.len() {
        let broken = closure.failed.data[k] > 0;
        if broken || !series.displacement[last].data[k].is_finite() {
            series.velocity.data[k] = f32::NAN;
            series.velocity_sigma.data[k] = f32::NAN;
            series.velocity_ci95.data[k] = f32::NAN;
        }
        if broken {
            for date in &mut series.displacement {
                date.data[k] = f32::NAN;
            }
        }
    }
    (series, closure)
}

/// A line-of-sight rate and the unit vector (east, north, up) toward the
/// satellite that measured it.
#[derive(Clone, Copy, Debug)]
pub struct Look {
    pub value: f64,
    pub sigma: f64,
    pub los: [f64; 3],
}

/// Vertical and east motion from two viewing directions.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Components {
    pub up: f64,
    pub up_sigma: f64,
    pub east: f64,
    pub east_sigma: f64,
}

/// Separates ascending and descending views, **assuming no north motion**:
/// near-polar radar orbits are almost blind to it, so any that exists leaks
/// into the result. `None` if the two views are too alike.
pub fn decompose(a: Look, b: Look) -> Option<Components> {
    let det = a.los[0] * b.los[2] - b.los[0] * a.los[2];
    if det.abs() < 0.1 {
        return None;
    }
    // Rows of the inverse of [[east, up], [east, up]].
    let east = [b.los[2] / det, -a.los[2] / det];
    let up = [-b.los[0] / det, a.los[0] / det];
    let combine = |w: [f64; 2]| {
        (
            w[0] * a.value + w[1] * b.value,
            libm::hypot(w[0] * a.sigma, w[1] * b.sigma),
        )
    };
    let ((east, east_sigma), (up, up_sigma)) = (combine(east), combine(up));
    Some(Components {
        up,
        up_sigma,
        east,
        east_sigma,
    })
}

#[cfg(test)]
mod tests;

/// Fewer pixels than this of a region on still ground do not fix its cycles.
const MIN_STILL: usize = 16;

/// An unwrapped interferogram tied to ground known to be still. Each region of
/// an unwrapping has its own unknown count of cycles, so only the one that
/// holds most of `still` can be compared with it: its median there becomes
/// zero, and every other pixel is NaN, which means unknown and never still.
///
/// # Panics
///
/// If the rasters and `still` differ in size.
pub fn anchor(phase: &Raster<f32>, component: &Raster<u32>, still: &[bool]) -> Raster<f32> {
    assert_eq!(phase.data.len(), component.data.len());
    assert_eq!(phase.data.len(), still.len());
    let mut tied: Vec<(u32, f32)> = (0..still.len())
        .filter(|&k| still[k] && component.data[k] != 0 && phase.data[k].is_finite())
        .map(|k| (component.data[k], phase.data[k]))
        .collect();
    tied.sort_unstable_by(|a, b| a.0.cmp(&b.0).then(a.1.total_cmp(&b.1)));
    let main = tied
        .chunk_by(|a, b| a.0 == b.0)
        .filter(|region| region.len() >= MIN_STILL)
        .max_by_key(|region| region.len());
    let data = match main {
        Some(region) => {
            let (label, median) = region[region.len() / 2];
            (0..still.len())
                .map(|k| {
                    if component.data[k] == label {
                        phase.data[k] - median
                    } else {
                        f32::NAN
                    }
                })
                .collect()
        }
        None => vec![f32::NAN; still.len()],
    };
    Raster {
        width: phase.width,
        height: phase.height,
        data,
    }
}
