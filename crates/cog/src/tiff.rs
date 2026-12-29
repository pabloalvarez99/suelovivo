//! TIFF and BigTIFF directories.

use crate::decode::Sample;
use crate::{Error, GeoTransform, Level, RangeSource};

pub(crate) struct Image {
    pub width: usize,
    pub height: usize,
    pub tile_width: usize,
    pub tile_height: usize,
    pub offsets: Vec<u64>,
    pub lengths: Vec<usize>,
    pub sample: Sample,
    pub deflate: bool,
    pub predictor: u16,
    pub little_endian: bool,
}

pub(crate) struct Header {
    pub images: Vec<Image>,
    pub levels: Vec<Level>,
    pub epsg: Option<u16>,
    pub nodata: Option<f64>,
}

/// Cloud-optimized files keep their directories at the front, so one request
/// for this much usually covers the whole header.
const HEAD: usize = 1 << 16;

/// Serves header reads from the first block of the file.
struct Head<'a, S> {
    source: &'a S,
    bytes: Vec<u8>,
}

impl<S: RangeSource> RangeSource for Head<'_, S> {
    fn read(&self, offset: u64, len: usize) -> Result<Vec<u8>, Error> {
        let inside = usize::try_from(offset)
            .ok()
            .and_then(|start| self.bytes.get(start..start.checked_add(len)?));
        match inside {
            Some(bytes) => Ok(bytes.to_vec()),
            None => self.source.read(offset, len),
        }
    }
}

/// No real file needs more; these bound what a hostile one can allocate.
const MAX_DIRECTORIES: usize = 32;
const MAX_ENTRIES: u64 = 512;
const MAX_VALUE_BYTES: u64 = 1 << 26;
const MAX_TILE_SIDE: u64 = 8192;

struct Reader<'a, S> {
    source: &'a S,
    little: bool,
    big: bool,
}

struct Entry {
    tag: u16,
    kind: u16,
    data: Vec<u8>,
}

fn uint(bytes: &[u8], little: bool) -> u64 {
    let fold = |acc: u64, &b: &u8| (acc << 8) | u64::from(b);
    if little {
        bytes.iter().rev().fold(0, fold)
    } else {
        bytes.iter().fold(0, fold)
    }
}

impl<S: RangeSource> Reader<'_, S> {
    fn read_uint(&self, offset: u64, len: usize) -> Result<u64, Error> {
        Ok(uint(&self.source.read(offset, len)?, self.little))
    }

    /// Entries of the directory at `offset` and the offset of the next one.
    fn directory(&self, offset: u64) -> Result<(Vec<Entry>, u64), Error> {
        let (count_len, entry_len, word) = if self.big { (8, 20, 8) } else { (2, 12, 4) };
        let count = self.read_uint(offset, count_len)?;
        if count == 0 || count > MAX_ENTRIES {
            return Err(Error::Malformed("directory size"));
        }
        let body_len = count as usize * entry_len + word;
        let start = offset
            .checked_add(count_len as u64)
            .ok_or(Error::Truncated)?;
        let body = self.source.read(start, body_len)?;
        let mut entries = Vec::with_capacity(count as usize);
        for raw in body[..body_len - word].chunks_exact(entry_len) {
            let tag = uint(&raw[0..2], self.little) as u16;
            let kind = uint(&raw[2..4], self.little) as u16;
            let Some(size) = type_size(kind) else {
                continue;
            };
            let n = uint(&raw[4..4 + word], self.little);
            let bytes = n
                .checked_mul(size)
                .filter(|&b| b <= MAX_VALUE_BYTES)
                .ok_or(Error::Malformed("value size"))? as usize;
            let inline = &raw[4 + word..];
            // Only the tags this reader looks at are worth a request.
            if !WANTED.contains(&tag) {
                continue;
            }
            let data = if bytes <= word {
                inline[..bytes].to_vec()
            } else {
                self.source.read(uint(inline, self.little), bytes)?
            };
            entries.push(Entry { tag, kind, data });
        }
        Ok((entries, uint(&body[body_len - word..], self.little)))
    }

    fn integers(&self, entry: &Entry) -> Result<Vec<u64>, Error> {
        if !matches!(entry.kind, 1 | 3 | 4 | 13 | 16 | 18) {
            return Err(Error::Malformed("integer tag type"));
        }
        let size = type_size(entry.kind).unwrap_or(1) as usize;
        Ok(entry
            .data
            .chunks_exact(size)
            .map(|c| uint(c, self.little))
            .collect())
    }

    fn doubles(&self, entry: &Entry) -> Result<Vec<f64>, Error> {
        if entry.kind != 12 {
            return Err(Error::Malformed("double tag type"));
        }
        Ok(entry
            .data
            .as_chunks::<8>()
            .0
            .iter()
            .map(|c| f64::from_bits(uint(c, self.little)))
            .collect())
    }
}

fn type_size(kind: u16) -> Option<u64> {
    match kind {
        1 | 2 | 6 | 7 => Some(1),
        3 | 8 => Some(2),
        4 | 9 | 11 | 13 => Some(4),
        5 | 10 | 12 | 16..=18 => Some(8),
        _ => None,
    }
}

const SUBFILE_TYPE: u16 = 254;
const WIDTH: u16 = 256;
const HEIGHT: u16 = 257;
const BITS: u16 = 258;
const COMPRESSION: u16 = 259;
const SAMPLES: u16 = 277;
const PREDICTOR: u16 = 317;
const TILE_WIDTH: u16 = 322;
const TILE_HEIGHT: u16 = 323;
const TILE_OFFSETS: u16 = 324;
const TILE_LENGTHS: u16 = 325;
const SAMPLE_FORMAT: u16 = 339;
const PIXEL_SCALE: u16 = 33550;
const TIEPOINT: u16 = 33922;
const GEO_KEYS: u16 = 34735;
const NODATA: u16 = 42113;

const WANTED: [u16; 16] = [
    SUBFILE_TYPE,
    WIDTH,
    HEIGHT,
    BITS,
    COMPRESSION,
    SAMPLES,
    PREDICTOR,
    TILE_WIDTH,
    TILE_HEIGHT,
    TILE_OFFSETS,
    TILE_LENGTHS,
    SAMPLE_FORMAT,
    PIXEL_SCALE,
    TIEPOINT,
    GEO_KEYS,
    NODATA,
];

pub(crate) fn parse<S: RangeSource>(source: &S) -> Result<Header, Error> {
    let source = &Head {
        source,
        bytes: source.read_up_to(0, HEAD)?,
    };
    let start = source.read(0, 8)?;
    let little = match &start[0..2] {
        b"II" => true,
        b"MM" => false,
        _ => return Err(Error::Malformed("byte order mark")),
    };
    let mut reader = Reader {
        source,
        little,
        big: false,
    };
    let mut next = match uint(&start[2..4], little) {
        42 => uint(&start[4..8], little),
        43 => {
            reader.big = true;
            reader.read_uint(8, 8)?
        }
        _ => return Err(Error::Malformed("version")),
    };

    let mut images = Vec::new();
    let mut geo: Option<(Vec<f64>, Vec<f64>, bool)> = None;
    let mut epsg = None;
    let mut nodata = None;
    let mut seen = 0;
    while next != 0 {
        seen += 1;
        if seen > MAX_DIRECTORIES {
            return Err(Error::Malformed("too many directories"));
        }
        let (entries, following) = reader.directory(next)?;
        next = following;
        let find = |tag| entries.iter().find(|e| e.tag == tag);
        let scalar = |tag, default: Option<u64>| -> Result<u64, Error> {
            match find(tag) {
                Some(e) => reader
                    .integers(e)?
                    .first()
                    .copied()
                    .ok_or(Error::Malformed("empty tag")),
                None => default.ok_or(Error::Malformed("missing tag")),
            }
        };
        // Bit 2 marks transparency masks, which are not pixel data.
        if scalar(SUBFILE_TYPE, Some(0))? & 4 != 0 {
            continue;
        }
        if scalar(SAMPLES, Some(1))? != 1 {
            return Err(Error::Unsupported("more than one band"));
        }
        if find(TILE_OFFSETS).is_none() {
            return Err(Error::Unsupported("striped layout"));
        }
        let width = scalar(WIDTH, None)?;
        let height = scalar(HEIGHT, None)?;
        let tile_width = scalar(TILE_WIDTH, None)?;
        let tile_height = scalar(TILE_HEIGHT, None)?;
        if width == 0 || height == 0 || width > 1 << 24 || height > 1 << 24 {
            return Err(Error::Malformed("image size"));
        }
        if !(1..=MAX_TILE_SIDE).contains(&tile_width) || !(1..=MAX_TILE_SIDE).contains(&tile_height)
        {
            return Err(Error::Malformed("tile size"));
        }
        let sample = Sample::new(scalar(SAMPLE_FORMAT, Some(1))?, scalar(BITS, Some(1))?)?;
        let deflate = match scalar(COMPRESSION, Some(1))? {
            1 => false,
            8 | 32946 => true,
            _ => return Err(Error::Unsupported("compression")),
        };
        let predictor = scalar(PREDICTOR, Some(1))?;
        if !(1..=3).contains(&predictor) || (predictor == 3 && !sample.is_float()) {
            return Err(Error::Unsupported("predictor"));
        }
        let tiles = width.div_ceil(tile_width) * height.div_ceil(tile_height);
        let list = |tag| -> Result<Vec<u64>, Error> {
            let values = reader.integers(find(tag).ok_or(Error::Malformed("missing tag"))?)?;
            if values.len() as u64 != tiles {
                return Err(Error::Malformed("tile count"));
            }
            Ok(values)
        };
        let lengths = list(TILE_LENGTHS)?;
        if lengths.iter().any(|&l| l > MAX_VALUE_BYTES * 8) {
            return Err(Error::Malformed("tile length"));
        }

        if images.is_empty() {
            let mut point = false;
            if let Some(e) = find(GEO_KEYS) {
                for key in reader.integers(e)?.as_chunks::<4>().0.iter().skip(1) {
                    let (id, location, value) = (key[0], key[1], key[3]);
                    if location != 0 {
                        continue;
                    }
                    match id {
                        1025 => point = value == 2,
                        2048 | 3072 => epsg = u16::try_from(value).ok().filter(|&v| v != 32767),
                        _ => {}
                    }
                }
            }
            if let (Some(s), Some(t)) = (find(PIXEL_SCALE), find(TIEPOINT)) {
                geo = Some((reader.doubles(s)?, reader.doubles(t)?, point));
            }
            if let Some(e) = find(NODATA) {
                nodata = std::str::from_utf8(&e.data)
                    .ok()
                    .and_then(|t| t.trim_matches(['\0', ' ']).parse().ok());
            }
        }

        images.push(Image {
            width: width as usize,
            height: height as usize,
            tile_width: tile_width as usize,
            tile_height: tile_height as usize,
            offsets: list(TILE_OFFSETS)?,
            lengths: lengths.into_iter().map(|l| l as usize).collect(),
            sample,
            deflate,
            predictor: predictor as u16,
            little_endian: little,
        });
    }
    let full = images.first().ok_or(Error::Malformed("no image"))?;
    let base = match geo {
        Some((scale, tie, point)) => {
            if scale.len() < 2 || tie.len() < 6 || !(scale[0] > 0.0 && scale[1] > 0.0) {
                return Err(Error::Malformed("georeference"));
            }
            // With "pixel is point" the tie point names a pixel centre.
            let shift = if point { 0.5 } else { 0.0 };
            GeoTransform {
                x0: tie[3] - (tie[0] + shift) * scale[0],
                y0: tie[4] + (tie[1] + shift) * scale[1],
                dx: scale[0],
                dy: scale[1],
            }
        }
        None => GeoTransform {
            x0: 0.0,
            y0: 0.0,
            dx: 1.0,
            dy: 1.0,
        },
    };
    let levels = images
        .iter()
        .map(|i| Level {
            width: i.width,
            height: i.height,
            transform: GeoTransform {
                dx: base.dx * full.width as f64 / i.width as f64,
                dy: base.dy * full.height as f64 / i.height as f64,
                ..base
            },
        })
        .collect();
    Ok(Header {
        images,
        levels,
        epsg,
        nodata,
    })
}
