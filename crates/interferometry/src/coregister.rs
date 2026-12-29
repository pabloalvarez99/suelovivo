//! Puts the secondary image on the reference grid using orbits and terrain.

use crate::geo::{
    dem_height, geo_to_radar, layover, pixel_to_radar, radar_to_geo, radar_to_pixel, to_ecef,
};
use crate::par;
use crate::resample::Sinc;
use crate::tops::Ramp;
use suelovivo_types::{Complex32, Dem, Raster, Slc};

/// What the geometry says about one reference pixel.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Node {
    pub lat: f64,
    pub lon: f64,
    pub height: f64,
    /// Secondary position minus reference position, in pixels.
    pub line_offset: f64,
    pub sample_offset: f64,
    /// Secondary slant range minus reference slant range, m.
    pub range_difference: f64,
}

impl Default for Node {
    fn default() -> Self {
        Self {
            lat: f64::NAN,
            lon: f64::NAN,
            height: f64::NAN,
            line_offset: f64::NAN,
            sample_offset: f64::NAN,
            range_difference: f64::NAN,
        }
    }
}

/// Geometry sampled on a regular grid of reference pixels; NaN where the pixel
/// has no ground point (layover or outside the terrain model).
pub struct GeometryMap {
    line_step: usize,
    sample_step: usize,
    nodes: Raster<Node>,
}

impl GeometryMap {
    pub fn new(
        reference: &Slc,
        secondary: &Slc,
        dem: &Dem,
        line_step: usize,
        sample_step: usize,
    ) -> Self {
        assert!(
            reference.samples.width > 1 && reference.samples.height > 1,
            "an image needs two lines and two columns"
        );
        let width = (reference.samples.width - 1).div_ceil(sample_step) + 1;
        let height = (reference.samples.height - 1).div_ceil(line_step) + 1;
        let mut nodes = Raster::<Node>::new(width, height);
        let (rg, sg) = (&reference.geometry, &secondary.geometry);
        // Metres between points of the terrain walk that looks for layover.
        let walk = dem.lat_step * 111_132.0 / 2.0;
        par::rows(&mut nodes.data, width, |j, row| {
            let line = (j * line_step) as f64;
            let (time, near) = pixel_to_radar(rg, line, 0.0);
            let (_, far) = pixel_to_radar(rg, line, ((width - 1) * sample_step) as f64);
            let folded = layover(&rg.orbit, time, near, far, dem, walk).unwrap_or_default();
            for (i, node) in row.iter_mut().enumerate() {
                let sample = (i * sample_step) as f64;
                let (_, range) = pixel_to_radar(rg, line, sample);
                // Two places answer at this range: the phase is neither's.
                if folded.iter().any(|&(a, b)| a <= range && range <= b) {
                    continue;
                }
                let Some(ground) =
                    radar_to_geo(&rg.orbit, time, range, |lat, lon| dem_height(dem, lat, lon))
                else {
                    continue;
                };
                // The passes of a real pair are days apart: the search starts
                // at the same place of the secondary image, on its own clock.
                let guess = sg.first_line_time + (time - rg.first_line_time);
                let Some((t2, r2)) = geo_to_radar(&sg.orbit, to_ecef(ground), guess) else {
                    continue;
                };
                let (line2, sample2) = radar_to_pixel(sg, t2, r2);
                *node = Node {
                    lat: ground.lat,
                    lon: ground.lon,
                    height: ground.height,
                    line_offset: line2 - line,
                    sample_offset: sample2 - sample,
                    range_difference: r2 - range,
                };
            }
        });
        Self {
            line_step,
            sample_step,
            nodes,
        }
    }

    /// Bilinear value at a reference pixel.
    pub fn at(&self, line: f64, sample: f64) -> Node {
        let y = line / self.line_step as f64;
        let x = sample / self.sample_step as f64;
        let i = (x.max(0.0) as usize).min(self.nodes.width - 2);
        let j = (y.max(0.0) as usize).min(self.nodes.height - 2);
        let (fx, fy) = (x - i as f64, y - j as f64);
        let (a, b) = (
            &self.nodes.row(j)[i..i + 2],
            &self.nodes.row(j + 1)[i..i + 2],
        );
        let mix = |f: fn(&Node) -> f64| {
            let top = f(&a[0]) * (1.0 - fx) + f(&a[1]) * fx;
            let bottom = f(&b[0]) * (1.0 - fx) + f(&b[1]) * fx;
            top * (1.0 - fy) + bottom * fy
        };
        Node {
            lat: mix(|n| n.lat),
            lon: mix(|n| n.lon),
            height: mix(|n| n.height),
            line_offset: mix(|n| n.line_offset),
            sample_offset: mix(|n| n.sample_offset),
            range_difference: mix(|n| n.range_difference),
        }
    }
}

/// The secondary image resampled onto the reference grid. `shift` is added to
/// the geometric (line, sample) offsets. Pixels without data are zero.
pub fn resample(
    reference: &Slc,
    secondary: &Slc,
    map: &GeometryMap,
    shift: (f64, f64),
) -> Raster<Complex32> {
    let ramp = Ramp::new(secondary);
    // The image is interpolated at baseband and the ramp put back afterwards.
    let mut base = secondary.samples.clone();
    if let Some(ramp) = &ramp {
        let width = base.width;
        let columns: Vec<_> = (0..width).map(|s| ramp.column(s as f64)).collect();
        par::rows(&mut base.data, width, |line, row| {
            for (v, column) in row.iter_mut().zip(&columns) {
                *v = rotate(*v, -ramp.phase(*column, line as f64));
            }
        });
    }
    let sinc = Sinc::new();
    let mut out = Raster::<Complex32>::new(reference.samples.width, reference.samples.height);
    let width = out.width;
    par::rows(&mut out.data, width, |line, row| {
        for (sample, v) in row.iter_mut().enumerate() {
            let node = map.at(line as f64, sample as f64);
            let l = line as f64 + node.line_offset + shift.0;
            let s = sample as f64 + node.sample_offset + shift.1;
            let Some(value) = sinc.at(&base, l, s) else {
                continue;
            };
            *v = match &ramp {
                Some(ramp) => rotate(value, ramp.phase(ramp.column(s), l)),
                None => value,
            };
        }
    });
    out
}

/// `v · exp(i phase)`.
pub(crate) fn rotate(v: Complex32, phase: f64) -> Complex32 {
    let (s, c) = (libm::sin(phase) as f32, libm::cos(phase) as f32);
    Complex32::new(v.re * c - v.im * s, v.re * s + v.im * c)
}
