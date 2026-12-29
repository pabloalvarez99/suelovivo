//! Many acquisitions of the same ground, for time series.
//!
//! All dates see the same scatterers. What changes between them is the orbit,
//! the ground motion, and three things drawn independently for each date: the
//! water vapour, the thermal noise and the part of the surface that changed.
//! Temporal coherence between any two dates is
//! `persistent + (1 − persistent) · exp(−Δt / coherence_days)`.

use suelovivo_types::{Dem, RadarGeometry, Slc};

use crate::{
    Layout, Scene, Truth,
    geometry::Orbit,
    math::{self, Random, V3, add, scale},
    model::Screen,
    parallel_rows,
};

/// One pass of the satellite.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Acquisition {
    /// Days from any fixed origin.
    pub day: f64,
    /// How much of [`Scene::deformation`] has happened by then. For steady
    /// motion, give the deformation per year and `day / 365.25` here.
    pub progress: f64,
    /// Orbit position across the line of sight, m, from any fixed origin.
    pub baseline: f64,
}

/// The dates of a stack and how fast the surface decorrelates.
#[derive(Clone, Debug, PartialEq)]
pub struct History {
    /// In ascending order of day. The first one is the reference.
    pub acquisitions: Vec<Acquisition>,
    pub coherence_days: f64,
    /// Coherence that never fades, 0 to 1.
    pub persistent: f64,
}

#[derive(Clone, Copy)]
struct Fixed {
    /// Zero-Doppler time and position on the first date.
    time: f64,
    range: f64,
    ground: V3,
    lat: f64,
    lon: f64,
    index: u64,
}

/// A prepared stack. Images and truth are made on demand, one date at a time,
/// so that memory does not grow with the number of dates.
///
/// [`Scene::temporal_coherence`] and [`Scene::perpendicular_baseline`] are not
/// used: [`History`] sets both per date.
pub struct Stack {
    scene: Scene,
    history: History,
    layout: Layout,
    dem: Dem,
    scatterers: Vec<Fixed>,
    screens: Vec<Option<Screen>>,
}

/// Random streams of the stack, apart from those of a pair.
const CHANGE: u64 = 1 << 40;
const NOISE: u64 = 1 << 41;
const VAPOUR: u64 = 1 << 42;

impl Scene {
    /// Prepares a stack of acquisitions of this scene.
    ///
    /// # Panics
    ///
    /// Like [`Scene::generate`], and if the dates are not strictly ascending,
    /// there are none, or `coherence_days` is not positive.
    pub fn stack(&self, history: History) -> Stack {
        assert!(self.bursts > 0 && self.lines > 0 && self.samples > 0 && self.density > 0.0);
        assert!(self.bursts == 1 || self.overlap < self.lines);
        let dates = &history.acquisitions;
        assert!(!dates.is_empty() && dates.windows(2).all(|w| w[0].day < w[1].day));
        assert!(history.coherence_days > 0.0);
        let layout = self.layout();
        let dem = self.terrain(&layout);
        let widest = dates
            .iter()
            .map(|a| (a.baseline - dates[0].baseline).abs())
            .fold(0.0, f64::max);
        let lattice = self.lattice(&layout, widest);
        let empty = Fixed {
            time: 0.0,
            range: 0.0,
            ground: [0.0; 3],
            lat: 0.0,
            lon: 0.0,
            index: 0,
        };
        let mut scatterers = vec![empty; lattice.rows * lattice.columns];
        parallel_rows(&mut scatterers, lattice.columns, self.threads, |i, row| {
            let mut angle = layout.look_angle;
            for (j, out) in row.iter_mut().enumerate() {
                let index = (i * lattice.columns + j) as u64;
                let (time, range) = lattice.place(&mut Random::new(self.seed, 1, index), i, j);
                let (ground, converged) = layout.orbit.ground(time, range, &dem, angle);
                angle = converged;
                let (lat, lon, _) = math::to_geodetic(ground);
                *out = Fixed {
                    time,
                    range,
                    ground,
                    lat,
                    lon,
                    index,
                };
            }
        });
        let screens = (0..dates.len() as u64)
            .map(|n| {
                let seed = Random::new(self.seed, VAPOUR, n).next();
                self.atmosphere.as_ref().map(|a| Screen::new(a, seed))
            })
            .collect();
        Stack {
            scene: self.clone(),
            history,
            layout,
            dem,
            scatterers,
            screens,
        }
    }
}

impl Stack {
    pub fn dem(&self) -> &Dem {
        &self.dem
    }

    pub fn history(&self) -> &History {
        &self.history
    }

    fn orbit(&self, date: usize) -> Orbit {
        let dates = &self.history.acquisitions;
        let across = dates[date].baseline - dates[0].baseline;
        self.layout.orbit_across(across)
    }

    fn delay(&self, date: usize, lat: f64, lon: f64) -> f64 {
        let (e, n) = self.scene.local(lat, lon);
        self.screens[date].as_ref().map_or(0.0, |s| s.at(e, n))
    }

    /// Image grid of one burst: the reference's for the first date, shifted by
    /// [`Scene::grid_shift`] for the others.
    fn grid(&self, date: usize, burst: usize) -> RadarGeometry {
        let mut grid = self.scene.burst(&self.layout, burst);
        if date > 0 {
            grid.first_line_time += self.scene.grid_shift.0 * grid.line_interval;
            grid.near_range += self.scene.grid_shift.1 * grid.range_spacing;
        }
        grid
    }

    /// The images of one date, one per burst.
    pub fn images(&self, date: usize) -> Vec<Slc> {
        let dates = &self.history.acquisitions;
        let orbit = self.orbit(date);
        let k = 4.0 * std::f64::consts::PI / self.layout.wavelength;
        let lasting = self.history.persistent.clamp(0.0, 1.0);
        // Each date keeps part of the previous one, so the correlation between
        // two dates is the product along the way.
        let steps: Vec<(f64, f64)> = dates[..=date]
            .windows(2)
            .map(|w| {
                let keep = libm::exp(-(w[1].day - w[0].day) / self.history.coherence_days);
                (keep, libm::sqrt(1.0 - keep * keep))
            })
            .collect();
        let progress = dates[date].progress - dates[0].progress;
        let mut seen = vec![(0.0, 0.0, (0.0, 0.0)); self.scatterers.len()];
        parallel_rows(&mut seen, 1, self.scene.threads, |i, out| {
            let s = &self.scatterers[i];
            let mut r = Random::new(self.scene.seed, 1, s.index);
            // Skip the two draws that placed it.
            r.uniform();
            r.uniform();
            let fixed = r.complex_gaussian();
            let mut changing = Random::new(self.scene.seed, CHANGE, s.index).complex_gaussian();
            for (n, &(keep, fresh)) in steps.iter().enumerate() {
                let new =
                    Random::new(self.scene.seed, CHANGE + 1 + n as u64, s.index).complex_gaussian();
                changing = (
                    keep * changing.0 + fresh * new.0,
                    keep * changing.1 + fresh * new.1,
                );
            }
            let (a, b) = (libm::sqrt(lasting), libm::sqrt(1.0 - lasting));
            let amplitude = (a * fixed.0 + b * changing.0, a * fixed.1 + b * changing.1);
            let moved = add(s.ground, scale(self.scene.motion(s.lat, s.lon), progress));
            let (time, range) = if date == 0 {
                (s.time, s.range)
            } else {
                orbit.zero_doppler(moved, s.time)
            };
            let phase = -k * (range + self.delay(date, s.lat, s.lon));
            let (sin, cos) = (libm::sin(phase), libm::cos(phase));
            out[0] = (
                time,
                range,
                (
                    amplitude.0 * cos - amplitude.1 * sin,
                    amplitude.0 * sin + amplitude.1 * cos,
                ),
            );
        });
        (0..self.scene.bursts)
            .map(|burst| {
                let stream = NOISE + (date * self.scene.bursts + burst) as u64;
                let timing = if date > 0 {
                    self.scene.timing_error
                } else {
                    0.0
                };
                self.scene.image(
                    &self.layout,
                    (&self.grid(date, burst), orbit),
                    seen.iter().copied(),
                    stream,
                    timing,
                )
            })
            .collect()
    }

    /// What processing the pair (first date, `date`) should recover, on the
    /// first date's grid, one per burst. Displacement and atmosphere are
    /// changes since the first date.
    pub fn truth(&self, date: usize) -> Vec<Truth> {
        let dates = &self.history.acquisitions;
        let layout = Layout {
            second_orbit: self.orbit(date),
            ..self.layout
        };
        let delay = |lat: f64, lon: f64| self.delay(date, lat, lon) - self.delay(0, lat, lon);
        (0..self.scene.bursts)
            .map(|burst| {
                self.scene.truth(
                    &layout,
                    &self.dem,
                    &delay,
                    (&self.grid(0, burst), &self.grid(date, burst)),
                    dates[date].progress - dates[0].progress,
                    self.coherence(0, date),
                )
            })
            .collect()
    }

    /// Coherence a large window would measure between two dates over flat
    /// ground.
    pub fn coherence(&self, first: usize, second: usize) -> f32 {
        if first == second {
            return 1.0;
        }
        let (a, b) = (
            self.history.acquisitions[first],
            self.history.acquisitions[second],
        );
        let lasting = self.history.persistent.clamp(0.0, 1.0);
        let age = (b.day - a.day).abs();
        let temporal = lasting + (1.0 - lasting) * libm::exp(-age / self.history.coherence_days);
        self.scene
            .expected_coherence(&self.layout, temporal, b.baseline - a.baseline)
    }
}
