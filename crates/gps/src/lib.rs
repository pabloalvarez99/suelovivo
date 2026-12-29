//! GPS daily positions and station velocities, the ground truth that InSAR
//! rates are validated against.
//!
//! Velocities use MIDAS (Blewitt et al. 2016, doi:10.1002/2015JB012552): the
//! median of slopes between positions one year apart, which ignores seasonal
//! motion and tolerates outliers and unlisted jumps.

/// One daily solution.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Position {
    /// Modified Julian Date.
    pub day: i64,
    /// East, north and up in metres, from an arbitrary origin.
    pub enu: [f64; 3],
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ParseError {
    pub line: usize,
}

impl std::fmt::Display for ParseError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "unreadable GPS record at line {}", self.line)
    }
}

impl std::error::Error for ParseError {}

/// Reads an NGL `tenv3` file. The result is sorted by day.
///
/// # Errors
/// If a data line lacks a field or holds something that is not a number.
pub fn parse_tenv3(text: &str) -> Result<Vec<Position>, ParseError> {
    let mut out = Vec::new();
    for (index, line) in text.lines().enumerate() {
        let fields: Vec<&str> = line.split_whitespace().collect();
        if fields.is_empty() || fields[0] == "site" {
            continue;
        }
        let bad = ParseError { line: index + 1 };
        let number = |i: usize| -> Result<f64, ParseError> {
            fields
                .get(i)
                .and_then(|s| s.parse::<f64>().ok())
                .filter(|v| v.is_finite())
                .ok_or(bad)
        };
        out.push(Position {
            day: number(3)? as i64,
            enu: [
                number(7)? + number(8)?,
                number(9)? + number(10)?,
                number(11)? + number(12)?,
            ],
        });
    }
    out.sort_by_key(|p| p.day);
    Ok(out)
}

/// Modified Julian Date of a date written like `10FEB27`.
pub fn parse_step_date(s: &str) -> Option<i64> {
    const MONTHS: [&str; 12] = [
        "JAN", "FEB", "MAR", "APR", "MAY", "JUN", "JUL", "AUG", "SEP", "OCT", "NOV", "DEC",
    ];
    if s.len() != 7 || !s.is_ascii() {
        return None;
    }
    let year: i64 = s[..2].parse().ok()?;
    let month = MONTHS.iter().position(|m| *m == &s[2..5])? as i64 + 1;
    let day: i64 = s[5..].parse().ok()?;
    let year = if year < 80 { 2000 + year } else { 1900 + year };
    // Days since 1858-11-17, counting years from March.
    let (y, m) = if month > 2 {
        (year, month - 3)
    } else {
        (year - 1, month + 9)
    };
    Some(365 * y + y / 4 - y / 100 + y / 400 + (153 * m + 2) / 5 + day - 678_882)
}

/// Days of the known jumps (antenna changes, earthquakes) of one station, from
/// NGL's `steps.txt`.
pub fn parse_steps(text: &str, station: &str) -> Vec<i64> {
    text.lines()
        .filter_map(|line| {
            let mut fields = line.split_whitespace();
            (fields.next()? == station).then_some(())?;
            parse_step_date(fields.next()?)
        })
        .collect()
}

/// A velocity with its uncertainty, per component: east, north, up.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Velocity {
    /// Metres per year.
    pub rate: [f64; 3],
    /// Metres per year, one standard deviation as defined by MIDAS (scaled by
    /// 3 to allow for correlated noise).
    pub sigma: [f64; 3],
    /// Pairs of positions the estimate rests on, before trimming.
    pub pairs: usize,
}

impl Velocity {
    /// Motion relative to a reference station, which is what InSAR can be
    /// compared with: its rates are relative to a reference area, while GPS
    /// rates also carry the motion of the plate. Uncertainties add in
    /// quadrature, which overstates them when both stations share noise.
    pub fn relative_to(&self, reference: &Velocity) -> Velocity {
        Velocity {
            rate: std::array::from_fn(|k| self.rate[k] - reference.rate[k]),
            sigma: std::array::from_fn(|k| self.sigma[k].hypot(reference.sigma[k])),
            pairs: self.pairs.min(reference.pairs),
        }
    }

    /// Rate and uncertainty along a unit vector (east, north, up), such as the
    /// line of sight. Components are taken as independent.
    pub fn along(&self, unit: [f64; 3]) -> (f64, f64) {
        let rate = (0..3).map(|k| unit[k] * self.rate[k]).sum();
        let variance: f64 = (0..3).map(|k| (unit[k] * self.sigma[k]).powi(2)).sum();
        (rate, variance.sqrt())
    }
}

const YEAR: f64 = 365.25;

/// Pairs about one year apart, walking `days` in the order given (ascending or
/// descending). Without a partner at one year, takes the next position not yet
/// used that is farther than that.
fn select(days: &[i64], order: &[usize], pairs: &mut Vec<(usize, usize)>) {
    let gap = |a: usize, b: usize| (days[b] - days[a]).abs() as f64 / YEAR;
    let mut used = vec![false; order.len()];
    let (mut exact, mut spare) = (0, 0);
    for (n, &i) in order.iter().enumerate() {
        while exact < order.len() && (exact <= n || gap(i, order[exact]) < 0.999) {
            exact += 1;
        }
        if exact == order.len() {
            // Nothing is a year away any more.
            break;
        }
        let partner = if gap(i, order[exact]) <= 1.001 {
            exact
        } else {
            spare = spare.max(exact);
            while spare < order.len() && used[spare] {
                spare += 1;
            }
            if spare < order.len() { spare } else { exact }
        };
        used[partner] = true;
        let j = order[partner];
        pairs.push(if days[i] < days[j] { (i, j) } else { (j, i) });
    }
}

fn median(values: &mut [f64]) -> f64 {
    let n = values.len();
    let (below, &mut upper, _) = values.select_nth_unstable_by(n / 2, f64::total_cmp);
    if n % 2 == 1 {
        upper
    } else {
        let lower = below.iter().copied().fold(f64::NEG_INFINITY, f64::max);
        0.5 * (lower + upper)
    }
}

/// Median and robust standard deviation (1.4826 times the median absolute
/// deviation).
fn spread(values: &[f64]) -> (f64, f64) {
    let mut scratch = values.to_vec();
    let centre = median(&mut scratch);
    for (s, v) in scratch.iter_mut().zip(values) {
        *s = (v - centre).abs();
    }
    (centre, 1.4826 * median(&mut scratch))
}

/// MIDAS velocity of a series sorted by day. Pairs that straddle a listed step
/// are left out. `None` if no two positions are a year apart.
pub fn midas(series: &[Position], steps: &[i64]) -> Option<Velocity> {
    let days: Vec<i64> = series.iter().map(|p| p.day).collect();
    let mut pairs = Vec::new();
    let forward: Vec<usize> = (0..series.len()).collect();
    let backward: Vec<usize> = forward.iter().rev().copied().collect();
    select(&days, &forward, &mut pairs);
    select(&days, &backward, &mut pairs);
    pairs.retain(|&(i, j)| !steps.iter().any(|&s| days[i] < s && s <= days[j]));
    if pairs.is_empty() {
        return None;
    }
    let mut velocity = Velocity {
        rate: [0.0; 3],
        sigma: [0.0; 3],
        pairs: pairs.len(),
    };
    for k in 0..3 {
        let slopes: Vec<f64> = pairs
            .iter()
            .map(|&(i, j)| {
                (series[j].enu[k] - series[i].enu[k]) * YEAR / (days[j] - days[i]) as f64
            })
            .collect();
        let (centre, sd) = spread(&slopes);
        let kept: Vec<f64> = slopes
            .iter()
            .copied()
            .filter(|v| (v - centre).abs() <= 2.0 * sd)
            .collect();
        let (rate, sd) = spread(&kept);
        velocity.rate[k] = rate;
        // Each position enters about four pairs.
        velocity.sigma[k] = 3.0 * 1.2533 * sd / (kept.len() as f64 / 4.0).sqrt();
    }
    Some(velocity)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Deterministic noise, uniform in [-1, 1).
    fn noise(state: &mut u64) -> f64 {
        *state = state.wrapping_add(0x9E37_79B9_7F4A_7C15);
        let mut z = *state;
        z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        ((z ^ (z >> 31)) >> 11) as f64 / (1u64 << 52) as f64 - 1.0
    }

    const RATE: [f64; 3] = [0.021, 0.019, -0.008];

    fn series(days: i64, scatter: f64, season: f64) -> Vec<Position> {
        let mut state = 7;
        (0..days)
            .map(|d| {
                let t = d as f64 / YEAR;
                let wave = season * (std::f64::consts::TAU * t).sin();
                Position {
                    day: 57_000 + d,
                    enu: RATE.map(|v| v * t + wave + scatter * noise(&mut state)),
                }
            })
            .collect()
    }

    #[test]
    fn a_straight_line_is_recovered_exactly() {
        let v = midas(&series(2000, 0.0, 0.0), &[]).unwrap();
        for (got, want) in v.rate.iter().zip(RATE) {
            assert!((got - want).abs() < 1e-12);
        }
        assert!(v.sigma.iter().all(|&s| s < 1e-9));
    }

    /// A seasonal signal and a large jump would bias least squares; MIDAS
    /// stays within its own uncertainty, listed step or not.
    #[test]
    fn season_and_jump_do_not_bias_the_rate() {
        let mut data = series(2000, 0.004, 0.006);
        for p in &mut data[900..] {
            p.enu[0] += 0.3;
        }
        for steps in [vec![57_900], vec![]] {
            let v = midas(&data, &steps).unwrap();
            for (k, want) in RATE.iter().enumerate() {
                let tolerance = if steps.is_empty() { 1.5e-3 } else { 5e-4 };
                assert!(
                    (v.rate[k] - want).abs() < tolerance,
                    "{k} {:?} {steps:?}",
                    v.rate
                );
                assert!(v.sigma[k] > 0.0 && v.sigma[k] < 1e-3);
            }
        }
    }

    #[test]
    fn reversing_time_gives_the_same_speed() {
        let mut data = series(1500, 0.005, 0.003);
        data.retain(|p| p.day % 11 > 2 && !(57_400..57_520).contains(&p.day));
        let mut mirrored: Vec<Position> = data
            .iter()
            .map(|p| Position {
                day: 120_000 - p.day,
                enu: p.enu,
            })
            .collect();
        mirrored.reverse();
        let (a, b) = (midas(&data, &[]).unwrap(), midas(&mirrored, &[]).unwrap());
        for k in 0..3 {
            assert!((a.rate[k] + b.rate[k]).abs() < 1e-12);
        }
    }

    #[test]
    fn less_than_a_year_gives_no_velocity() {
        assert_eq!(midas(&series(300, 0.001, 0.0), &[]), None);
        assert_eq!(midas(&[], &[]), None);
    }

    #[test]
    fn dates_and_files_are_read() {
        assert_eq!(parse_step_date("14OCT04"), Some(56_934));
        assert_eq!(parse_step_date("00JAN01"), Some(51_544));
        assert_eq!(parse_step_date("14XXX04"), None);
        let steps = "UDAT  14OCT04  1  x\nTAM3  15SEP16  2  y\n";
        assert_eq!(parse_steps(steps, "UDAT"), vec![56_934]);
        let row =
            "X 14OCT04 2014.7570 56934 1812 6 -70.4 4508 0.578712 -3027214 -0.128510 404 0.890639";
        let got = parse_tenv3(&format!("site YYMMMDD\n{row}\n")).unwrap();
        assert_eq!(got[0].day, 56_934);
        assert!((got[0].enu[0] - 4508.578712).abs() < 1e-9);
        assert_eq!(parse_tenv3("X 1 2 3"), Err(ParseError { line: 1 }));
    }

    #[test]
    fn relative_motion_drops_what_both_share() {
        let station = Velocity {
            rate: [0.022, 0.020, -0.004],
            sigma: [0.0003, 0.0004, 0.001],
            pairs: 900,
        };
        let reference = Velocity {
            rate: [0.020, 0.019, -0.001],
            sigma: [0.0004, 0.0003, 0.001],
            pairs: 700,
        };
        let r = station.relative_to(&reference);
        for (got, want) in r.rate.iter().zip([0.002, 0.001, -0.003]) {
            assert!((got - want).abs() < 1e-15);
        }
        assert!((r.sigma[0] - 0.0005).abs() < 1e-15);
        assert_eq!(r.pairs, 700);
    }

    #[test]
    fn projection_combines_components() {
        let v = Velocity {
            rate: [1.0, 2.0, 3.0],
            sigma: [0.3, 0.0, 0.4],
            pairs: 1,
        };
        let (rate, sigma) = v.along([0.6, 0.0, 0.8]);
        assert!((rate - 3.0).abs() < 1e-12);
        assert!((sigma - 0.367_151_1).abs() < 1e-6);
    }
}
