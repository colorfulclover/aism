//! UTC timestamps with millisecond precision (see ADR-0005).

use std::fmt;

use crate::{Error, Result};

const MILLIS_PER_SEC: i64 = 1000;
const MILLIS_PER_DAY: i64 = 86_400 * MILLIS_PER_SEC;

/// A point in time, in milliseconds since 1970-01-01T00:00:00Z.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Timestamp(i64);

impl Timestamp {
    pub fn from_unix_millis(millis: i64) -> Self {
        Timestamp(millis)
    }

    pub fn unix_millis(self) -> i64 {
        self.0
    }

    /// Parses `YYYY-MM-DDTHH:MM:SS[.f{1,9}]Z`. Digits beyond milliseconds are truncated.
    pub fn parse(s: &str) -> Result<Self> {
        parse_inner(s).ok_or_else(|| Error::Parse(format!("invalid timestamp: {s:?}")))
    }

    /// Formats as `YYYY-MM-DDTHH:MM:SS.mmmZ`.
    pub fn to_rfc3339(self) -> String {
        let days = self.0.div_euclid(MILLIS_PER_DAY);
        let ms_of_day = self.0.rem_euclid(MILLIS_PER_DAY);
        let (y, m, d) = civil_from_days(days);
        let secs = ms_of_day / MILLIS_PER_SEC;
        format!(
            "{y:04}-{m:02}-{d:02}T{:02}:{:02}:{:02}.{:03}Z",
            secs / 3600,
            secs % 3600 / 60,
            secs % 60,
            ms_of_day % MILLIS_PER_SEC
        )
    }
}

impl fmt::Display for Timestamp {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.to_rfc3339())
    }
}

fn parse_inner(s: &str) -> Option<Timestamp> {
    let b = s.as_bytes();
    if b.len() < 20 || !s.is_ascii() || *b.last()? != b'Z' {
        return None;
    }
    let num = |from: usize, to: usize| -> Option<i64> {
        let part = &s[from..to];
        part.bytes()
            .all(|c| c.is_ascii_digit())
            .then(|| part.parse().ok())?
    };
    if b[4] != b'-' || b[7] != b'-' || b[10] != b'T' || b[13] != b':' || b[16] != b':' {
        return None;
    }
    let (y, mo, d) = (num(0, 4)?, num(5, 7)?, num(8, 10)?);
    let (h, mi, sec) = (num(11, 13)?, num(14, 16)?, num(17, 19)?);
    let mut millis = 0;
    let rest = &s[19..s.len() - 1];
    if !rest.is_empty() {
        let frac = rest.strip_prefix('.')?;
        if frac.is_empty() || frac.len() > 9 || !frac.bytes().all(|c| c.is_ascii_digit()) {
            return None;
        }
        let padded = format!("{:0<3}", &frac[..frac.len().min(3)]);
        millis = padded.parse().ok()?;
    }
    if !(1..=12).contains(&mo) || d < 1 || d > days_in_month(y, mo) || h > 23 || mi > 59 || sec > 59
    {
        return None;
    }
    let days = days_from_civil(y, mo, d);
    Some(Timestamp(
        days * MILLIS_PER_DAY + ((h * 60 + mi) * 60 + sec) * MILLIS_PER_SEC + millis,
    ))
}

fn is_leap(y: i64) -> bool {
    (y % 4 == 0 && y % 100 != 0) || y % 400 == 0
}

fn days_in_month(y: i64, m: i64) -> i64 {
    match m {
        2 if is_leap(y) => 29,
        2 => 28,
        4 | 6 | 9 | 11 => 30,
        _ => 31,
    }
}

/// Days since 1970-01-01 for a proleptic Gregorian date (H. Hinnant's algorithm).
fn days_from_civil(y: i64, m: i64, d: i64) -> i64 {
    let y = if m <= 2 { y - 1 } else { y };
    let era = y.div_euclid(400);
    let yoe = y - era * 400;
    let doy = (153 * (if m > 2 { m - 3 } else { m + 9 }) + 2) / 5 + d - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    era * 146_097 + doe - 719_468
}

/// Inverse of [`days_from_civil`].
fn civil_from_days(z: i64) -> (i64, i64, i64) {
    let z = z + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z.rem_euclid(146_097);
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let y = yoe + era * 400 + i64::from(m <= 2);
    (y, m, d)
}

#[cfg(test)]
mod tests {
    use super::*;

    const KNOWN: [(&str, i64); 5] = [
        ("1970-01-01T00:00:00.000Z", 0),
        ("2000-02-29T12:00:00.000Z", 951_825_600_000),
        ("2026-12-04T20:13:04.447Z", 1_796_415_184_447),
        ("2100-03-01T00:00:00.000Z", 4_107_542_400_000),
        ("1969-12-31T23:59:59.999Z", -1),
    ];

    #[test]
    fn parses_known_values() {
        for (s, ms) in KNOWN {
            assert_eq!(Timestamp::parse(s).unwrap().unix_millis(), ms, "{s}");
        }
    }

    #[test]
    fn formats_known_values() {
        for (s, ms) in KNOWN {
            assert_eq!(Timestamp::from_unix_millis(ms).to_rfc3339(), s);
        }
    }

    #[test]
    fn round_trips_across_many_days() {
        // Years 0000-9999 are the range that `YYYY` can express.
        for day in (-719_528..2_932_896).step_by(997) {
            let ms = day * MILLIS_PER_DAY + 123;
            let t = Timestamp::from_unix_millis(ms);
            assert_eq!(Timestamp::parse(&t.to_rfc3339()).unwrap(), t);
        }
    }

    #[test]
    fn accepts_missing_and_long_fractions() {
        assert_eq!(
            Timestamp::parse("1970-01-01T00:00:01Z")
                .unwrap()
                .unix_millis(),
            1000
        );
        assert_eq!(
            Timestamp::parse("1970-01-01T00:00:00.5Z")
                .unwrap()
                .unix_millis(),
            500
        );
        assert_eq!(
            Timestamp::parse("1970-01-01T00:00:00.123456789Z")
                .unwrap()
                .unix_millis(),
            123
        );
    }

    #[test]
    fn leap_day_rules() {
        assert!(Timestamp::parse("2000-02-29T00:00:00Z").is_ok());
        assert!(Timestamp::parse("2024-02-29T00:00:00Z").is_ok());
        assert!(Timestamp::parse("1900-02-29T00:00:00Z").is_err());
        assert!(Timestamp::parse("2100-02-29T00:00:00Z").is_err());
    }

    #[test]
    fn rejects_invalid_input() {
        for s in [
            "",
            "2026-12-04",
            "2026-12-04T20:13:04.447",
            "2026-12-04T20:13:04.447+09:00",
            "2026-13-01T00:00:00Z",
            "2026-00-10T00:00:00Z",
            "2026-04-31T00:00:00Z",
            "2026-12-04T24:00:00Z",
            "2026-12-04T00:60:00Z",
            "2026-12-04T00:00:60Z",
            "2026-12-04T00:00:00.Z",
            "2026-12-04 00:00:00Z",
            "2026-12-04T00:00:00.1234567890Z",
            "２０２６-12-04T00:00:00Z",
            "+026-12-04T00:00:00Z",
        ] {
            assert!(matches!(Timestamp::parse(s), Err(Error::Parse(_))), "{s:?}");
        }
    }

    #[test]
    fn orders_chronologically() {
        let a = Timestamp::parse("2026-01-01T00:00:00Z").unwrap();
        let b = Timestamp::parse("2026-01-01T00:00:00.001Z").unwrap();
        assert!(a < b);
    }
}
