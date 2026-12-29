//! The time series available over a point and, with `--download`, the files of
//! the longest one in each direction:
//! `cargo run --release -p suelovivo-sar --example plan -- -27.37 -70.33
//! 2023-01-01 2026-01-01 [--download CACHE]`
//!
//! Listing needs no login. Downloading needs an Earthdata account in `~/.netrc`.

use std::path::Path;

use suelovivo_sar::fetch::{download, search, series};

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let (query, cache) = match args.as_slice() {
        [query @ .., flag, cache] if flag == "--download" => (query, Some(Path::new(cache))),
        query => (query, None),
    };
    let [latitude, longitude, start, end] = query else {
        return Err("usage: plan <latitude> <longitude> <start> <end> [--download CACHE]".into());
    };
    let records = search(
        latitude.parse()?,
        longitude.parse()?,
        &format!("{start}T00:00:00Z"),
        &format!("{end}T00:00:00Z"),
    )?;
    let all = series(&records);
    println!("burst         direction   dates  first       last");
    for s in &all {
        let (first, last) = (&s[0], &s[s.len() - 1]);
        println!(
            "{:<13} {:<10} {:>6}  {:.10}  {:.10}",
            first.full_burst_id,
            first.direction,
            s.len(),
            first.start_time,
            last.start_time
        );
    }
    let Some(cache) = cache else { return Ok(()) };
    for direction in ["ASCENDING", "DESCENDING"] {
        let Some(chosen) = all.iter().find(|s| s[0].direction == direction) else {
            continue;
        };
        for (n, record) in chosen.iter().enumerate() {
            eprintln!("{direction} {}/{}", n + 1, chosen.len());
            download(&record.metadata_url(), cache)?;
            download(&record.data_url, cache)?;
        }
    }
    Ok(())
}
