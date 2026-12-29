//! From compressed tile bytes to `f32` pixels.

use crate::Error;
use crate::tiff::Image;

#[derive(Clone, Copy)]
pub(crate) enum Sample {
    U8,
    I8,
    U16,
    I16,
    U32,
    I32,
    F32,
    F64,
}

impl Sample {
    pub fn new(format: u64, bits: u64) -> Result<Self, Error> {
        Ok(match (format, bits) {
            (1, 8) => Self::U8,
            (2, 8) => Self::I8,
            (1, 16) => Self::U16,
            (2, 16) => Self::I16,
            (1, 32) => Self::U32,
            (2, 32) => Self::I32,
            (3, 32) => Self::F32,
            (3, 64) => Self::F64,
            _ => return Err(Error::Unsupported("sample type")),
        })
    }

    pub fn bytes(self) -> usize {
        match self {
            Self::U8 | Self::I8 => 1,
            Self::U16 | Self::I16 => 2,
            Self::U32 | Self::I32 | Self::F32 => 4,
            Self::F64 => 8,
        }
    }

    pub fn is_float(self) -> bool {
        matches!(self, Self::F32 | Self::F64)
    }

    /// `bits` holds the sample already assembled into an integer.
    fn value(self, bits: u64) -> f32 {
        match self {
            Self::U8 => f32::from(bits as u8),
            Self::I8 => f32::from(bits as u8 as i8),
            Self::U16 => f32::from(bits as u16),
            Self::I16 => f32::from(bits as u16 as i16),
            Self::U32 => bits as u32 as f32,
            Self::I32 => bits as u32 as i32 as f32,
            Self::F32 => f32::from_bits(bits as u32),
            Self::F64 => f64::from_bits(bits) as f32,
        }
    }
}

pub(crate) fn tile(image: &Image, raw: &[u8]) -> Result<Vec<f32>, Error> {
    let size = image.sample.bytes();
    let pixels = image.tile_width * image.tile_height;
    let expected = pixels * size;
    let mut bytes = if image.deflate {
        miniz_oxide::inflate::decompress_to_vec_zlib_with_limit(raw, expected)
            .map_err(|_| Error::Malformed("deflate stream"))?
    } else {
        raw.to_vec()
    };
    if bytes.len() != expected {
        return Err(Error::Malformed("tile size after decompression"));
    }
    let mut out = Vec::with_capacity(pixels);
    for row in bytes.chunks_exact_mut(image.tile_width * size) {
        match image.predictor {
            // Floating point: bytes are differenced across the row, and the
            // row stores all most significant bytes first, then the next ones.
            3 => {
                for i in 1..row.len() {
                    row[i] = row[i].wrapping_add(row[i - 1]);
                }
                for x in 0..image.tile_width {
                    let bits = (0..size).fold(0u64, |acc, b| {
                        (acc << 8) | u64::from(row[b * image.tile_width + x])
                    });
                    out.push(image.sample.value(bits));
                }
            }
            predictor => {
                let mask = u64::MAX >> (64 - 8 * size);
                let mut previous = 0u64;
                for c in row.chunks_exact(size) {
                    let fold = |acc: u64, &b: &u8| (acc << 8) | u64::from(b);
                    let mut bits = if image.little_endian {
                        c.iter().rev().fold(0, fold)
                    } else {
                        c.iter().fold(0, fold)
                    };
                    if predictor == 2 {
                        bits = bits.wrapping_add(previous) & mask;
                        previous = bits;
                    }
                    out.push(image.sample.value(bits));
                }
            }
        }
    }
    Ok(out)
}
