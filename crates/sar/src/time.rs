//! UTC timestamps as seconds from a common epoch.

use crate::{Error, Result};

/// Parses `2015-09-19T23:28:31.123456` (optionally prefixed by `UTC=` or
/// suffixed by `Z`) into seconds since 2014-01-01T00:00:00 UTC.
///
/// Leap seconds are not counted. Times are only ever compared with the orbit of
/// their own acquisition, which uses the same scale.
pub fn parse_utc(text: &str) -> Result<f64> {
    let bad = || Error::format(format!("not a UTC time: {text:?}"));
    let t = text.trim();
    let t = t.strip_prefix("UTC=").unwrap_or(t);
    let t = t.strip_suffix('Z').unwrap_or(t);
    let (date, clock) = t.split_once('T').ok_or_else(bad)?;
    let mut date = date.split('-').map(str::parse::<i64>);
    let mut clock = clock.split(':');
    let (Some(Ok(y)), Some(Ok(m)), Some(Ok(d)), None) =
        (date.next(), date.next(), date.next(), date.next())
    else {
        return Err(bad());
    };
    let (Some(hh), Some(mm), Some(ss), None) =
        (clock.next(), clock.next(), clock.next(), clock.next())
    else {
        return Err(bad());
    };
    let hh: u32 = hh.parse().map_err(|_| bad())?;
    let mm: u32 = mm.parse().map_err(|_| bad())?;
    let ss: f64 = ss.parse().map_err(|_| bad())?;
    let valid = (1..=12).contains(&m) && (1..=31).contains(&d) && hh < 24 && mm < 60;
    if !valid || !(0.0..61.0).contains(&ss) || !(1900..=2200).contains(&y) {
        return Err(bad());
    }
    let days = days_from_civil(y, m, d) - days_from_civil(2014, 1, 1);
    Ok((days * 86_400 + i64::from(hh * 3600 + mm * 60)) as f64 + ss)
}

/// Days since 1970-01-01 in the proleptic Gregorian calendar.
fn days_from_civil(y: i64, m: i64, d: i64) -> i64 {
    let y = if m <= 2 { y - 1 } else { y };
    let era = y.div_euclid(400);
    let yoe = y - era * 400;
    let doy = (153 * ((m + 9) % 12) + 2) / 5 + d - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    era * 146_097 + doe - 719_468
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn counts_from_the_epoch() {
        assert_eq!(parse_utc("2014-01-01T00:00:00").unwrap(), 0.0);
        assert_eq!(parse_utc("UTC=2014-01-02T00:01:00.5").unwrap(), 86_460.5);
        // 2016 is a leap year: 1 March is 790 days after 2014-01-01.
        assert_eq!(parse_utc("2016-03-01T00:00:00Z").unwrap(), 790.0 * 86_400.0);
        assert!(parse_utc("2014-13-01T00:00:00").is_err());
        assert!(parse_utc("yesterday").is_err());
    }

    #[test]
    fn keeps_microseconds() {
        let a = parse_utc("2026-12-28T10:00:00.000000").unwrap();
        let b = parse_utc("2026-12-28T10:00:00.000002").unwrap();
        assert!((b - a - 2e-6).abs() < 2e-7);
    }
}
