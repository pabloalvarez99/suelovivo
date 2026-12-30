//! The invariants of `docs/invariants.md` that concern the inversion, over
//! generated histories. `PROPTEST_CASES` sets how many; the default is small
//! and the draws are fixed.

use proptest::prelude::*;
use proptest::test_runner::RngSeed;
use suelovivo_timeseries::{Network, Pair, PixelSeries};

/// Dates 12 days apart, each tied to the next three.
fn network(dates: usize) -> Network {
    let days = (0..dates).map(|i| 12.0 * i as f64).collect();
    let pairs = (0..dates)
        .flat_map(|i| {
            (i + 1..dates.min(i + 4)).map(move |j| Pair {
                first: i,
                second: j,
            })
        })
        .collect();
    Network { days, pairs }
}

#[derive(Clone, Debug)]
struct History {
    net: Network,
    /// Steady motion, m/year.
    rate: f64,
    /// Noise in -1..1: one value per date (closes around the network) and one
    /// per interferogram (does not).
    date: Vec<f64>,
    pair: Vec<f64>,
}

impl History {
    fn observations(&self, date_amp: f64, pair_amp: f64) -> Vec<f64> {
        let n = &self.net;
        n.pairs
            .iter()
            .zip(&self.pair)
            .map(|(p, &e)| {
                self.rate * (n.days[p.second] - n.days[p.first]) / 365.25
                    + date_amp * (self.date[p.second] - self.date[p.first])
                    + pair_amp * e
            })
            .collect()
    }

    fn solve(&self, observations: &[f64]) -> Option<PixelSeries> {
        self.net
            .invert(observations, &vec![1.0; self.net.pairs.len()])
    }
}

fn history() -> impl Strategy<Value = History> {
    (32usize..46, -0.05f64..0.05).prop_flat_map(|(dates, rate)| {
        let pairs = network(dates).pairs.len();
        (
            prop::collection::vec(-1.0f64..1.0, dates),
            prop::collection::vec(-1.0f64..1.0, pairs),
        )
            .prop_map(move |(date, pair)| History {
                net: network(dates),
                rate,
                date,
                pair,
            })
    })
}

fn config() -> ProptestConfig {
    let cases = std::env::var("PROPTEST_CASES")
        .ok()
        .and_then(|v| v.parse().ok())
        .unwrap_or(32);
    ProptestConfig {
        cases,
        // The same draws on every run: a red gate is a change in the code.
        rng_seed: RngSeed::Fixed(2015),
        failure_persistence: None,
        ..ProptestConfig::default()
    }
}

proptest! {
    #![proptest_config(config())]

    #[test]
    fn no_rate_without_its_margin(h in history(), d in 0.0f64..0.03, p in 0.0f64..0.03) {
        let s = h.solve(&h.observations(d, p)).unwrap();
        prop_assert_eq!(s.velocity.is_finite(), s.velocity_ci95.is_finite());
        if s.velocity.is_finite() {
            prop_assert!(s.velocity_ci95 >= 1.95 * s.velocity_sigma);
        }
    }

    /// Noise that does not close: small enough to be kept, or large enough to
    /// be rejected.
    #[test]
    fn more_noise_never_narrows_the_margin(
        h in history(), d in 0.0f64..0.004, p in 0.0001f64..0.004, k in 1.0f64..6.0,
    ) {
        let a = h.solve(&h.observations(d, p)).unwrap();
        let b = h.solve(&h.observations(k * d, k * p)).unwrap();
        if a.velocity_ci95.is_finite() && b.velocity_ci95.is_finite() {
            prop_assert!(
                b.velocity_ci95 >= a.velocity_ci95 * (1.0 - 1e-6),
                "noise x{:.2}: margin {:.3} -> {:.3} mm/yr",
                k, 1000.0 * a.velocity_ci95, 1000.0 * b.velocity_ci95
            );
        }
    }

    #[test]
    fn a_date_nothing_ties_is_missing(
        h in history(), gone in prop::collection::vec(any::<prop::sample::Index>(), 1..6),
    ) {
        let lost: Vec<usize> = gone.iter().map(|i| 1 + i.index(h.net.days.len() - 1)).collect();
        let mut obs = h.observations(0.001, 0.001);
        for (o, p) in obs.iter_mut().zip(&h.net.pairs) {
            if lost.contains(&p.first) || lost.contains(&p.second) {
                *o = f64::NAN;
            }
        }
        if let Some(s) = h.solve(&obs) {
            for &d in &lost {
                prop_assert!(s.displacement[d].is_nan(), "date {} is {}", d, s.displacement[d]);
            }
        }
        prop_assert!(h.solve(&vec![f64::NAN; obs.len()]).is_none());
    }

    #[test]
    fn sign_and_steady_motion_go_and_come_back(
        h in history(), d in 0.0f64..0.004, p in 0.0001f64..0.004, extra in -0.05f64..0.05,
    ) {
        let obs = h.observations(d, p);
        let a = h.solve(&obs).unwrap();
        let negated: Vec<f64> = obs.iter().map(|v| -v).collect();
        let b = h.solve(&negated).unwrap();
        let mut moved = h.clone();
        moved.rate += extra;
        let c = moved.solve(&moved.observations(d, p)).unwrap();
        if a.velocity.is_finite() {
            prop_assert!((a.velocity + b.velocity).abs() < 1e-9);
            prop_assert!((a.velocity_ci95 - b.velocity_ci95).abs() < 1e-9);
            prop_assert!((c.velocity - a.velocity - extra).abs() < 1e-7, "{}", c.velocity - a.velocity - extra);
            prop_assert!((c.velocity_ci95 - a.velocity_ci95).abs() < 1e-6, "{} {}", a.velocity_ci95, c.velocity_ci95);
        }
    }

    #[test]
    fn a_micrometre_does_not_turn_the_answer(
        h in history(), d in 0.0f64..0.006, p in 0.0001f64..0.006,
        at in any::<prop::sample::Index>(),
    ) {
        let obs = h.observations(d, p);
        let mut near = obs.clone();
        near[at.index(obs.len())] += 1e-6;
        let a = h.solve(&obs).unwrap();
        let b = h.solve(&near).unwrap();
        prop_assert_eq!(a.velocity.is_finite(), b.velocity.is_finite());
        if a.velocity.is_finite() {
            prop_assert!((a.velocity - b.velocity).abs() < 1e-4, "rate {} {}", a.velocity, b.velocity);
            prop_assert!(
                (a.velocity_ci95 - b.velocity_ci95).abs() < 0.02 * a.velocity_ci95 + 1e-5,
                "margin {:.3} -> {:.3} mm/yr", 1000.0 * a.velocity_ci95, 1000.0 * b.velocity_ci95
            );
        }
    }
}

/// xorshift, so that the draws are the same everywhere.
fn draws(seed: u64, n: usize) -> Vec<f64> {
    let mut x = seed.wrapping_mul(0x9E37_79B9_7F4A_7C15) | 1;
    (0..n)
        .map(|_| {
            x ^= x << 13;
            x ^= x >> 7;
            x ^= x << 17;
            (x >> 11) as f64 / (1u64 << 52) as f64 - 1.0
        })
        .collect()
}

fn median_margin(dates: usize, keep: usize, pair_amp: f64) -> f64 {
    let mut margins: Vec<f64> = (0..101)
        .filter_map(|seed| {
            let full = network(dates);
            let net = network(keep);
            let h = History {
                date: draws(seed, keep),
                pair: draws(seed + 1000, full.pairs.len())[..net.pairs.len()].to_vec(),
                net,
                rate: -0.01,
            };
            let s = h.solve(&h.observations(0.003, pair_amp))?;
            s.velocity_ci95.is_finite().then_some(s.velocity_ci95)
        })
        .collect();
    margins.sort_by(f64::total_cmp);
    margins[margins.len() / 2]
}

#[test]
fn fewer_dates_are_never_more_certain_typically() {
    for pair_amp in [0.001, 0.004] {
        let mut last = 0.0;
        for keep in [46, 43, 40, 37, 34, 32] {
            let m = median_margin(46, keep, pair_amp);
            println!(
                "noise {pair_amp}: {keep} dates, median margin {:.2} mm/yr",
                1000.0 * m
            );
            assert!(m >= last, "{keep} dates: {m} under {last}");
            last = m;
        }
    }
}

/// Half the radar wavelength: what one wrong unwrapping cycle adds, m.
const CYCLE: f64 = 0.027_73;

/// Dates 12 days apart without those in `from..from + gap`, each tied to the
/// next three there are.
fn with_gap(dates: usize, from: usize, gap: usize) -> Network {
    let days: Vec<f64> = (0..dates)
        .filter(|d| !(from..from + gap).contains(d))
        .map(|d| 12.0 * d as f64)
        .collect();
    without_days(days)
}

fn without_days(days: Vec<f64>) -> Network {
    let n = days.len();
    let pairs = (0..n)
        .flat_map(|i| {
            (i + 1..n.min(i + 4)).map(move |j| Pair {
                first: i,
                second: j,
            })
        })
        .collect();
    Network { days, pairs }
}

/// A history over `net` with fixed draws, moving at `rate`.
fn drawn(net: Network, seed: u64, rate: f64) -> History {
    History {
        date: draws(seed, net.days.len()),
        pair: draws(seed + 1000, net.pairs.len()),
        net,
        rate,
    }
}

/// With noise of the kind the margin models, independent from date to date and
/// from pair to pair, the margin holds the truth, whole series or not.
fn holds(net: impl Fn(u64) -> Network, what: &str) {
    for (date_amp, pair_amp) in [(0.003, 0.0003), (0.0, 0.003), (0.001, 0.002)] {
        let held: Vec<bool> = (0..500)
            .filter_map(|seed| {
                let h = drawn(net(seed), seed, -0.01);
                let s = h.solve(&h.observations(date_amp, pair_amp))?;
                s.velocity
                    .is_finite()
                    .then(|| (s.velocity - h.rate).abs() <= s.velocity_ci95)
            })
            .collect();
        let share = held.iter().filter(|&&h| h).count() as f64 / held.len() as f64;
        assert!(held.len() > 400, "{what}: only {} rates", held.len());
        assert!(
            share >= 0.92,
            "{what}, date {date_amp} pair {pair_amp}: {share}"
        );
    }
}

#[test]
fn the_margin_holds_the_truth() {
    holds(|_| network(46), "whole series");
}

#[test]
fn dates_removed_anywhere_keep_the_truth_inside_the_margin() {
    for lost in [3, 6, 10, 14] {
        let net = |seed| {
            let order = draws(seed + 5000, 45);
            let mut inner: Vec<usize> = (1..45).collect();
            inner.sort_by(|&a, &b| order[a].total_cmp(&order[b]));
            let gone = &inner[..lost];
            without_days(
                (0..46)
                    .filter(|d| !gone.contains(d))
                    .map(|d| 12.0 * d as f64)
                    .collect(),
            )
        };
        holds(net, &format!("{lost} dates lost at random"));
    }
}

#[test]
fn a_gap_in_the_middle_keeps_the_truth_inside_the_margin() {
    for gap in [3, 6, 10, 15] {
        for from in [5, 15, 25] {
            holds(
                |_| with_gap(46, from, gap),
                &format!("{gap} dates from {from}"),
            );
        }
    }
}

/// Random pairs lost, the rest left as they are.
#[test]
fn pairs_removed_at_random_keep_the_truth_inside_the_margin() {
    holds(
        |seed| {
            let mut net = network(46);
            let keep = draws(seed + 9000, net.pairs.len());
            let mut k = 0;
            net.pairs.retain(|p| {
                k += 1;
                p.second == p.first + 1 || keep[k - 1] > -0.4
            });
            net
        },
        "30 % of the longer pairs lost",
    );
}

proptest! {
    #![proptest_config(config())]

    #[test]
    fn under_a_year_of_dates_gives_no_rate(dates in 5usize..31, seed in any::<u64>()) {
        let h = drawn(network(dates), seed, -0.05);
        let s = h.solve(&h.observations(0.001, 0.001)).unwrap();
        prop_assert!(s.velocity.is_nan() && s.velocity_ci95.is_nan(), "{} dates: {}", dates, s.velocity);
    }

    /// Up to three interferograms with a wrong cycle do not move the rate out
    /// of the margin of the history without them.
    #[test]
    fn a_few_wrong_cycles_do_not_turn_the_answer(
        h in history(),
        wrong in prop::collection::vec((any::<prop::sample::Index>(), any::<bool>()), 1..4),
    ) {
        let obs = h.observations(0.001, 0.0005);
        let mut bad = obs.clone();
        for (at, up) in wrong {
            bad[at.index(obs.len())] += if up { CYCLE } else { -CYCLE };
        }
        let a = h.solve(&obs).unwrap();
        let b = h.solve(&bad).unwrap();
        if a.velocity.is_finite() && b.velocity.is_finite() {
            prop_assert!(
                (a.velocity - b.velocity).abs() <= a.velocity_ci95 + 1e-5,
                "rate {:.2} -> {:.2}, margin {:.2} -> {:.2} mm/yr, truth {:.2}",
                1000.0 * a.velocity, 1000.0 * b.velocity, 1000.0 * a.velocity_ci95, 1000.0 * b.velocity_ci95, 1000.0 * h.rate
            );
        }
    }

    /// A date whose every interferogram is wrong, each by its own count, is
    /// held by nothing: no rate, or one with a margin that still means something.
    #[test]
    fn a_date_held_only_by_wrong_cycles_gives_no_absurd_margin(
        h in history(),
        at in any::<prop::sample::Index>(),
        counts in prop::collection::vec(1i32..6, 8),
    ) {
        let mut obs = h.observations(0.001, 0.0005);
        let date = 1 + at.index(h.net.days.len() - 1);
        let mut n = 0;
        for (o, p) in obs.iter_mut().zip(&h.net.pairs) {
            if p.first == date || p.second == date {
                *o += f64::from(counts[n] * if n % 2 == 0 { 1 } else { -1 }) * CYCLE;
                n += 1;
            }
        }
        let s = h.solve(&obs).unwrap();
        prop_assert_eq!(s.velocity.is_finite(), s.velocity_ci95.is_finite());
        if s.velocity.is_finite() {
            prop_assert!(s.velocity_ci95 < 0.2, "margin {} m/yr", s.velocity_ci95);
            prop_assert!(s.velocity.abs() < 0.5, "rate {} m/yr", s.velocity);
        }
    }
}

/// Noise large enough that some dates are left held only by rejected pairs.
/// The normal equations are then singular, which rounding can hide.
#[test]
fn rejected_pairs_never_leave_an_absurd_margin() {
    let mut net = without_days((0..8).map(|d| 60.0 * d as f64).collect());
    net.pairs.retain(|p| p.second - p.first <= 2);
    let n = net.pairs.len();
    let mut rated = 0;
    for seed in 0..20_000 {
        let h = History {
            date: draws(seed, 8),
            pair: draws(seed + 100_000, n),
            net: net.clone(),
            rate: 0.0,
        };
        let weights: Vec<f64> = draws(seed + 200_000, n)
            .iter()
            .map(|w| 0.1 + 2.0 * w.abs())
            .collect();
        let Some(s) = h.net.invert(&h.observations(0.008, 0.012), &weights) else {
            continue;
        };
        if s.velocity_ci95.is_finite() {
            rated += 1;
            // Centimetres of noise over 420 days cannot make metres per year.
            assert!(
                s.velocity_ci95 < 10.0,
                "seed {seed}: margin {} m/year",
                s.velocity_ci95
            );
        }
    }
    assert!(rated > 1_000, "only {rated} rates");
}
