//! Moments as JavaScript reads them from text (`Date.parse`), for what upstream computes from dates: the days
//! between two versions, how long a workstream has been quiet, the day a chapter of the story is about.

use jiff::civil::DateTime;
use jiff::tz::TimeZone;
use jiff::{Timestamp, ZonedDateTime};

/// The milliseconds since 1970 of a moment written as upstream's data writes it: `yyyy-MM-dd` (a day, in UTC),
/// or a day and a time with "Z" or an offset, or without either (then the machine's own time). None for
/// anything else, where JavaScript's `Date.parse` gives NaN or reads another notation; the tree's files hold
/// only these.
pub fn parse_ms(text: &str) -> Option<f64> {
    let ms = |at: Timestamp| at.as_millisecond() as f64;
    let bytes = text.as_bytes();
    let day = bytes.len() >= 10 && bytes[..10].iter().enumerate().all(|(i, b)| if i == 4 || i == 7 { *b == b'-' } else { b.is_ascii_digit() });
    if !day {
        return None;
    }
    if text.len() == 10 {
        return format!("{text}T00:00:00Z").parse::<Timestamp>().ok().map(ms);
    }
    if bytes[10] != b'T' {
        return None;
    }
    let rest = &text[11..];
    if rest.ends_with('Z') || rest.contains(['+', '-']) {
        return text.parse::<Timestamp>().ok().map(ms);
    }
    let civil: DateTime = text.parse().ok()?;
    TimeZone::system().to_timestamp(civil).ok().map(ms)
}

/// The moment in the machine's own time zone.
pub fn local(ms: f64) -> Option<ZonedDateTime> {
    Timestamp::from_millisecond(ms as i64).ok().map(|at| at.to_zoned_datetime(TimeZone::system()))
}

#[cfg(test)]
mod tests {
    use super::parse_ms;

    #[test]
    fn moments_are_read_as_javascript_reads_them() {
        assert_eq!(parse_ms("2026-01-05"), Some(1_767_571_200_000.0));
        assert_eq!(parse_ms("2026-01-05T10:00:00Z"), Some(1_767_607_200_000.0));
        assert_eq!(parse_ms("2026-01-05T10:00:00.250Z"), Some(1_767_607_200_250.0));
        assert_eq!(parse_ms("2026-01-05T12:00:00+02:00"), Some(1_767_607_200_000.0));
        assert_eq!(parse_ms("2026-01-05T10:00Z"), Some(1_767_607_200_000.0));
        assert_eq!(parse_ms(""), None);
        assert_eq!(parse_ms("yesterday"), None);
        assert_eq!(parse_ms("2026-13-05"), None);
    }
}
