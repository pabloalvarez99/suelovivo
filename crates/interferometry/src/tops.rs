//! The azimuth ramp of a TOPS burst (ESA COPE-GSEG-EOPG-TN-14-0025).

use crate::geo::{norm, orbit_at, range_time};
use std::f64::consts::PI;
use suelovivo_types::{Slc, TopsBurst};

/// The ramp of one image, evaluable at fractional pixels.
pub struct Ramp<'a> {
    slc: &'a Slc,
    burst: TopsBurst,
    /// Doppler rate introduced by the antenna steering, Hz/s.
    steering: f64,
    eta_centre_mid: f64,
}

/// Ramp quantities of one range column.
#[derive(Clone, Copy)]
pub struct RampColumn {
    rate: f64,
    centroid: f64,
    eta_ref: f64,
}

impl<'a> Ramp<'a> {
    pub fn new(slc: &'a Slc) -> Option<Self> {
        let burst = slc.tops?;
        let speed = norm(orbit_at(&slc.geometry.orbit, burst.mid_time).1);
        let steering = 2.0 * speed * burst.steering_rate / slc.geometry.wavelength;
        let tau = burst.mid_range_time;
        Some(Self {
            slc,
            burst,
            steering,
            eta_centre_mid: -burst.doppler_centroid.at(tau) / burst.fm_rate.at(tau),
        })
    }

    pub fn column(&self, sample: f64) -> RampColumn {
        let g = &self.slc.geometry;
        let tau = range_time(g.near_range + sample * g.range_spacing);
        let ka = self.burst.fm_rate.at(tau);
        let centroid = self.burst.doppler_centroid.at(tau);
        RampColumn {
            rate: ka * self.steering / (ka - self.steering),
            centroid,
            eta_ref: -centroid / ka - self.eta_centre_mid,
        }
    }

    fn eta(&self, column: RampColumn, line: f64) -> f64 {
        let g = &self.slc.geometry;
        g.first_line_time + line * g.line_interval - self.burst.mid_time - column.eta_ref
    }

    /// Phase carried by the image at a pixel, radians. Multiplying by
    /// `exp(-i phase)` leaves a baseband signal.
    pub fn phase(&self, column: RampColumn, line: f64) -> f64 {
        let x = self.eta(column, line);
        PI * column.rate * x * x + 2.0 * PI * column.centroid * x
    }

    /// Azimuth frequency of the signal at a pixel, Hz.
    pub fn frequency(&self, column: RampColumn, line: f64) -> f64 {
        column.rate * self.eta(column, line) + column.centroid
    }
}
