//! Time of a forward and inverse square transform, by size.
//!
//! `cargo run --release -p suelovivo-interferometry --example fft_scale`

use std::time::Instant;
use suelovivo_interferometry::fft::Fft;
use suelovivo_types::Complex32;

fn main() {
    println!("| size | µs, forward and inverse | ns per point and transform |");
    println!("|---|---|---|");
    for n in [32usize, 64, 128, 256, 512] {
        let fft = Fft::new(n);
        let mut z: Vec<Complex32> = (0..n * n)
            .map(|i| Complex32::new((i % 101) as f32 / 101.0, (i % 97) as f32 / 97.0))
            .collect();
        let repeats = (1 << 21) / (n * n) + 1;
        // Shortest of many: other work on the machine only ever adds time.
        let mut best = f64::INFINITY;
        for _ in 0..20 {
            let clock = Instant::now();
            for _ in 0..repeats {
                fft.square(&mut z, false);
                fft.square(&mut z, true);
            }
            best = best.min(clock.elapsed().as_secs_f64() / repeats as f64);
        }
        std::hint::black_box(&z);
        let points = (n * n) as f64;
        println!(
            "| {n}×{n} | {:.1} | {:.2} |",
            best * 1e6,
            best * 1e9 / (2.0 * points)
        );
    }
}
