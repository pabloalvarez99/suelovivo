//! What happens to the ground and the air between the two passes.

use crate::math::Random;

/// A displacement field. Positions are metres east and north of the scene
/// centre; displacements are metres east, north and up.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Deformation {
    /// The same everywhere.
    Uniform([f64; 3]),
    /// A smooth bowl (or dome) with a Gaussian profile.
    Gaussian {
        east: f64,
        north: f64,
        radius: f64,
        peak: [f64; 3],
    },
    /// A point pressure source in an elastic half-space (Mogi, 1958), with
    /// Poisson's ratio 0.25. Positive `volume` inflates.
    Mogi {
        east: f64,
        north: f64,
        depth: f64,
        volume: f64,
    },
}

impl Deformation {
    pub fn at(&self, east: f64, north: f64) -> [f64; 3] {
        match *self {
            Self::Uniform(d) => d,
            Self::Gaussian {
                east: e0,
                north: n0,
                radius,
                peak,
            } => {
                let r2 = (east - e0) * (east - e0) + (north - n0) * (north - n0);
                let w = libm::exp(-r2 / (2.0 * radius * radius));
                [peak[0] * w, peak[1] * w, peak[2] * w]
            }
            Self::Mogi {
                east: e0,
                north: n0,
                depth,
                volume,
            } => {
                let (x, y) = (east - e0, north - n0);
                let r2 = x * x + y * y + depth * depth;
                let k = 0.75 * volume / (std::f64::consts::PI * r2 * libm::sqrt(r2));
                [k * x, k * y, k * depth]
            }
        }
    }
}

/// Turbulent water vapour: extra one-way path in the second pass.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Atmosphere {
    /// Root mean square of the delay, m.
    pub rms: f64,
    /// Longest and shortest wavelengths present, m.
    pub outer_scale: f64,
    pub inner_scale: f64,
}

/// A sum of plane waves whose amplitudes follow Kolmogorov turbulence: a phase
/// power spectrum proportional to k^(-8/3) in two dimensions.
pub(crate) struct Screen {
    waves: Vec<[f64; 4]>,
}

impl Screen {
    pub fn new(a: &Atmosphere, seed: u64) -> Self {
        const WAVES: u64 = 192;
        let ratio = libm::log(a.inner_scale / a.outer_scale);
        let mut waves: Vec<[f64; 4]> = (0..WAVES)
            .map(|i| {
                let mut r = Random::new(seed, 3, i);
                let length =
                    a.outer_scale * libm::exp(ratio * (i as f64 + r.uniform()) / WAVES as f64);
                let k = std::f64::consts::TAU / length;
                let direction = std::f64::consts::TAU * r.uniform();
                [
                    k * libm::cos(direction),
                    k * libm::sin(direction),
                    std::f64::consts::TAU * r.uniform(),
                    libm::cbrt(length),
                ]
            })
            .collect();
        let power: f64 = waves.iter().map(|w| 0.5 * w[3] * w[3]).sum();
        for w in &mut waves {
            w[3] *= a.rms / libm::sqrt(power);
        }
        Self { waves }
    }

    pub fn at(&self, east: f64, north: f64) -> f64 {
        self.waves
            .iter()
            .map(|w| w[3] * libm::cos(w[0] * east + w[1] * north + w[2]))
            .sum()
    }
}
