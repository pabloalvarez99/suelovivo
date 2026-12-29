//! Forward and inverse radar geometry over a circular orbit and a gridded
//! terrain.

use suelovivo_types::{Dem, StateVector};

use crate::math::{self, V3, add, cross, dot, norm, scale, sub, unit};

/// A circular orbit expressed directly in Earth-fixed coordinates.
#[derive(Clone, Copy)]
pub struct Orbit {
    /// Unit vectors to the satellite at `epoch` and along its motion then.
    pub up: V3,
    pub along: V3,
    pub radius: f64,
    /// rad/s.
    pub rate: f64,
    pub epoch: f64,
    /// Constant displacement of the whole orbit, m: the interferometric baseline.
    pub offset: V3,
}

impl Orbit {
    pub fn state(&self, time: f64) -> StateVector {
        let angle = self.rate * (time - self.epoch);
        let (s, c) = (libm::sin(angle), libm::cos(angle));
        let position = add(
            add(
                scale(self.up, self.radius * c),
                scale(self.along, self.radius * s),
            ),
            self.offset,
        );
        let velocity = scale(
            add(scale(self.up, -s), scale(self.along, c)),
            self.radius * self.rate,
        );
        StateVector {
            time,
            position,
            velocity,
        }
    }

    /// Azimuth time and slant range at which `point` is broadside.
    pub fn zero_doppler(&self, point: V3, guess: f64) -> (f64, f64) {
        let mut time = guess;
        for _ in 0..12 {
            let s = self.state(time);
            let look = sub(point, s.position);
            let acceleration = scale(sub(s.position, self.offset), -self.rate * self.rate);
            let slope = dot(look, acceleration) - dot(s.velocity, s.velocity);
            let step = dot(look, s.velocity) / slope;
            time -= step;
            if step.abs() < 1e-10 {
                break;
            }
        }
        (time, norm(sub(point, self.state(time).position)))
    }

    /// The ground point seen at `time` and `range`, to the right of the track.
    ///
    /// `angle` is the look angle from nadir used as a starting guess; the
    /// converged one is returned for the next neighbour.
    pub fn ground(&self, time: f64, range: f64, dem: &Dem, angle: f64) -> (V3, f64) {
        let s = self.state(time);
        let along = unit(s.velocity);
        let down = scale(s.position, -1.0);
        let down = unit(sub(down, scale(along, dot(down, along))));
        let right = unit(cross(s.velocity, s.position));
        let point = |a: f64| {
            let look = add(scale(down, libm::cos(a)), scale(right, libm::sin(a)));
            add(s.position, scale(look, range))
        };
        let miss = |a: f64| {
            let (lat, lon, h) = math::to_geodetic(point(a));
            h - height(dem, lat, lon)
        };
        // Secant iteration on the look angle.
        let (mut a0, mut a1) = (angle, angle + 1e-4);
        let (mut f0, mut f1) = (miss(a0), miss(a1));
        for _ in 0..40 {
            if f1.abs() < 1e-6 || f1 == f0 {
                break;
            }
            let next = a1 - f1 * (a1 - a0) / (f1 - f0);
            (a0, f0) = (a1, f1);
            a1 = next;
            f1 = miss(a1);
        }
        (point(a1), a1)
    }
}

/// Bilinear terrain height, held at the edges.
pub fn height(dem: &Dem, lat: f64, lon: f64) -> f64 {
    let grid = &dem.height;
    let y = ((dem.north - lat) / dem.lat_step).clamp(0.0, (grid.height - 1) as f64);
    let x = ((lon - dem.west) / dem.lon_step).clamp(0.0, (grid.width - 1) as f64);
    let (i, j) = (
        (y as usize).min(grid.height - 2),
        (x as usize).min(grid.width - 2),
    );
    let (ty, tx) = (y - i as f64, x - j as f64);
    let at = |i: usize, j: usize| f64::from(grid.data[i * grid.width + j]);
    let top = at(i, j) + tx * (at(i, j + 1) - at(i, j));
    let bottom = at(i + 1, j) + tx * (at(i + 1, j + 1) - at(i + 1, j));
    top + ty * (bottom - top)
}
