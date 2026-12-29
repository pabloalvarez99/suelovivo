//! `dump <file or URL> <level> <col> <row> <width> <height>`: a window as raw
//! little-endian `f32` on standard output, to compare with other readers.

use std::io::Write;
use terreno_cog::{Cog, FileSource, HttpSource, RangeSource};

fn run<S: RangeSource>(source: S, n: &[usize]) -> Result<(), Box<dyn std::error::Error>> {
    let cog = Cog::open(source)?;
    eprintln!("epsg {:?}", cog.epsg());
    for level in cog.levels() {
        eprintln!("{level:?}");
    }
    let pixels = cog.read(n[0], n[1], n[2], n[3], n[4])?;
    let bytes: Vec<u8> = pixels.iter().flat_map(|v| v.to_le_bytes()).collect();
    std::io::stdout().write_all(&bytes)?;
    Ok(())
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let [path, numbers @ ..] = args.as_slice() else {
        return Err("usage: dump <file or URL> <level> <col> <row> <width> <height>".into());
    };
    let numbers = numbers
        .iter()
        .map(|a| a.parse())
        .collect::<Result<Vec<usize>, _>>()?;
    if numbers.len() != 5 {
        return Err("expected five numbers".into());
    }
    if path.starts_with("http") {
        run(HttpSource::new(path.as_str())?, &numbers)
    } else {
        run(FileSource(path.into()), &numbers)
    }
}
