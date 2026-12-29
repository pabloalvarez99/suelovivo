//! Cloud-optimized GeoTIFF reader over HTTP ranges.
//!
//! Reads single-band, tiled TIFF and BigTIFF files, uncompressed or DEFLATE,
//! with any of the three TIFF predictors. Only the header and the tiles that
//! cover a requested window are fetched.

mod decode;
mod source;
mod tiff;

#[cfg(not(target_arch = "wasm32"))]
pub use source::{Cached, FileSource, HttpSource};
pub use source::{MemorySource, RangeSource};

use std::fmt;

#[derive(Debug, PartialEq, Eq)]
pub enum Error {
    /// The source could not deliver the bytes.
    Io(String),
    /// The file ends before something it points to.
    Truncated,
    /// Not a TIFF, or an inconsistent one.
    Malformed(&'static str),
    /// A valid TIFF using something this reader does not implement.
    Unsupported(&'static str),
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Io(why) => write!(f, "read failed: {why}"),
            Self::Truncated => write!(f, "file is truncated"),
            Self::Malformed(what) => write!(f, "malformed TIFF: {what}"),
            Self::Unsupported(what) => write!(f, "unsupported TIFF feature: {what}"),
        }
    }
}

impl std::error::Error for Error {}

/// Where pixels sit on the ground: `x = x0 + col * dx`, `y = y0 - row * dy`
/// gives the upper left **corner** of a pixel, in the units of the file's CRS.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct GeoTransform {
    pub x0: f64,
    pub y0: f64,
    pub dx: f64,
    pub dy: f64,
}

/// One resolution of the file.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Level {
    pub width: usize,
    pub height: usize,
    pub transform: GeoTransform,
}

/// An open file. Level 0 is full resolution, later levels are overviews.
pub struct Cog<S> {
    source: S,
    images: Vec<tiff::Image>,
    levels: Vec<Level>,
    epsg: Option<u16>,
    nodata: Option<f64>,
}

/// Largest window served in one call, in pixels.
const MAX_WINDOW: usize = 1 << 28;

impl<S: RangeSource> Cog<S> {
    /// Reads the directories of the file.
    ///
    /// # Errors
    /// If the file cannot be read or is not a layout this reader handles.
    pub fn open(source: S) -> Result<Self, Error> {
        let header = tiff::parse(&source)?;
        Ok(Self {
            source,
            images: header.images,
            levels: header.levels,
            epsg: header.epsg,
            nodata: header.nodata,
        })
    }

    pub fn levels(&self) -> &[Level] {
        &self.levels
    }

    /// EPSG code of the coordinate system, if the file names one.
    pub fn epsg(&self) -> Option<u16> {
        self.epsg
    }

    /// Coarsest level whose pixels are no larger than `dx` CRS units.
    pub fn level_for(&self, dx: f64) -> usize {
        self.levels
            .iter()
            .rposition(|l| l.transform.dx <= dx)
            .unwrap_or(0)
    }

    /// Pixels `col..col+width`, `row..row+height` of a level, row by row from
    /// the top. Missing data is `NaN`.
    ///
    /// # Errors
    /// If the window leaves the image or a tile cannot be read and decoded.
    pub fn read(
        &self,
        level: usize,
        col: usize,
        row: usize,
        width: usize,
        height: usize,
    ) -> Result<Vec<f32>, Error> {
        let image = self.images.get(level).ok_or(Error::Malformed("no level"))?;
        let size = width
            .checked_mul(height)
            .filter(|&n| n <= MAX_WINDOW)
            .ok_or(Error::Unsupported("window too large"))?;
        if col.checked_add(width).is_none_or(|end| end > image.width)
            || row.checked_add(height).is_none_or(|end| end > image.height)
        {
            return Err(Error::Malformed("window outside the image"));
        }
        let mut out = vec![f32::NAN; size];
        if size == 0 {
            return Ok(out);
        }
        let (tw, th) = (image.tile_width, image.tile_height);
        let across = image.width.div_ceil(tw);
        for ty in row / th..=(row + height - 1) / th {
            for tx in col / tw..=(col + width - 1) / tw {
                let index = ty * across + tx;
                let (offset, len) = (image.offsets[index], image.lengths[index]);
                // Sparse files mark empty tiles with a zero length.
                if len == 0 {
                    continue;
                }
                let raw = self.source.read(offset, len)?;
                let tile = decode::tile(image, &raw)?;
                let x0 = col.max(tx * tw);
                let x1 = (col + width).min((tx + 1) * tw);
                for y in row.max(ty * th)..(row + height).min((ty + 1) * th) {
                    let from = (y - ty * th) * tw + (x0 - tx * tw);
                    let to = (y - row) * width + (x0 - col);
                    out[to..to + (x1 - x0)].copy_from_slice(&tile[from..from + (x1 - x0)]);
                }
            }
        }
        if let Some(nodata) = self.nodata {
            // Compared after the same narrowing the pixels went through.
            #[allow(clippy::cast_possible_truncation)]
            let nodata = nodata as f32;
            for v in &mut out {
                if *v == nodata {
                    *v = f32::NAN;
                }
            }
        }
        Ok(out)
    }
}
