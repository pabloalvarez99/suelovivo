//! From the radar grid to a north-up latitude/longitude grid.

use crate::Interferogram;
use crate::geo::{Geodetic, geo_to_radar, orbit_at, to_ecef};
use suelovivo_types::{RadarGeometry, Raster};

/// A north-up grid; row 0 is the northernmost. NaN where nothing was seen.
pub struct Geocoded {
    /// West, south, east, north edges, degrees WGS84.
    pub bounds: [f64; 4],
    pub phase: Raster<f32>,
    pub coherence: Raster<f32>,
    /// Height above the ellipsoid, m.
    pub height: Raster<f32>,
}

/// Resamples an interferogram to square cells about `cell` metres wide, by
/// linear interpolation inside the triangles of the radar grid. Phase is
/// interpolated as a phasor, so wraps do not smear. Where layover folds the
/// terrain onto itself one of the folds wins. `None` if no pixel has a position.
pub fn geocode(image: &Interferogram, cell: f64) -> Option<Geocoded> {
    let (lat, lon) = (&image.latitude.data, &image.longitude.data);
    let range = |v: &[f64]| {
        v.iter()
            .filter(|v| v.is_finite())
            .fold(None, |r: Option<(f64, f64)>, &v| {
                Some(r.map_or((v, v), |(a, b)| (a.min(v), b.max(v))))
            })
    };
    let ((south, north), (west, east)) = (range(lat)?, range(lon)?);
    let lat_step = cell / 111_132.0;
    let lon_step = cell / (111_320.0 * libm::cos(((south + north) / 2.0).to_radians()));
    let width = ((east - west) / lon_step).ceil().max(1.0) as usize;
    let height = ((north - south) / lat_step).ceil().max(1.0) as usize;
    let blank = || Raster {
        width,
        height,
        data: vec![f32::NAN; width * height],
    };
    let mut out = Geocoded {
        bounds: [
            west,
            north - height as f64 * lat_step,
            west + width as f64 * lon_step,
            north,
        ],
        phase: blank(),
        coherence: blank(),
        height: blank(),
    };
    let columns = image.phase.width;
    for j in 0..image.phase.height.saturating_sub(1) {
        for i in 0..columns.saturating_sub(1) {
            let k = j * columns + i;
            for corners in [
                [k, k + 1, k + columns],
                [k + 1, k + columns + 1, k + columns],
            ] {
                // Corner positions in output cell coordinates.
                let p = corners.map(|c| {
                    (
                        (lon[c] - west) / lon_step - 0.5,
                        (north - lat[c]) / lat_step - 0.5,
                    )
                });
                let area =
                    (p[1].0 - p[0].0) * (p[2].1 - p[0].1) - (p[2].0 - p[0].0) * (p[1].1 - p[0].1);
                if !area.is_finite() || area == 0.0 {
                    continue;
                }
                let x0 = p[0].0.min(p[1].0).min(p[2].0).ceil().max(0.0) as usize;
                let x1 = p[0].0.max(p[1].0).max(p[2].0).floor();
                let y0 = p[0].1.min(p[1].1).min(p[2].1).ceil().max(0.0) as usize;
                let y1 = p[0].1.max(p[1].1).max(p[2].1).floor();
                if x1 < 0.0 || y1 < 0.0 {
                    continue;
                }
                for y in y0..=(y1 as usize).min(height - 1) {
                    for x in x0..=(x1 as usize).min(width - 1) {
                        let (qx, qy) = (x as f64, y as f64);
                        let edge = |a: (f64, f64), b: (f64, f64)| {
                            ((b.0 - a.0) * (qy - a.1) - (qx - a.0) * (b.1 - a.1)) / area
                        };
                        let w = [edge(p[1], p[2]), edge(p[2], p[0]), edge(p[0], p[1])];
                        if w.iter().any(|&w| w < -1e-9) {
                            continue;
                        }
                        let mix = |v: &dyn Fn(usize) -> f64| {
                            (0..3).map(|n| w[n] * v(corners[n])).sum::<f64>()
                        };
                        let at = y * width + x;
                        out.height.data[at] = mix(&|c| f64::from(image.height.data[c])) as f32;
                        out.coherence.data[at] =
                            mix(&|c| f64::from(image.coherence.data[c])) as f32;
                        let re = mix(&|c| libm::cos(f64::from(image.phase.data[c])));
                        let im = mix(&|c| libm::sin(f64::from(image.phase.data[c])));
                        out.phase.data[at] = libm::atan2(im, re) as f32;
                    }
                }
            }
        }
    }
    Some(out)
}

/// Unit vector from a ground point to the satellite as (east, north, up).
pub fn line_of_sight(g: &RadarGeometry, ground: Geodetic) -> Option<[f64; 3]> {
    let x = to_ecef(ground);
    let guess = (g.orbit.first()?.time + g.orbit.last()?.time) / 2.0;
    let (time, range) = geo_to_radar(&g.orbit, x, guess)?;
    let s = orbit_at(&g.orbit, time).0;
    let u: [f64; 3] = std::array::from_fn(|k| (s[k] - x[k]) / range);
    let (lat, lon) = (ground.lat.to_radians(), ground.lon.to_radians());
    let (sa, ca) = (libm::sin(lat), libm::cos(lat));
    let (so, co) = (libm::sin(lon), libm::cos(lon));
    Some([
        -so * u[0] + co * u[1],
        -sa * co * u[0] - sa * so * u[1] + ca * u[2],
        ca * co * u[0] + ca * so * u[1] + sa * u[2],
    ])
}
