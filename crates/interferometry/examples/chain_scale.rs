//! Time and peak memory of the pair chain for one image size.
//!
//! `chain_scale <lines> <samples> [seed [runs]]` prints one row of the table made
//! by `scripts/scale.sh`. The synthetic input is generated first and is not timed;
//! the memory peak is reset after it (Linux only), so it counts the inputs the
//! chain holds and everything the chain allocates.

use std::time::Instant;
use suelovivo_interferometry::{
    GeometryMap, amplitude_shift, geocode, goldstein, interferogram, resample_secondary,
};
use suelovivo_synth::Scene;

fn peak_mib() -> f64 {
    let status = std::fs::read_to_string("/proc/self/status").unwrap_or_default();
    status
        .lines()
        .find_map(|l| l.strip_prefix("VmHWM:"))
        .and_then(|v| v.split_whitespace().next()?.parse::<f64>().ok())
        .map_or(f64::NAN, |kib| kib / 1024.0)
}

fn main() {
    let mut size = std::env::args()
        .skip(1)
        .map(|a| a.parse::<usize>().expect("a number"));
    let (lines, samples) = (size.next().expect("lines"), size.next().expect("samples"));
    let seed = size.next().map_or(1, |n| n as u64);
    let runs = size.next().unwrap_or(3);
    let pair = Scene {
        lines,
        samples,
        seed,
        ..Scene::default()
    }
    .generate();
    let (reference, secondary) = (&pair.reference[0], &pair.secondary[0]);
    drop(pair.truth);
    let _ = std::fs::write("/proc/self/clear_refs", "5");

    // The shortest of the runs per stage: other work on the machine only ever
    // adds time.
    let mut seconds = [f64::INFINITY; 6];
    for _ in 0..runs {
        let mut clock = Instant::now();
        let mut stage = 0;
        let mut lap = || {
            seconds[stage] = seconds[stage].min(clock.elapsed().as_secs_f64());
            stage += 1;
            clock = Instant::now();
        };
        let map = GeometryMap::new(reference, secondary, &pair.dem, 4, 8);
        lap();
        let first = resample_secondary(reference, secondary, &map, (0.0, 0.0));
        let shift = amplitude_shift(reference, &first).unwrap_or((0.0, 0.0));
        drop(first);
        lap();
        let resampled = resample_secondary(reference, secondary, &map, shift);
        lap();
        let out = interferogram(reference, &resampled, &map, (2, 8));
        lap();
        let filtered = goldstein(&out.phase, 0.6);
        lap();
        let grid = geocode(&out, 30.0);
        lap();
        std::hint::black_box((filtered, grid));
    }

    print!(
        "| {lines}×{samples} | {:.1} |",
        (lines * samples) as f64 / 1e6
    );
    for s in &seconds {
        print!(" {s:.2} |");
    }
    println!(" {:.2} | {:.0} |", seconds.iter().sum::<f64>(), peak_mib());
}
