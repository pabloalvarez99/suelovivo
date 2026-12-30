//! Wrapped interferograms to rates: what cannot be known must not read as still.
//! Phase stacks without a radar simulation: 8 dates every 60 days, each tied to
//! the two before it, a little noise per interferogram.

use std::f64::consts::{PI, TAU};
use suelovivo_timeseries::{Closure, Network, Pair, Series, invert_wrapped};
use suelovivo_types::Raster;

const SIDE: usize = 64;
const WAVELENGTH: f64 = 0.055_465_76;

fn network() -> Network {
    Network {
        days: (0..8).map(|d| 60.0 * f64::from(d)).collect(),
        pairs: (1..8_usize)
            .flat_map(|second| {
                (second.saturating_sub(2)..second).map(move |first| Pair { first, second })
            })
            .collect(),
    }
}

/// `cycles(x, y)` of phase gained from one date to the next, coherence `quality(x, y)`,
/// and the left fifth of the grid known to be still.
fn solve(cycles: impl Fn(f64, f64) -> f64, quality: impl Fn(f64, f64) -> f32) -> (Series, Closure) {
    let network = network();
    let mut state = 0x9e37_79b9_7f4a_7c15_u64;
    let mut noise = move || {
        state ^= state << 13;
        state ^= state >> 7;
        state ^= state << 17;
        (state >> 40) as f64 / 16_777_216.0 - 0.5
    };
    let grid = |f: &mut dyn FnMut(f64, f64) -> f32| Raster {
        width: SIDE,
        height: SIDE,
        data: (0..SIDE * SIDE)
            .map(|k| f((k % SIDE) as f64, (k / SIDE) as f64))
            .collect(),
    };
    let mut phase = Vec::new();
    let mut coherence = Vec::new();
    for pair in &network.pairs {
        let steps = (pair.second - pair.first) as f64;
        coherence.push(grid(&mut |x, y| quality(x, y)));
        phase.push(grid(&mut |x, y| {
            let good = quality(x, y) > 0.5;
            let v = if good {
                TAU * cycles(x, y) * steps + 0.3 * noise()
            } else {
                TAU * noise()
            };
            (v - TAU * ((v + PI) / TAU).floor()) as f32
        }));
    }
    let still: Vec<bool> = (0..SIDE * SIDE).map(|k| k % SIDE < SIDE / 5).collect();
    invert_wrapped(&network, &phase, &coherence, WAVELENGTH, &still)
}

/// m/year toward the satellite of ground gaining `cycles` from date to date.
fn rate(cycles: f64) -> f64 {
    -cycles * WAVELENGTH / 2.0 / 60.0 * 365.25
}

/// Distance from a point right of the middle.
fn from_centre(x: f64, y: f64) -> f64 {
    (x - 40.0).hypot(y - 32.0)
}

/// Every rate given is the true one; returns how many of the points `near` the
/// centre were given one.
fn check(series: &Series, cycles: impl Fn(f64, f64) -> f64, near: f64) -> usize {
    let mut given = 0;
    for k in 0..SIDE * SIDE {
        let (x, y) = ((k % SIDE) as f64, (k / SIDE) as f64);
        let v = f64::from(series.velocity.data[k]);
        if !v.is_finite() {
            continue;
        }
        let truth = rate(cycles(x, y));
        let allowed = f64::from(series.velocity_ci95.data[k]) + 0.02;
        assert!((v - truth).abs() < allowed, "{x} {y}: {v} against {truth}");
        given += usize::from(from_centre(x, y) < near);
    }
    given
}

#[test]
fn a_narrow_fast_bowl_is_right_or_unknown() {
    // Peaks in cycles from date to date: the last one is faster than can be sampled.
    for (peak, least) in [(0.2, 150), (0.45, 40), (1.5, 0), (4.0, 0)] {
        let bowl = move |x: f64, y: f64| peak * (-(from_centre(x, y) / 5.0).powi(2)).exp();
        let (series, _) = solve(bowl, |_, _| 0.9);
        let given = check(&series, bowl, 8.0);
        assert!(given >= least, "{peak}: {given}");
        assert!(series.velocity.data[5 * SIDE + 60].is_finite(), "{peak}");
    }
}

#[test]
fn ground_cut_off_by_lost_signal_is_unknown_not_still() {
    let bowl = |x: f64, y: f64| 0.2 * (-(from_centre(x, y) / 5.0).powi(2)).exp();
    let ring = |x: f64, y: f64| {
        if (10.0..15.0).contains(&from_centre(x, y)) {
            0.2
        } else {
            0.9
        }
    };
    let (series, _) = solve(bowl, ring);
    check(&series, bowl, 0.0);
    for k in 0..SIDE * SIDE {
        let (x, y) = ((k % SIDE) as f64, (k / SIDE) as f64);
        if from_centre(x, y) < 15.0 {
            assert!(series.velocity.data[k].is_nan(), "{x} {y}");
            assert!(series.displacement[7].data[k].is_nan(), "{x} {y}");
        }
    }
    assert!(series.velocity.data[5 * SIDE + 60].is_finite());
}

#[test]
fn a_step_that_triplets_catch_gets_no_rate() {
    // 0.3 cycles in 12 days wraps one way, the 0.6 of 24 days the other.
    let step = |x: f64, _: f64| if x >= 32.0 { 0.3 } else { 0.0 };
    let (series, closure) = solve(step, |_, _| 0.9);
    let moved = 32 * SIDE + 50;
    assert!(closure.failed.data[moved] > 0);
    assert!(series.velocity.data[moved].is_nan() && series.displacement[7].data[moved].is_nan());
    assert!(series.velocity.data[32 * SIDE + 20].abs() < 0.02);
}

#[test]
fn a_hole_filled_with_zeros_is_unknown_not_still() {
    // Two passes in the middle of the series reach one block of ground as a
    // phase of exactly zero, with good coherence.
    let network = network();
    let flat = |value: f32| Raster {
        width: SIDE,
        height: SIDE,
        data: vec![value; SIDE * SIDE],
    };
    let hole = |k: usize| k % SIDE >= 40 && k / SIDE >= 40;
    let mut phase = Vec::new();
    for (n, pair) in network.pairs.iter().enumerate() {
        let steps = (pair.second - pair.first) as f32;
        let mut raster = flat(0.0);
        for (k, v) in raster.data.iter_mut().enumerate() {
            *v = 0.3 * steps + 0.05 * libm::sinf((n * 7 + k) as f32);
        }
        if [pair.first, pair.second].iter().any(|d| (3..5).contains(d)) {
            for (k, v) in raster.data.iter_mut().enumerate() {
                if hole(k) {
                    *v = 0.0;
                }
            }
        }
        phase.push(raster);
    }
    let coherence = vec![flat(0.9); network.pairs.len()];
    let still: Vec<bool> = (0..SIDE * SIDE).map(|k| k % SIDE < SIDE / 5).collect();
    let (series, _) = invert_wrapped(&network, &phase, &coherence, WAVELENGTH, &still);
    for k in (0..SIDE * SIDE).filter(|&k| hole(k)) {
        for date in [3, 4, 7] {
            assert!(
                series.displacement[date].data[k].is_nan(),
                "{k} date {date}"
            );
        }
        assert!(series.velocity.data[k].is_nan(), "{k}");
        assert!(series.velocity_ci95.data[k].is_nan(), "{k}");
    }
    assert!(series.displacement[7].data[20 * SIDE + 20].is_finite());

    // Nothing but zeros is nothing at all.
    let zeros = vec![flat(0.0); network.pairs.len()];
    let (series, _) = invert_wrapped(&network, &zeros, &coherence, WAVELENGTH, &still);
    assert!(series.velocity.data.iter().all(|v| v.is_nan()));
    assert!(series.displacement[7].data.iter().all(|v| v.is_nan()));
}
