//! Time to invert one point, by the number of passes:
//! `cargo run --release -p suelovivo-timeseries --example series_cost`.
//! One thread; each pass tied to the two before it.

use std::time::Instant;

use suelovivo_timeseries::{Network, Pair};

fn main() {
    println!("| passes | interferograms | µs per point |");
    println!("|---|---|---|");
    for dates in [31_usize, 61, 91] {
        let network = Network {
            days: (0..dates).map(|n| 12.0 * n as f64).collect(),
            pairs: (1..dates)
                .flat_map(|second| {
                    (second.saturating_sub(2)..second).map(move |first| Pair { first, second })
                })
                .collect(),
        };
        // Reproducible noise, so that the reweighting has work to do.
        let mut state = 1_u64;
        let mut noise = || {
            state ^= state << 13;
            state ^= state >> 7;
            state ^= state << 17;
            (state >> 40) as f64 / 16_777_216.0 - 0.5
        };
        let weights = vec![1.0; network.pairs.len()];
        let observations: Vec<Vec<f64>> = (0..200)
            .map(|_| network.pairs.iter().map(|_| 0.004 * noise()).collect())
            .collect();
        // The shortest of three runs: other work only ever adds time.
        let best = (0..3)
            .map(|_| {
                let start = Instant::now();
                for o in &observations {
                    std::hint::black_box(network.invert(o, &weights));
                }
                start.elapsed().as_secs_f64()
            })
            .fold(f64::INFINITY, f64::min);
        println!(
            "| {dates} | {} | {:.0} |",
            network.pairs.len(),
            best / observations.len() as f64 * 1e6
        );
    }
}
