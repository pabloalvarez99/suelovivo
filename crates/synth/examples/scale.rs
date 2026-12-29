//! Time and peak memory of generating one pair, by image size and threads:
//! `cargo run --release -p suelovivo-synth --example scale`.
//! Each row runs in its own process, so peak memory is per size (Linux only).

use std::time::Instant;

use suelovivo_synth::Scene;

fn peak_mib() -> Option<u64> {
    let status = std::fs::read_to_string("/proc/self/status").ok()?;
    let line = status.lines().find(|l| l.starts_with("VmHWM:"))?;
    let kib: u64 = line.split_whitespace().nth(1)?.parse().ok()?;
    Some(kib / 1024)
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let args: Vec<usize> = std::env::args()
        .skip(1)
        .map(|a| a.parse())
        .collect::<Result<_, _>>()?;
    if let [lines, samples, threads] = args[..] {
        let scene = Scene {
            lines,
            samples,
            threads,
            ..Scene::default()
        };
        let start = Instant::now();
        let pair = scene.generate();
        let seconds = start.elapsed().as_secs_f64();
        assert_eq!(pair.reference.len(), 1);
        let megapixels = (lines * samples) as f64 / 1e6;
        println!(
            "| {lines} x {samples} | {megapixels:.2} | {threads} | {seconds:.2} | {:.2} | {} |",
            megapixels / seconds,
            peak_mib().map_or("?".into(), |m| m.to_string()),
        );
        return Ok(());
    }
    println!("| lines x samples | Mpx | threads | s | Mpx/s | peak MiB |");
    println!("|---|---:|---:|---:|---:|---:|");
    let me = std::env::current_exe()?;
    let sizes = [(256, 768), (512, 1536), (1024, 3072), (1500, 8192)];
    let runs = sizes
        .iter()
        .map(|&(l, s)| (l, s, 8))
        .chain([1, 2, 4, 16].iter().map(|&t| (1024, 3072, t)));
    for (lines, samples, threads) in runs {
        let status = std::process::Command::new(&me)
            .args([lines, samples, threads].map(|v: usize| v.to_string()))
            .status()?;
        if !status.success() {
            return Err("a run failed".into());
        }
    }
    Ok(())
}
