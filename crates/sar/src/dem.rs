//! Ellipsoidal heights on a latitude/longitude grid, from Copernicus DEM
//! GLO-30 (heights above the EGM2008 geoid) plus the EGM2008 geoid itself.
//!
//! GLO-30 is a surface model: roofs and tree tops are included.

use suelovivo_types::{Dem, Raster};
use terreno_cog::{Cog, RangeSource};

use crate::{Error, Result};

/// EGM2008 undulations on a 2.5 arc-minute grid, public domain (US NGA), as
/// distributed by the PROJ project.
pub const EGM2008: &str = "https://cdn.proj.org/us_nga_egm08_25.tif";

/// Largest grid built in one call.
const MAX_CELLS: usize = 1 << 26;

/// Pixel centres of a source raster around the wanted area. Several files can
/// be pasted into it, so interpolation is continuous across tile edges.
struct Mosaic {
    north: f64,
    west: f64,
    lat_step: f64,
    lon_step: f64,
    width: usize,
    height: usize,
    data: Vec<f32>,
}

impl Mosaic {
    /// Empty mosaic aligned with a source whose pixel centres include
    /// `(lat0, lon0)`, covering the area plus one pixel on every side.
    fn new(area: &Area, lat0: f64, lon0: f64, lat_step: f64, lon_step: f64) -> Result<Self> {
        let north = lat0 + (((area.north - lat0) / lat_step).ceil() + 1.0) * lat_step;
        let west = lon0 + (((area.west - lon0) / lon_step).floor() - 1.0) * lon_step;
        let height = ((north - area.south) / lat_step).ceil() as usize + 2;
        let width = ((area.east - west) / lon_step).ceil() as usize + 2;
        if width.checked_mul(height).is_none_or(|n| n > MAX_CELLS) {
            return Err(Error::Format("DEM area too large".into()));
        }
        Ok(Self {
            north,
            west,
            lat_step,
            lon_step,
            width,
            height,
            data: vec![f32::NAN; width * height],
        })
    }

    /// Copies the part of a raster that overlaps. `north` and `west` are the
    /// centre of its first pixel.
    fn paste(&mut self, north: f64, west: f64, width: usize, data: &[f32]) {
        let row0 = ((self.north - north) / self.lat_step).round() as isize;
        let col0 = ((west - self.west) / self.lon_step).round() as isize;
        for (y, line) in data.chunks_exact(width).enumerate() {
            for (x, &v) in line.iter().enumerate() {
                let (row, col) = (row0 + y as isize, col0 + x as isize);
                if (0..self.height as isize).contains(&row)
                    && (0..self.width as isize).contains(&col)
                    && v.is_finite()
                {
                    self.data[row as usize * self.width + col as usize] = v;
                }
            }
        }
    }

    /// Reads from a file only the window the mosaic needs.
    fn read<S: RangeSource>(&mut self, cog: &Cog<S>) -> Result<()> {
        let level = cog.levels()[0];
        let t = level.transform;
        if (t.dx - self.lon_step).abs() > 1e-12 || (t.dy - self.lat_step).abs() > 1e-12 {
            return Err(Error::Format("DEM tiles with different pixel sizes".into()));
        }
        let (north, west) = (t.y0 - 0.5 * t.dy, t.x0 + 0.5 * t.dx);
        let clamp = |v: f64, n: usize| v.clamp(0.0, n as f64) as usize;
        let col0 = clamp(((self.west - west) / t.dx).round(), level.width);
        let col1 = clamp(
            ((self.west - west) / t.dx).round() + self.width as f64,
            level.width,
        );
        let row0 = clamp(((north - self.north) / t.dy).round(), level.height);
        let row1 = clamp(
            ((north - self.north) / t.dy).round() + self.height as f64,
            level.height,
        );
        if col0 >= col1 || row0 >= row1 {
            return Ok(());
        }
        let data = cog
            .read(0, col0, row0, col1 - col0, row1 - row0)
            .map_err(|e| Error::Format(e.to_string()))?;
        self.paste(
            north - row0 as f64 * t.dy,
            west + col0 as f64 * t.dx,
            col1 - col0,
            &data,
        );
        Ok(())
    }

    /// Bilinear value. Pixels with no data count as `missing`.
    fn at(&self, lat: f64, lon: f64, missing: f64) -> f64 {
        let y = ((self.north - lat) / self.lat_step).clamp(0.0, (self.height - 1) as f64);
        let x = ((lon - self.west) / self.lon_step).clamp(0.0, (self.width - 1) as f64);
        let (i, j) = (
            (y as usize).min(self.height - 2),
            (x as usize).min(self.width - 2),
        );
        let (ty, tx) = (y - i as f64, x - j as f64);
        let v = |i: usize, j: usize| {
            let v = self.data[i * self.width + j];
            if v.is_finite() { f64::from(v) } else { missing }
        };
        let top = v(i, j) * (1.0 - tx) + v(i, j + 1) * tx;
        let bottom = v(i + 1, j) * (1.0 - tx) + v(i + 1, j + 1) * tx;
        top * (1.0 - ty) + bottom * ty
    }
}

/// A rectangle in WGS84 degrees.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Area {
    pub north: f64,
    pub west: f64,
    pub south: f64,
    pub east: f64,
}

/// Node `(0, 0)` is the north-west corner of `area`; the last row and column
/// reach or pass its south-east corner.
fn combine(area: &Area, step: f64, terrain: &Mosaic, geoid: &Mosaic) -> Result<Dem> {
    let rows = ((area.north - area.south) / step).ceil() as usize + 1;
    let cols = ((area.east - area.west) / step).ceil() as usize + 1;
    if cols.checked_mul(rows).is_none_or(|n| n > MAX_CELLS) {
        return Err(Error::Format("DEM grid too large".into()));
    }
    let mut height = Raster::new(cols, rows);
    for row in 0..rows {
        let lat = area.north - row as f64 * step;
        for col in 0..cols {
            let lon = area.west + col as f64 * step;
            let undulation = geoid.at(lat, lon, f64::NAN);
            if !undulation.is_finite() {
                return Err(Error::Format("geoid grid does not cover the area".into()));
            }
            // GLO-30 has no tiles over open sea: its height there is zero.
            height.data[row * cols + col] = (terrain.at(lat, lon, 0.0) + undulation) as f32;
        }
    }
    Ok(Dem {
        north: area.north,
        west: area.west,
        lat_step: step,
        lon_step: step,
        height,
    })
}

/// Builds a DEM with nodes every `step` degrees, downloading only the needed
/// byte ranges and keeping them under `cache`.
///
/// # Errors
/// If the area is not a sensible rectangle or a file cannot be read.
pub fn load(area: Area, step: f64, cache: &std::path::Path) -> Result<Dem> {
    use terreno_cog::{Cached, HttpSource};

    let valid = area.south < area.north
        && area.west < area.east
        && area.south >= -50.0 - 1e-9
        && area.north <= 50.0
        && area.west >= -180.0
        && area.east <= 180.0
        && step > 0.0;
    // Beyond 50 degrees GLO-30 changes its longitude spacing.
    if !valid {
        return Err(Error::Format(
            "DEM area must be a rectangle within 50 degrees of the equator".into(),
        ));
    }
    let open = |url: &str, name: &str| -> std::result::Result<_, terreno_cog::Error> {
        Cog::open(Cached::new(HttpSource::new(url)?, cache.join(name)))
    };
    let fail = |e: terreno_cog::Error| Error::Fetch(e.to_string());

    let pixel = 1.0 / 3600.0;
    let mut terrain = Mosaic::new(&area, 0.0, 0.0, pixel, pixel)?;
    let south = (terrain.north - (terrain.height - 1) as f64 * pixel).floor() as i32;
    let north = terrain.north.floor() as i32;
    let west = terrain.west.floor() as i32;
    let east = (terrain.west + (terrain.width - 1) as f64 * pixel).floor() as i32;
    for lat in south..=north {
        for lon in west..=east {
            let (name, url) =
                terreno_height::glo30_tile(f64::from(lon) + 0.5, f64::from(lat) + 0.5);
            match open(&url, &name) {
                Ok(cog) => terrain.read(&cog)?,
                // The bucket answers 404 for one-degree squares that are all sea.
                Err(terreno_cog::Error::Io(why)) if why.ends_with("404") => {}
                Err(e) => return Err(fail(e)),
            }
        }
    }

    let cog = open(EGM2008, "egm2008").map_err(fail)?;
    let t = cog.levels()[0].transform;
    let mut geoid = Mosaic::new(&area, t.y0 - 0.5 * t.dy, t.x0 + 0.5 * t.dx, t.dy, t.dx)?;
    geoid.read(&cog)?;
    combine(&area, step, &terrain, &geoid)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn plane(lat: f64, lon: f64) -> f64 {
        500.0 + 1200.0 * (lat + 31.0) - 800.0 * (lon + 71.0)
    }

    /// Bilinear interpolation is exact on a plane, also across the edge of two
    /// source tiles with pixel-is-point centres.
    #[test]
    fn a_plane_split_over_two_tiles_is_reproduced_exactly() {
        let area = Area {
            north: -30.95,
            west: -71.05,
            south: -31.05,
            east: -70.95,
        };
        let pixel = 0.01;
        let mut terrain = Mosaic::new(&area, 0.0, 0.0, pixel, pixel).unwrap();
        // Western tile ends one pixel short of -71; the eastern one starts there.
        for (west, width) in [(-71.20, 20_usize), (-71.0, 20)] {
            let north = -30.80;
            let data: Vec<f32> = (0..40 * width)
                .map(|k| {
                    let lat = north - (k / width) as f64 * pixel;
                    let lon = west + (k % width) as f64 * pixel;
                    plane(lat, lon) as f32
                })
                .collect();
            terrain.paste(north, west, width, &data);
        }
        let mut geoid = Mosaic::new(&area, 0.0, 0.0, 0.04, 0.04).unwrap();
        geoid.data.fill(25.0);

        let dem = combine(&area, 0.0033, &terrain, &geoid).unwrap();
        for row in 0..dem.height.height {
            for col in 0..dem.height.width {
                let lat = dem.north - row as f64 * dem.lat_step;
                let lon = dem.west + col as f64 * dem.lon_step;
                let got = f64::from(dem.height.data[row * dem.height.width + col]);
                assert!((got - plane(lat, lon) - 25.0).abs() < 1e-3, "{lat} {lon}");
            }
        }
    }

    #[test]
    fn sea_is_the_geoid_and_a_missing_geoid_is_an_error() {
        let area = Area {
            north: 0.1,
            west: 0.0,
            south: 0.0,
            east: 0.1,
        };
        let terrain = Mosaic::new(&area, 0.0, 0.0, 0.01, 0.01).unwrap();
        let mut geoid = Mosaic::new(&area, 0.0, 0.0, 0.04, 0.04).unwrap();
        assert!(combine(&area, 0.05, &terrain, &geoid).is_err());
        geoid.data.fill(-7.5);
        let dem = combine(&area, 0.05, &terrain, &geoid).unwrap();
        assert!(dem.height.data.iter().all(|&h| h == -7.5));
    }
}
