//! The uncompressed, striped, little-endian complex TIFF of SLC measurements.

use std::{
    fs::File,
    io::{Read, Seek, SeekFrom, Write},
    path::Path,
};

use suelovivo_types::{Complex32, Raster, Slc};

use crate::{
    Error, Result,
    annotation::{Annotation, Burst},
};

struct Layout {
    width: usize,
    height: usize,
    rows_per_strip: usize,
    strips: Vec<u64>,
    /// Complex float instead of complex 16-bit integers.
    float: bool,
}

const SHORT: u16 = 3;
const LONG: u16 = 4;
/// Above any burst or swath; bounds what a hostile header can make us allocate.
const MAX_SIDE: usize = 1 << 17;

fn read_at(file: &mut File, offset: u64, length: usize) -> Result<Vec<u8>> {
    let size = file.metadata()?.len();
    if offset.saturating_add(length as u64) > size {
        return Err(Error::format("TIFF points past the end of the file"));
    }
    file.seek(SeekFrom::Start(offset))?;
    let mut buffer = vec![0; length];
    file.read_exact(&mut buffer)?;
    Ok(buffer)
}

fn u16_at(b: &[u8], i: usize) -> u16 {
    u16::from_le_bytes([b[i], b[i + 1]])
}

fn u32_at(b: &[u8], i: usize) -> u32 {
    u32::from_le_bytes([b[i], b[i + 1], b[i + 2], b[i + 3]])
}

fn layout(file: &mut File) -> Result<Layout> {
    let header = read_at(file, 0, 8)?;
    if header[..4] != [b'I', b'I', 42, 0] {
        return Err(Error::format("not a little-endian classic TIFF"));
    }
    let directory = u64::from(u32_at(&header, 4));
    let count = usize::from(u16_at(&read_at(file, directory, 2)?, 0));
    let entries = read_at(file, directory + 2, count * 12)?;
    let (mut width, mut height, mut rows_per_strip) = (0, 0, usize::MAX);
    let (mut bits, mut compression, mut samples, mut format) = (1, 1, 1, 1);
    let mut strips = Vec::new();
    for entry in entries.as_chunks::<12>().0 {
        let (tag, kind) = (u16_at(entry, 0), u16_at(entry, 2));
        let n = u32_at(entry, 4) as usize;
        let size = match kind {
            SHORT => 2,
            LONG => 4,
            _ => continue,
        };
        if n > MAX_SIDE {
            return Err(Error::format("TIFF tag is implausibly long"));
        }
        let inline = n * size <= 4;
        let data = if inline {
            entry[8..12].to_vec()
        } else {
            read_at(file, u64::from(u32_at(entry, 8)), n * size)?
        };
        let values: Vec<u64> = (0..n)
            .map(|i| match kind {
                SHORT => u64::from(u16_at(&data, 2 * i)),
                _ => u64::from(u32_at(&data, 4 * i)),
            })
            .collect();
        let Some(&first) = values.first() else {
            continue;
        };
        match tag {
            256 => width = first as usize,
            257 => height = first as usize,
            258 => bits = first,
            259 => compression = first,
            273 => strips = values,
            277 => samples = first,
            278 => rows_per_strip = first as usize,
            339 => format = first,
            _ => {}
        }
    }
    let float = match (format, bits) {
        (5, 32) => false,
        (6, 64) => true,
        _ => return Err(Error::format("TIFF samples are not complex")),
    };
    if compression != 1 || samples != 1 {
        return Err(Error::format("TIFF must be uncompressed, one band"));
    }
    if width == 0 || height == 0 || width > MAX_SIDE || height > MAX_SIDE || rows_per_strip == 0 {
        return Err(Error::format("TIFF size is implausible"));
    }
    let rows_per_strip = rows_per_strip.min(height);
    if strips.len() != height.div_ceil(rows_per_strip) {
        return Err(Error::format("TIFF strip table does not match its size"));
    }
    Ok(Layout {
        width,
        height,
        rows_per_strip,
        strips,
        float,
    })
}

fn read_rows(file: &mut File, t: &Layout, first: usize, lines: usize) -> Result<Raster<Complex32>> {
    if first.checked_add(lines).is_none_or(|end| end > t.height) {
        return Err(Error::format("rows outside the image"));
    }
    let pixel = if t.float { 8 } else { 4 };
    let row_bytes = t.width * pixel;
    let mut data = Vec::new();
    for row in first..first + lines {
        let offset =
            t.strips[row / t.rows_per_strip] + ((row % t.rows_per_strip) * row_bytes) as u64;
        let bytes = read_at(file, offset, row_bytes)?;
        data.extend(bytes.chunks_exact(pixel).map(|p| {
            if t.float {
                Complex32::new(f32::from_bits(u32_at(p, 0)), f32::from_bits(u32_at(p, 4)))
            } else {
                Complex32::new(
                    f32::from(u16_at(p, 0) as i16),
                    f32::from(u16_at(p, 2) as i16),
                )
            }
        }));
    }
    Ok(Raster {
        width: t.width,
        height: lines,
        data,
    })
}

/// Reads `lines` rows starting at `first`.
pub fn read(path: &Path, first: usize, lines: usize) -> Result<Raster<Complex32>> {
    let mut file = File::open(path)?;
    let t = layout(&mut file)?;
    read_rows(&mut file, &t, first, lines)
}

/// Reads burst `index` from a measurement TIFF: either a single burst, as ASF
/// serves them, or a whole swath. Samples the annotation flags as invalid are
/// set to exactly zero, which means "no data" downstream.
pub fn read_burst(path: &Path, annotation: &Annotation, index: usize) -> Result<Slc> {
    let (geometry, tops) = annotation.burst(index)?;
    let mut file = File::open(path)?;
    let t = layout(&mut file)?;
    if t.width != annotation.samples_per_burst {
        return Err(Error::format("TIFF width differs from the annotation"));
    }
    let lines = annotation.lines_per_burst;
    let first = if t.height == lines { 0 } else { index * lines };
    let mut samples = read_rows(&mut file, &t, first, lines)?;
    mask_invalid(&mut samples, &annotation.bursts[index])?;
    Ok(Slc {
        samples,
        geometry,
        tops: Some(tops),
    })
}

fn mask_invalid(image: &mut Raster<Complex32>, burst: &Burst) -> Result<()> {
    if burst.first_valid.len() != image.height || burst.last_valid.len() != image.height {
        return Err(Error::format("validity table does not match the burst"));
    }
    let width = image.width;
    let rows = image.data.chunks_mut(width);
    for (row, (&first, &last)) in rows.zip(burst.first_valid.iter().zip(&burst.last_valid)) {
        // A negative entry marks a line with nothing valid.
        let valid = match (usize::try_from(first), usize::try_from(last)) {
            (Ok(a), Ok(b)) if a <= b && a < width => a..(b + 1).min(width),
            _ => 0..0,
        };
        row[..valid.start].fill(Complex32::default());
        row[valid.end..].fill(Complex32::default());
    }
    Ok(())
}

/// Writes a complex float TIFF in a single strip.
pub fn write(path: &Path, image: &Raster<Complex32>) -> Result<()> {
    let bytes = image.data.len() * 8;
    let too_big = || Error::format("image too large for a classic TIFF");
    if image.data.len() != image.width * image.height {
        return Err(Error::format("raster size does not match its data"));
    }
    let bytes = u32::try_from(bytes).map_err(|_| too_big())?;
    let directory = bytes.checked_add(8).ok_or_else(too_big)?;
    let mut out = std::io::BufWriter::new(File::create(path)?);
    out.write_all(&[b'I', b'I', 42, 0])?;
    out.write_all(&directory.to_le_bytes())?;
    for s in &image.data {
        out.write_all(&s.re.to_le_bytes())?;
        out.write_all(&s.im.to_le_bytes())?;
    }
    let tags: [(u16, u32); 9] = [
        (256, image.width as u32),
        (257, image.height as u32),
        (258, 64),
        (259, 1),
        (273, 8),
        (277, 1),
        (278, image.height as u32),
        (279, bytes),
        (339, 6),
    ];
    out.write_all(&(tags.len() as u16).to_le_bytes())?;
    for (tag, value) in tags {
        out.write_all(&tag.to_le_bytes())?;
        out.write_all(&LONG.to_le_bytes())?;
        out.write_all(&1u32.to_le_bytes())?;
        out.write_all(&value.to_le_bytes())?;
    }
    out.write_all(&0u32.to_le_bytes())?;
    out.flush()?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn scratch(name: &str) -> std::path::PathBuf {
        std::env::temp_dir().join(format!("suelovivo-tiff-{}-{name}", std::process::id()))
    }

    #[test]
    fn reads_back_rows_it_wrote() {
        let image = Raster {
            width: 3,
            height: 4,
            data: (0..12).map(|i| Complex32::new(i as f32, -0.5)).collect(),
        };
        let path = scratch("float");
        write(&path, &image).unwrap();
        assert_eq!(read(&path, 0, 4).unwrap(), image);
        assert_eq!(read(&path, 2, 1).unwrap().data, image.data[6..9]);
        assert!(read(&path, 3, 2).is_err());
        std::fs::remove_file(path).unwrap();
    }

    #[test]
    fn zeroes_what_the_annotation_calls_invalid() {
        let mut image = Raster {
            width: 4,
            height: 3,
            data: vec![Complex32::new(1.0, 1.0); 12],
        };
        let mut burst = Burst {
            azimuth_time: 0.0,
            first_valid: vec![-1, 1, 0],
            last_valid: vec![-1, 2, 9],
        };
        mask_invalid(&mut image, &burst).unwrap();
        let kept: Vec<u8> = image.data.iter().map(|s| u8::from(s.re != 0.0)).collect();
        assert_eq!(kept, [0, 0, 0, 0, 0, 1, 1, 0, 1, 1, 1, 1]);
        burst.first_valid.pop();
        assert!(mask_invalid(&mut image, &burst).is_err());
    }

    /// The layout ESA uses: `CInt16`, several strips, strip table out of line.
    #[test]
    fn reads_striped_complex_integers() {
        let mut file = vec![b'I', b'I', 42, 0, 0, 0, 0, 0];
        let mut strips = Vec::new();
        for row in 0..3i16 {
            strips.push(file.len() as u32);
            for v in [row, -row, 100 + row, -32768] {
                file.extend(v.to_le_bytes());
            }
        }
        let table = file.len() as u32;
        for s in &strips {
            file.extend(s.to_le_bytes());
        }
        let directory = file.len() as u32;
        file[4..8].copy_from_slice(&directory.to_le_bytes());
        let tags: [(u16, u16, u32, u32); 7] = [
            (256, SHORT, 1, 2),
            (257, SHORT, 1, 3),
            (258, SHORT, 1, 32),
            (259, SHORT, 1, 1),
            (273, LONG, 3, table),
            (278, SHORT, 1, 1),
            (339, SHORT, 1, 5),
        ];
        file.extend((tags.len() as u16).to_le_bytes());
        for (tag, kind, n, value) in tags {
            file.extend(tag.to_le_bytes());
            file.extend(kind.to_le_bytes());
            file.extend(n.to_le_bytes());
            file.extend(value.to_le_bytes());
        }
        let path = scratch("int");
        std::fs::write(&path, &file).unwrap();
        let got = read(&path, 1, 2).unwrap();
        assert_eq!(got.data[0], Complex32::new(1.0, -1.0));
        assert_eq!(got.data[3], Complex32::new(102.0, -32768.0));
        std::fs::write(&path, &file[..20]).unwrap();
        assert!(read(&path, 0, 1).is_err());
        std::fs::remove_file(path).unwrap();
    }
}
