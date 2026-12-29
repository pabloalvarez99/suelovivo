//! Our MIDAS velocities next to the ones NGL publishes, on the same span:
//! `cargo run --release -p suelovivo-gps --example compare -- TENV3_DIR
//! steps.txt midas.IGS.txt STATION...`
//!
//! Files: `https://geodesy.unr.edu/gps_timeseries/IGS20/tenv3/IGS20/X.tenv3`,
//! `https://geodesy.unr.edu/NGLStationPages/steps.txt` and
//! `https://geodesy.unr.edu/velocities/midas.IGS.txt`.

use suelovivo_gps::{midas, parse_steps, parse_tenv3};

/// Modified Julian Date of a decimal year, good to about a day.
fn day(year: f64) -> i64 {
    (51_544.0 + (year - 2000.0) * 365.25).round() as i64
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let [dir, steps, published, stations @ ..] = args.as_slice() else {
        return Err("usage: compare TENV3_DIR STEPS MIDAS STATION...".into());
    };
    let steps = std::fs::read_to_string(steps)?;
    let published = std::fs::read_to_string(published)?;
    println!("station  mm/yr: ours (sigma) | NGL (sigma), east north up");
    for station in stations {
        let row: Vec<&str> = published
            .lines()
            .map(|l| l.split_whitespace().collect::<Vec<_>>())
            .find(|f| f.first() == Some(&station.as_str()))
            .ok_or("station not in the MIDAS file")?;
        let number = |i: usize| -> Result<f64, Box<dyn std::error::Error>> {
            Ok(row.get(i).ok_or("short MIDAS row")?.parse()?)
        };
        let (first, last) = (day(number(2)?), day(number(3)?));
        let mut series = parse_tenv3(&std::fs::read_to_string(format!("{dir}/{station}.tenv3"))?)?;
        series.retain(|p| (first - 1..=last + 1).contains(&p.day));
        let ours = midas(&series, &parse_steps(&steps, station)).ok_or("series too short")?;
        print!("{station} ({} days)", series.len());
        for k in 0..3 {
            print!(
                "  {:6.2} ({:.2}) | {:6.2} ({:.2})",
                1000.0 * ours.rate[k],
                1000.0 * ours.sigma[k],
                1000.0 * number(8 + k)?,
                1000.0 * number(11 + k)?,
            );
        }
        println!();
    }
    Ok(())
}
