//! Elevation sampling and map projections.

mod projection;

pub use projection::{LocalPlane, Utm};

use terreno_cog::{Cog, Error, RangeSource};

/// Copernicus DEM GLO-30, public on AWS. Heights are of the surface (roofs and
/// canopy included) above the EGM2008 geoid.
pub const GLO30: &str = "https://copernicus-dem-30m.s3.amazonaws.com";

/// Name of the one-degree tile holding a point, and its URL under [`GLO30`].
/// Tiles over open sea do not exist.
pub fn glo30_tile(lon: f64, lat: f64) -> (String, String) {
    let (south, west) = (lat.floor() as i32, lon.floor() as i32);
    let name = format!(
        "Copernicus_DSM_COG_10_{}{:02}_00_{}{:03}_00_DEM",
        if south < 0 { 'S' } else { 'N' },
        south.abs(),
        if west < 0 { 'W' } else { 'E' },
        west.abs(),
    );
    let url = format!("{GLO30}/{name}/{name}.tif");
    (name, url)
}

/// A regular grid in a local plane. Cell `(i, j)` covers
/// `x0 + i*dx .. x0 + (i+1)*dx`, with `j` counting northwards.
#[derive(Clone, Copy, Debug)]
pub struct Grid {
    pub plane: LocalPlane,
    pub x0: f64,
    pub y0: f64,
    pub dx: f64,
    pub nx: usize,
    pub ny: usize,
}

impl Grid {
    /// `(west, south, east, north)` in degrees.
    pub fn bounds(&self) -> (f64, f64, f64, f64) {
        let (west, south) = self.plane.inverse(self.x0, self.y0);
        let (east, north) = self.plane.inverse(
            self.x0 + self.nx as f64 * self.dx,
            self.y0 + self.ny as f64 * self.dx,
        );
        (west, south, east, north)
    }

    /// Mean height of each cell, row `j` (south first) at `j * nx`, from files
    /// in geographic coordinates. Every pixel whose centre falls in a cell
    /// counts once, so the result is an area average and not a point sample.
    /// Cells that receive no pixel are `NaN`.
    ///
    /// Pick a cell size of at least two source pixels.
    ///
    /// # Errors
    /// If a file cannot be read.
    pub fn average<S: RangeSource>(&self, files: &[Cog<S>]) -> Result<Vec<f32>, Error> {
        let (west, south, east, north) = self.bounds();
        let mut sum = vec![0.0f64; self.nx * self.ny];
        let mut count = vec![0u32; self.nx * self.ny];
        // Degrees of latitude in a third of a cell: enough pixels per cell.
        let wanted = (north - south) / self.ny as f64 / 3.0;
        for cog in files {
            let level = cog.level_for(wanted);
            let l = cog.levels()[level];
            let t = l.transform;
            let clamp = |v: f64, n: usize| v.clamp(0.0, n as f64) as usize;
            let col0 = clamp(((west - t.x0) / t.dx).floor(), l.width);
            let col1 = clamp(((east - t.x0) / t.dx).ceil(), l.width);
            let row0 = clamp(((t.y0 - north) / t.dy).floor(), l.height);
            let row1 = clamp(((t.y0 - south) / t.dy).ceil(), l.height);
            if col0 >= col1 || row0 >= row1 {
                continue;
            }
            let (w, h) = (col1 - col0, row1 - row0);
            let pixels = cog.read(level, col0, row0, w, h)?;
            for row in 0..h {
                let lat = t.y0 - ((row0 + row) as f64 + 0.5) * t.dy;
                for col in 0..w {
                    let lon = t.x0 + ((col0 + col) as f64 + 0.5) * t.dx;
                    let (x, y) = self.plane.forward(lon, lat);
                    let i = ((x - self.x0) / self.dx).floor();
                    let j = ((y - self.y0) / self.dx).floor();
                    let v = pixels[row * w + col];
                    if i >= 0.0
                        && j >= 0.0
                        && (i as usize) < self.nx
                        && (j as usize) < self.ny
                        && v.is_finite()
                    {
                        let k = j as usize * self.nx + i as usize;
                        sum[k] += f64::from(v);
                        count[k] += 1;
                    }
                }
            }
        }
        Ok(sum
            .iter()
            .zip(&count)
            .map(|(&s, &n)| {
                if n == 0 {
                    f32::NAN
                } else {
                    (s / f64::from(n)) as f32
                }
            })
            .collect())
    }
}
