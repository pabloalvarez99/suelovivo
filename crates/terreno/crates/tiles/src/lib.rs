//! Compact terrain tiles.
//!
//! Heights are rounded to a chosen step, each one is predicted from its left,
//! upper and upper-left neighbours, and the residuals are stored as variable
//! length integers compressed with zlib. The error is at most half a step.
//!
//! Layout, little-endian: `b"TRT1"`, `u32 width`, `u32 height`, `f32 offset`,
//! `f32 step`, then the compressed residuals.

use std::fmt;

#[derive(Debug, PartialEq, Eq)]
pub enum Error {
    BadInput(&'static str),
    Corrupt(&'static str),
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::BadInput(why) => write!(f, "cannot encode: {why}"),
            Self::Corrupt(why) => write!(f, "corrupt tile: {why}"),
        }
    }
}

impl std::error::Error for Error {}

/// A decoded tile, row by row in the order it was given. Missing data is `NaN`.
#[derive(Debug)]
pub struct Tile {
    pub width: usize,
    pub height: usize,
    pub values: Vec<f32>,
}

const MAX_PIXELS: usize = 1 << 26;
/// Quantized values stay well inside `i32` so that predictions cannot overflow.
const MAX_LEVEL: i64 = 1 << 28;

/// Stored value: 0 is missing, `k + 1` is `offset + k * step`.
fn predict(q: &[i64], i: usize, width: usize) -> i64 {
    let (x, y) = (i % width, i / width);
    match (x, y) {
        (0, 0) => 0,
        (_, 0) => q[i - 1],
        (0, _) => q[i - width],
        _ => q[i - 1] + q[i - width] - q[i - width - 1],
    }
}

/// # Errors
/// If the sizes disagree, the step is not positive, or the range of values is
/// too wide for the step.
pub fn encode(values: &[f32], width: usize, step: f32) -> Result<Vec<u8>, Error> {
    if width == 0 || values.is_empty() || !values.len().is_multiple_of(width) {
        return Err(Error::BadInput("size"));
    }
    if values.len() > MAX_PIXELS {
        return Err(Error::BadInput("too large"));
    }
    if !(step.is_finite() && step > 0.0) {
        return Err(Error::BadInput("step"));
    }
    let offset = values
        .iter()
        .copied()
        .filter(|v| v.is_finite())
        .fold(f32::INFINITY, f32::min);
    let offset = if offset.is_finite() { offset } else { 0.0 };
    let mut q = Vec::with_capacity(values.len());
    let mut bytes = Vec::with_capacity(values.len());
    for (i, &v) in values.iter().enumerate() {
        let level = if v.is_finite() {
            let k = ((f64::from(v) - f64::from(offset)) / f64::from(step)).round();
            if k >= MAX_LEVEL as f64 {
                return Err(Error::BadInput("range too wide for the step"));
            }
            k as i64 + 1
        } else {
            0
        };
        q.push(level);
        let residual = level - predict(&q, i, width);
        let mut z = ((residual << 1) ^ (residual >> 63)) as u64;
        while z >= 0x80 {
            bytes.push(z as u8 | 0x80);
            z >>= 7;
        }
        bytes.push(z as u8);
    }
    let height = values.len() / width;
    let mut out = b"TRT1".to_vec();
    out.extend_from_slice(&(width as u32).to_le_bytes());
    out.extend_from_slice(&(height as u32).to_le_bytes());
    out.extend_from_slice(&offset.to_le_bytes());
    out.extend_from_slice(&step.to_le_bytes());
    out.extend(miniz_oxide::deflate::compress_to_vec_zlib(&bytes, 9));
    Ok(out)
}

/// # Errors
/// If the bytes are not a whole, consistent tile.
pub fn decode(tile: &[u8]) -> Result<Tile, Error> {
    let header = tile.get(..20).ok_or(Error::Corrupt("short"))?;
    if &header[..4] != b"TRT1" {
        return Err(Error::Corrupt("magic"));
    }
    let word = |at: usize| [header[at], header[at + 1], header[at + 2], header[at + 3]];
    let width = u32::from_le_bytes(word(4)) as usize;
    let height = u32::from_le_bytes(word(8)) as usize;
    let offset = f32::from_le_bytes(word(12));
    let step = f32::from_le_bytes(word(16));
    let pixels = width
        .checked_mul(height)
        .filter(|&n| n > 0 && n <= MAX_PIXELS)
        .ok_or(Error::Corrupt("size"))?;
    if !offset.is_finite() || !(step.is_finite() && step > 0.0) {
        return Err(Error::Corrupt("scale"));
    }
    // A level needs at most five bytes.
    let bytes = miniz_oxide::inflate::decompress_to_vec_zlib_with_limit(&tile[20..], pixels * 5)
        .map_err(|_| Error::Corrupt("stream"))?;
    let mut bytes = bytes.iter();
    let mut q: Vec<i64> = Vec::with_capacity(pixels);
    let mut values = Vec::with_capacity(pixels);
    for i in 0..pixels {
        let mut z = 0u64;
        let mut shift = 0;
        loop {
            let &b = bytes.next().ok_or(Error::Corrupt("missing values"))?;
            z |= u64::from(b & 0x7f) << shift;
            if b < 0x80 {
                break;
            }
            shift += 7;
            if shift > 28 {
                return Err(Error::Corrupt("integer too long"));
            }
        }
        let residual = (z >> 1) as i64 ^ -((z & 1) as i64);
        let level = predict(&q, i, width) + residual;
        if !(0..=MAX_LEVEL).contains(&level) {
            return Err(Error::Corrupt("value out of range"));
        }
        q.push(level);
        values.push(if level == 0 {
            f32::NAN
        } else {
            (f64::from(offset) + (level - 1) as f64 * f64::from(step)) as f32
        });
    }
    if bytes.next().is_some() {
        return Err(Error::Corrupt("trailing data"));
    }
    Ok(Tile {
        width,
        height,
        values,
    })
}
