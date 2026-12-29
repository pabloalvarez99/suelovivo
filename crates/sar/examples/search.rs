//! Lists the bursts over a point:
//! `cargo run -p suelovivo-sar --example search -- -31.57 -71.67 2015-08-20 2015-09-30`

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let [latitude, longitude, start, end] = args.as_slice() else {
        return Err("usage: search <latitude> <longitude> <start> <end>".into());
    };
    let records = suelovivo_sar::fetch::search(
        latitude.parse()?,
        longitude.parse()?,
        &format!("{start}T00:00:00Z"),
        &format!("{end}T00:00:00Z"),
    )?;
    for r in records {
        println!(
            "{} {:<10} track {:>3} {} {}",
            r.start_time, r.direction, r.path, r.full_burst_id, r.data_url
        );
    }
    Ok(())
}
