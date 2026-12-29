//! Python built-in behaviour the parsers rely on, reproduced exactly on the
//! inputs we accept: `int(str)`, `str.isdigit`, `str.strip`, and the
//! `datetime` arithmetic used for log timestamps. Every function returns
//! None where Python would raise, and the caller then hands the line back to
//! Python so the very same exception happens there.

/// ASCII part of Python's `str.isspace` (used by `str.strip()` and `int()`).
pub fn is_py_space(b: u8) -> bool {
    matches!(b, 0x09..=0x0d | 0x1c..=0x1f | b' ')
}

/// `s.isdigit()` for ASCII strings.
pub fn isdigit(s: &str) -> bool {
    !s.is_empty() && s.bytes().all(|b| b.is_ascii_digit())
}

/// `int(s)` (base 10) as a normalised decimal string, or None for ValueError.
pub fn int_str(s: &str) -> Option<String> {
    let b = s.as_bytes();
    let (mut lo, mut hi) = (0, b.len());
    while lo < hi && is_py_space(b[lo]) {
        lo += 1;
    }
    while hi > lo && is_py_space(b[hi - 1]) {
        hi -= 1;
    }
    let mut t = &b[lo..hi];
    let mut neg = false;
    if let Some(&c) = t.first() {
        if c == b'+' || c == b'-' {
            neg = c == b'-';
            t = &t[1..];
        }
    }
    if t.is_empty() || !t[0].is_ascii_digit() || !t[t.len() - 1].is_ascii_digit() {
        return None;
    }
    let mut digits = String::with_capacity(t.len());
    let mut prev_us = false;
    for &c in t {
        if c == b'_' {
            if prev_us {
                return None;
            }
            prev_us = true;
        } else if c.is_ascii_digit() {
            prev_us = false;
            digits.push(c as char);
        } else {
            return None;
        }
    }
    if digits.len() > 4000 {
        return None; // Python's int max-digits limit; let Python raise it
    }
    let trimmed = digits.trim_start_matches('0');
    if trimmed.is_empty() {
        return Some("0".into());
    }
    Some(if neg { format!("-{trimmed}") } else { trimmed.to_string() })
}

/// A normalised decimal that fits in i64, as an i64.
pub fn small(n: &str) -> Option<i64> {
    n.parse::<i64>().ok()
}

/// `str.lower()` / slicing helpers for ASCII text.
pub fn head(s: &str, n: usize) -> &str {
    if s.len() <= n { s } else { &s[..n] }
}

// ------------------------------------------------------------------ time

/// Days since 1970-01-01 for a proleptic Gregorian date (Howard Hinnant).
pub fn days_from_civil(y: i64, m: i64, d: i64) -> i64 {
    let y = if m <= 2 { y - 1 } else { y };
    let era = if y >= 0 { y } else { y - 399 } / 400;
    let yoe = y - era * 400;
    let mp = (m + 9) % 12;
    let doy = (153 * mp + 2) / 5 + d - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    era * 146097 + doe - 719468
}

pub fn civil_from_days(z: i64) -> (i64, i64, i64) {
    let z = z + 719468;
    let era = if z >= 0 { z } else { z - 146096 } / 146097;
    let doe = z - era * 146097;
    let yoe = (doe - doe / 1460 + doe / 36524 - doe / 146096) / 365;
    let y = yoe + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    (if m <= 2 { y + 1 } else { y }, m, d)
}

fn leap(y: i64) -> bool {
    (y % 4 == 0 && y % 100 != 0) || y % 400 == 0
}

pub fn month_days(y: i64, m: i64) -> i64 {
    match m {
        1 | 3 | 5 | 7 | 8 | 10 | 12 => 31,
        4 | 6 | 9 | 11 => 30,
        2 if leap(y) => 29,
        _ => 28,
    }
}

/// A UTC instant with microsecond precision.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Instant {
    pub micros: i64,
}

/// Years Mobius will format itself. Outside this range Python's behaviour is
/// platform-specific (strftime padding, gmtime limits), so we defer.
const MIN_YEAR: i64 = 1000;
const MAX_YEAR: i64 = 3000;

impl Instant {
    /// `datetime(y, m, d, h, mi, s, tzinfo=utc)`; None where Python raises
    /// or where we choose not to follow (years outside 1000..=3000).
    pub fn from_parts(y: i64, m: i64, d: i64, h: i64, mi: i64, s: i64, us: i64) -> Option<Instant> {
        if !(MIN_YEAR..=MAX_YEAR).contains(&y) || !(1..=12).contains(&m) || d < 1 || d > month_days(y, m)
            || !(0..24).contains(&h) || !(0..60).contains(&mi) || !(0..60).contains(&s) || !(0..1_000_000).contains(&us) {
            return None;
        }
        let secs = days_from_civil(y, m, d) * 86400 + h * 3600 + mi * 60 + s;
        Some(Instant { micros: secs * 1_000_000 + us })
    }

    /// `datetime.fromtimestamp(t, tz=utc)` for a float, including CPython's
    /// round-half-even to microseconds.
    pub fn from_float_timestamp(t: f64) -> Option<Instant> {
        if !t.is_finite() || t < 0.0 || t > 32_535_215_999.0 {
            return None;
        }
        let mut int_part = t.trunc();
        let frac = (t - int_part) * 1e6;
        let mut r = frac.round();
        if (frac - r).abs() == 0.5 {
            r = 2.0 * (frac / 2.0).round();
        }
        if r >= 1e6 {
            r -= 1e6;
            int_part += 1.0;
        }
        let inst = Instant { micros: (int_part as i64) * 1_000_000 + r as i64 };
        let (y, ..) = inst.parts();
        if !(MIN_YEAR..=MAX_YEAR).contains(&y) {
            return None;
        }
        Some(inst)
    }

    pub fn parts(self) -> (i64, i64, i64, i64, i64, i64, i64) {
        let secs = self.micros.div_euclid(1_000_000);
        let us = self.micros.rem_euclid(1_000_000);
        let days = secs.div_euclid(86400);
        let sod = secs.rem_euclid(86400);
        let (y, m, d) = civil_from_days(days);
        (y, m, d, sod / 3600, sod % 3600 / 60, sod % 60, us)
    }

    /// Mobius' `_utc`: `YYYY-MM-DDTHH:MM:SS.mmmZ`.
    pub fn iso_ms(self) -> String {
        let (y, m, d, h, mi, s, us) = self.parts();
        format!("{y:04}-{m:02}-{d:02}T{h:02}:{mi:02}:{s:02}.{:03}Z", us / 1000)
    }

    pub fn now() -> Instant {
        let d = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap_or_default();
        Instant { micros: d.as_micros() as i64 }
    }
}

pub fn month_index(name: &str) -> Option<i64> {
    ["Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec"]
        .iter()
        .position(|m| *m == name)
        .map(|i| i as i64 + 1)
}

/// Mobius' `_syslog_time(month, day, clock, year)`: a year-less syslog
/// stamp takes the current UTC year, minus one if that lands more than 30
/// days in the future (a December line read in January).
pub fn syslog_time(month: &str, day: &str, clock: &str, year: Option<&str>, now: Instant) -> Option<Instant> {
    let m = month_index(month)?;
    let mut hms = clock.split(':').map(|x| int_str(x).and_then(|v| small(&v)));
    let (h, mi, s) = (hms.next()??, hms.next()??, hms.next()??);
    if hms.next().is_some() {
        return None;
    }
    let d = small(&int_str(day)?)?;
    let y = match year {
        Some(y) => small(&int_str(y)?)?,
        None => now.parts().0,
    };
    let dt = Instant::from_parts(y, m, d, h, mi, s, 0)?;
    if year.is_none() {
        let diff = dt.micros - now.micros;
        if diff.div_euclid(86_400_000_000) > 30 {
            return Instant::from_parts(y - 1, m, d, h, mi, s, 0);
        }
    }
    Some(dt)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn python_int() {
        assert_eq!(int_str(" 007 ").as_deref(), Some("7"));
        assert_eq!(int_str("-0").as_deref(), Some("0"));
        assert_eq!(int_str("1_000").as_deref(), Some("1000"));
        assert_eq!(int_str("+5").as_deref(), Some("5"));
        for bad in ["", "1__0", "_1", "1_", "0x10", "1.0", "- 1"] {
            assert_eq!(int_str(bad), None, "{bad}");
        }
    }

    #[test]
    fn timestamps() {
        let t = Instant::from_float_timestamp(1_700_000_000.000_5).unwrap();
        assert_eq!(t.iso_ms(), "2023-11-14T22:13:20.000Z");
        assert_eq!(civil_from_days(days_from_civil(2024, 2, 29)), (2024, 2, 29));
        assert!(Instant::from_parts(2023, 2, 29, 0, 0, 0, 0).is_none());
    }
}
