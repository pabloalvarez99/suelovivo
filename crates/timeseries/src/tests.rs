use super::*;

/// Each date tied to the three that follow it.
fn network(dates: usize) -> Network {
    Network {
        days: (0..dates).map(|i| 12.0 * i as f64).collect(),
        pairs: (0..dates)
            .flat_map(|i| {
                (i + 1..=i + 3)
                    .filter(move |&j| j < dates)
                    .map(move |j| Pair {
                        first: i,
                        second: j,
                    })
            })
            .collect(),
    }
}

/// Roughly normal numbers of unit variance, reproducible.
fn gaussian(seed: u64) -> impl FnMut() -> f64 {
    let mut state = seed;
    move || {
        (0..12)
            .map(|_| {
                state ^= state << 13;
                state ^= state >> 7;
                state ^= state << 17;
                (state >> 40) as f64 / 16_777_216.0
            })
            .sum::<f64>()
            - 6.0
    }
}

/// -20 mm/year plus a seasonal swing of 8 mm.
fn truth(day: f64) -> f64 {
    -0.020 * day / YEAR + 0.008 * libm::sin(2.0 * std::f64::consts::PI * day / YEAR)
}

fn observations(net: &Network) -> Vec<f64> {
    net.pairs
        .iter()
        .map(|p| truth(net.days[p.second]) - truth(net.days[p.first]))
        .enumerate()
        .map(|(k, v)| v + hair(k))
        .collect()
}

/// A tenth of a micrometre of noise: exact data have no margin, and a series
/// without one is taken as missing.
fn hair(k: usize) -> f64 {
    1e-7 * libm::sin(k as f64 * 2.3)
}

#[test]
fn recovers_a_history_despite_unwrapping_errors() {
    let net = network(40);
    let mut obs = observations(&net);
    // Half a wavelength each: what a wrong cycle looks like.
    for k in [5, 31, 32, 70] {
        obs[k] += 0.0277;
    }
    let got = net.invert(&obs, &vec![1.0; obs.len()]).unwrap();
    for (d, day) in got.displacement.iter().zip(&net.days) {
        assert!((d - truth(*day)).abs() < 5e-4, "{day}: {d}");
    }
    // The seasonal swing is not part of the rate.
    assert!((got.velocity + 0.020).abs() < 2e-4);
}

#[test]
fn the_stated_sigma_matches_the_scatter_of_repeated_noisy_runs() {
    let net = network(46);
    let line: Vec<f64> = net.days.iter().map(|d| 0.01 * d / YEAR).collect();
    let mut gauss = gaussian(11);
    let (mut error2, mut stated2) = (0.0, 0.0);
    let runs = 300;
    for _ in 0..runs {
        // Noise that belongs to each date, as atmosphere does.
        let noisy: Vec<f64> = line.iter().map(|v| v + 0.004 * gauss()).collect();
        let obs: Vec<f64> = net
            .pairs
            .iter()
            .map(|p| noisy[p.second] - noisy[p.first])
            .collect();
        let got = net.invert(&obs, &vec![1.0; obs.len()]).unwrap();
        error2 += (got.velocity - 0.01).powi(2);
        stated2 += got.velocity_sigma.powi(2);
    }
    let ratio = (stated2 / error2).sqrt();
    assert!((0.85..1.15).contains(&ratio), "{ratio}");
}

#[test]
fn the_interval_covers_the_truth_95_times_in_100_with_few_dates() {
    for (dates, apart) in [(5, 90.0), (7, 60.0), (14, 30.0)] {
        let mut net = network(dates);
        net.days = (0..dates).map(|i| apart * i as f64).collect();
        let line: Vec<f64> = net.days.iter().map(|d| 0.01 * d / YEAR).collect();
        let mut gauss = gaussian(5);
        let runs = 4000;
        let mut inside = 0;
        for _ in 0..runs {
            let noisy: Vec<f64> = line.iter().map(|v| v + 0.001 * gauss()).collect();
            let obs: Vec<f64> = net
                .pairs
                .iter()
                .map(|p| noisy[p.second] - noisy[p.first])
                .collect();
            let got = net.invert(&obs, &vec![1.0; obs.len()]).unwrap();
            assert_eq!(got.dates, dates);
            inside += usize::from((got.velocity - 0.01).abs() <= got.velocity_ci95);
        }
        let share = inside as f64 / f64::from(runs);
        assert!((0.935..0.965).contains(&share), "{dates} dates: {share}");
    }
}

#[test]
fn noise_of_each_interferogram_is_in_the_interval() {
    // Each date tied to the two before it, and noise of its own in every pair:
    // it adds up along the chain like a random walk, which the scatter about
    // the line alone does not reveal.
    let mut net = network(40);
    net.pairs.retain(|p| p.second - p.first <= 2);
    let mut gauss = gaussian(3);
    let runs = 400;
    let mut inside = 0;
    for _ in 0..runs {
        let obs: Vec<f64> = net
            .pairs
            .iter()
            .map(|p| 0.01 * (net.days[p.second] - net.days[p.first]) / YEAR + 0.0005 * gauss())
            .collect();
        let got = net.invert(&obs, &vec![1.0; obs.len()]).unwrap();
        inside += usize::from((got.velocity - 0.01).abs() <= got.velocity_ci95);
    }
    let share = inside as f64 / f64::from(runs);
    assert!(share >= 0.93, "{share}");
}

#[test]
fn a_chain_with_no_redundancy_states_no_margin() {
    let mut net = network(10);
    net.pairs.retain(|p| p.second - p.first == 1);
    let got = net
        .invert(&observations(&net), &vec![1.0; net.pairs.len()])
        .unwrap();
    assert!(got.velocity.is_nan() && got.velocity_ci95.is_nan());
}

#[test]
fn two_dates_give_no_rate() {
    let net = network(2);
    let got = net.invert(&[0.004], &[1.0]).unwrap();
    assert_eq!(got.dates, 2);
    assert!(got.velocity.is_nan() && got.velocity_ci95.is_nan());
    assert!((got.displacement[1] - 0.004).abs() < 1e-12);
}

#[test]
fn says_nothing_about_dates_it_cannot_reach() {
    let net = network(6);
    let mut weights = vec![1.0; net.pairs.len()];
    for (w, p) in weights.iter_mut().zip(&net.pairs) {
        if p.first <= 2 && p.second > 2 {
            *w = 0.0;
        }
    }
    let got = net.invert(&observations(&net), &weights).unwrap();
    assert!(got.displacement[2].is_finite() && got.displacement[3].is_nan());
    assert!(
        net.invert(&observations(&net), &vec![0.0; weights.len()])
            .is_none()
    );
}

#[test]
fn counts_triplets_that_do_not_close() {
    let net = network(4);
    let mut phase: Vec<Raster<f32>> = net
        .pairs
        .iter()
        .map(|p| Raster {
            width: 2,
            height: 1,
            data: vec![(p.second - p.first) as f32 * 2.0; 2],
        })
        .collect();
    assert_eq!(closure_errors(&net, &phase).failed.data, [0, 0]);
    phase[0].data[1] += std::f32::consts::TAU;
    let got = closure_errors(&net, &phase);
    // The pair 0-1 takes part in the triplets 0-1-2 and 0-1-3.
    assert_eq!(got.failed.data, [0, 2]);
    // All four triplets of four dates; none where a phase is missing.
    assert_eq!(got.tested.data, [4, 4]);
    for raster in &mut phase {
        raster.data[0] = f32::NAN;
    }
    assert_eq!(closure_errors(&net, &phase).tested.data, [0, 4]);
}

#[test]
fn separates_vertical_from_east() {
    let asc = [-0.62, -0.11, 0.777];
    let desc = [0.62, -0.11, 0.777];
    let (east, up) = (0.013, -0.031);
    let look = |los: [f64; 3]| Look {
        value: los[0] * east + los[2] * up,
        sigma: 0.001,
        los,
    };
    let got = decompose(look(asc), look(desc)).unwrap();
    assert!((got.east - east).abs() < 1e-12 && (got.up - up).abs() < 1e-12);
    assert!(got.east_sigma > 0.001 && got.up_sigma < 0.001);
    assert!(decompose(look(asc), look(asc)).is_none());
}

#[test]
fn no_margin_is_absurd_when_pairs_are_rejected() {
    // Noise large enough that some dates are left held only by rejected pairs.
    // The normal equations are then singular, which rounding can hide.
    let mut net = network(8);
    net.pairs.retain(|p| p.second - p.first <= 2);
    let mut noise = gaussian(5);
    for trial in 0..20_000 {
        let dates: Vec<f64> = (0..8).map(|_| 0.004 * noise()).collect();
        let observations: Vec<f64> = net
            .pairs
            .iter()
            .map(|p| dates[p.second] - dates[p.first] + 0.006 * noise())
            .collect();
        let weights: Vec<f64> = net.pairs.iter().map(|_| 0.1 + noise().abs()).collect();
        let Some(got) = net.invert(&observations, &weights) else {
            continue;
        };
        // Centimetres of noise over 84 days cannot make metres per year.
        assert!(
            got.velocity_ci95.is_nan() || got.velocity_ci95 < 100.0,
            "trial {trial}: margin {} m/year",
            got.velocity_ci95
        );
    }
}

/// A limit of the method, not a feature: keep it stated wherever rates are shown.
#[test]
fn cycles_that_belong_to_dates_read_as_motion() {
    // A year of passes, each tied to the three before it.
    let net = network(31);
    let phase: Vec<Raster<f32>> = net
        .pairs
        .iter()
        .map(|p| Raster {
            width: 1,
            height: 1,
            data: vec![(p.second - p.first) as f32 * std::f32::consts::TAU],
        })
        .collect();
    let closure = closure_errors(&net, &phase);
    assert!(closure.tested.data[0] > 0);
    assert_eq!(closure.failed.data[0], 0);
    let flat: Vec<f32> = phase.iter().map(|r| r.data[0]).collect();
    // One cycle of C band is half a wavelength of motion; here, every 12 days.
    let cycle = 0.055_465_76 / 2.0;
    let observations: Vec<f64> = flat
        .iter()
        .map(|&p| f64::from(p) / std::f64::consts::TAU * cycle)
        .enumerate()
        .map(|(k, v)| v + hair(k))
        .collect();
    let got = net.invert(&observations, &vec![1.0; flat.len()]).unwrap();
    let rate = cycle / 12.0 * 365.25;
    assert!((got.velocity.abs() - rate).abs() < 1e-4, "{}", got.velocity);
    assert!(got.velocity_ci95 < 1e-6, "{}", got.velocity_ci95);
}

#[test]
fn a_yearly_cycle_is_not_taken_for_a_trend() {
    // A year and a half of a 30 mm swing on top of 10 mm a year, from several
    // phases: a straight line reads it as a different rate, well outside.
    let mut net = network(46);
    net.pairs.retain(|p| p.second - p.first <= 2);
    for phase in 0..8 {
        let at = |day: f64| {
            0.01 * day / YEAR
                + 0.03 * (std::f64::consts::TAU * (day / YEAR + f64::from(phase) / 8.0)).sin()
        };
        let obs: Vec<f64> = net
            .pairs
            .iter()
            .map(|p| at(net.days[p.second]) - at(net.days[p.first]))
            .enumerate()
            .map(|(k, v)| v + hair(k))
            .collect();
        let got = net.invert(&obs, &vec![1.0; obs.len()]).unwrap();
        assert!((got.velocity - 0.01).abs() < 1e-6, "{}", got.velocity);
    }
}

/// Not wanted, but so: the page must say that a rate may be one jump
/// (`web/test/cracks.test.mjs`). If this ever fails, change its words too.
#[test]
fn one_sudden_jump_is_given_a_rate() {
    // Still ground that drops 20 mm once, half way through a year and a half.
    let net = network(46);
    let mut noise = gaussian(0x9e37_79b9_7f4a_7c15);
    let air: Vec<f64> = net.days.iter().map(|_| 0.001 * noise()).collect();
    let at = |d: usize| air[d] - if d >= 23 { 0.020 } else { 0.0 };
    let obs: Vec<f64> = net
        .pairs
        .iter()
        .map(|p| at(p.second) - at(p.first))
        .enumerate()
        .map(|(k, v)| v + hair(k))
        .collect();
    let got = net.invert(&obs, &vec![1.0; obs.len()]).unwrap();
    println!("{} +- {}", got.velocity, got.velocity_ci95);
    assert!(got.velocity < -0.010, "{}", got.velocity);
    assert!(-got.velocity > got.velocity_ci95, "{}", got.velocity_ci95);
}

#[test]
fn under_a_year_there_is_no_rate() {
    for (dates, rated) in [(30, false), (31, true)] {
        let net = network(dates);
        let got = net
            .invert(&observations(&net), &vec![1.0; net.pairs.len()])
            .unwrap();
        assert_eq!(got.span, 12.0 * (dates - 1) as f64);
        assert_eq!(got.velocity.is_finite(), rated, "{dates}");
        assert_eq!(got.velocity_ci95.is_finite(), rated, "{dates}");
        assert!(got.displacement.iter().all(|v| v.is_finite()));
    }
}

/// Says nothing: no rate, no margin.
fn no_reading(got: &Option<PixelSeries>) -> bool {
    got.as_ref().is_none_or(|g| {
        g.velocity.is_nan() && g.velocity_sigma.is_nan() && g.velocity_ci95.is_nan()
    })
}

#[test]
fn a_series_of_zeros_is_no_reading() {
    let net = network(40);
    let zeros = vec![0.0; net.pairs.len()];
    let got = net.invert(&zeros, &vec![1.0; zeros.len()]);
    assert!(no_reading(&got), "{got:?}");
}

#[test]
fn a_hole_of_zeros_in_the_middle_is_not_still_ground() {
    // A year and a half sinking 60 mm a year; the passes of five months in the
    // middle came back as zeros, with good coherence.
    let net = network(46);
    let at = |d: usize| -0.060 * net.days[d] / YEAR + 0.001 * libm::sin(d as f64 * 1.7);
    let hole = |d: usize| (15..28).contains(&d);
    let obs: Vec<f64> = net
        .pairs
        .iter()
        .map(|p| {
            if hole(p.first) || hole(p.second) {
                0.0
            } else {
                at(p.second) - at(p.first)
            }
        })
        .collect();
    let got = net.invert(&obs, &vec![1.0; obs.len()]).unwrap();
    for (d, v) in got.displacement.iter().enumerate() {
        assert!(!hole(d) || v.is_nan(), "date {d}");
    }
    // The sides of the hole are not tied to each other: nothing after it, and
    // under a year of passes before it, so no rate at all.
    assert!(no_reading(&Some(got)));
}

#[test]
fn a_margin_of_zero_is_no_reading() {
    // Exact data: every residual is zero but for rounding, so no margin can be
    // told. Not a measurement.
    let net = network(40);
    let obs: Vec<f64> = net
        .pairs
        .iter()
        .map(|p| -0.020 * (net.days[p.second] - net.days[p.first]) / YEAR)
        .collect();
    let got = net.invert(&obs, &vec![1.0; obs.len()]);
    assert!(no_reading(&got), "{got:?}");
}

#[test]
fn what_is_not_a_number_is_no_reading() {
    let net = network(40);
    for bad in [f64::NAN, f64::INFINITY, f64::NEG_INFINITY] {
        let got = net.invert(&vec![bad; net.pairs.len()], &vec![1.0; net.pairs.len()]);
        assert!(no_reading(&got), "{bad}: {got:?}");
    }
}
