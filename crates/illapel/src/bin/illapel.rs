//! `illapel OUTPUT_DIR [CACHE_DIR]`: search, download and process the Illapel
//! pairs. The search and the terrain need no account; the radar bursts need an
//! Earthdata login in `~/.netrc`, which `curl` reads by itself.

use std::{path::PathBuf, process::ExitCode};

use suelovivo_illapel::{POINTS, Result, WINDOW, pairs, run};
use suelovivo_sar::{dem, fetch};

/// Terrain sampling, degrees (about 30 m).
const DEM_STEP: f64 = 1.0 / 3600.0;

fn main() -> ExitCode {
    match illapel() {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("illapel: {e}");
            ExitCode::FAILURE
        }
    }
}

fn illapel() -> Result<()> {
    let mut args = std::env::args_os().skip(1);
    let out: PathBuf = args
        .next()
        .ok_or("usage: illapel OUTPUT_DIR [CACHE_DIR]")?
        .into();
    let cache: PathBuf = args.next().map_or_else(|| out.join("cache"), Into::into);

    let mut records = Vec::new();
    for (latitude, longitude) in POINTS {
        records.extend(fetch::search(latitude, longitude, WINDOW.0, WINDOW.1)?);
    }
    records.sort_by(|a, b| a.data_url.cmp(&b.data_url));
    records.dedup_by(|a, b| a.data_url == b.data_url);
    for p in pairs(&records) {
        println!(
            "{} {} {} -> {}",
            p.before.direction,
            p.before.full_burst_id,
            &p.before.start_time[..10],
            &p.after.start_time[..10]
        );
    }

    let terrain = |area| Ok(dem::load(area, DEM_STEP, &cache.join("dem"))?);
    let products = run(&records, &cache.join("bursts"), &out, &terrain, &mut |m| {
        println!("{m}")
    })?;
    for p in products {
        println!(
            "{}: {:.0} % coherent",
            p.image.display(),
            p.coherent * 100.0
        );
    }
    Ok(())
}
