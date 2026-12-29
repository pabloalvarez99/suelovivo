//! Prints the ellipsoidal height at points, to compare with GPS stations:
//! `cargo run --example dem -- CACHE LAT LON [LAT LON ...]`.

use suelovivo_sar::dem::{self, Area};

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let mut args = std::env::args().skip(1);
    let cache = std::path::PathBuf::from(args.next().ok_or("missing cache directory")?);
    let numbers: Vec<f64> = args.map(|a| a.parse()).collect::<Result<_, _>>()?;
    for &[lat, lon] in numbers.as_chunks::<2>().0 {
        // A tiny area whose north-west node is the point itself.
        let area = Area {
            north: lat,
            west: lon,
            south: lat - 1e-5,
            east: lon + 1e-5,
        };
        let height = dem::load(area, 1e-5, &cache)?.height.data[0];
        println!("{lat} {lon} {height:.1}");
    }
    Ok(())
}
