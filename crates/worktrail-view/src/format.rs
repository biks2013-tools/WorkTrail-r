//! Port of app/Sources/WorktreeKit/Models.swift (`Format`: dates and sizes as the app shows them)
//!
//! Foundation formats in the user's locale and time zone. The time zone is a parameter here, and the locale one of
//! [`FormatLocale`]: the user's Mac runs en_US with the region set to Greece (`en_US@rg=grzzzz`), which gives
//! "2 Nov 2026 at 11:15 AM" and sizes with a decimal comma ("1,5 MB"); en_US and en_GB are there to compare.
//! The outputs were measured on macOS 26 (Foundation's `Date.FormatStyle` and `ByteCountFormatter`).

use jiff::Timestamp;
use jiff::civil::DateTime;
use jiff::tz::TimeZone;

/// The locales the formats were measured in.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FormatLocale {
    /// `en_US@rg=grzzzz`, the user's: "2 Nov 2026 at 11:15 AM", "2 Nov at 11:15 AM", "1,5 MB".
    EnUsRegionGr,
    /// `en_US`: "Nov 2, 2026 at 11:15 AM", "Nov 2 at 11:15 AM", "1.5 MB".
    EnUs,
    /// `en_GB`: "2 Nov 2026 at 11:15" (hour without a leading zero), "2 Nov at 11:15" (with one), "1.5 MB".
    EnGb,
}

const MONTHS: [&str; 12] = ["Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec"];
/// Foundation puts a narrow no-break space before "AM" and "PM".
const BEFORE_PERIOD: char = '\u{202F}';

/// "2026-11-02T09:15:00Z" or "2026-11-10T10:00" → "2 Nov 2026 at 11:15 AM" in the user's time zone (the Swift's
/// comment says "2 Nov 2026, 11:15", which is not what Foundation gives in the user's locale); the text itself when
/// it is neither.
pub fn date(text: Option<&str>, zone: &TimeZone, locale: FormatLocale) -> String {
    let Some(text) = text.filter(|text| !text.is_empty()) else { return String::new() };
    match internet_date_time(text).or_else(|| local_minutes(text, zone)) {
        Some(moment) => long(moment, zone, locale),
        None => text.to_string(),
    }
}

/// The same moment in short, without the year, for a narrow place: "10 Dec at 11:36 PM"; a text that is not an ISO
/// 8601 moment with its zone goes to [`date`].
pub fn brief(text: Option<&str>, zone: &TimeZone, locale: FormatLocale) -> String {
    let Some(text) = text.filter(|text| !text.is_empty()) else { return String::new() };
    match internet_date_time(text) {
        Some(moment) => short(moment, zone, locale),
        None => date(Some(text), zone, locale),
    }
}

/// `ByteCountFormatter.string(fromByteCount:countStyle: .file)`: powers of 1000; "Zero KB"; "1 byte", "999 bytes";
/// KB without decimals, MB with one, GB and above with two, rounded half up, trailing zeros dropped, and the next
/// unit when the rounding reaches 1000.
pub fn size(bytes: i64, locale: FormatLocale) -> String {
    if bytes == 0 {
        return "Zero KB".to_string();
    }
    let sign = if bytes < 0 { "-" } else { "" };
    let magnitude = i128::from(bytes).abs();
    if magnitude < 1000 {
        return format!("{sign}{magnitude} {}", if magnitude == 1 { "byte" } else { "bytes" });
    }
    const UNITS: [(&str, u32); 6] = [("KB", 0), ("MB", 1), ("GB", 2), ("TB", 2), ("PB", 2), ("EB", 2)];
    let mut unit = 1000_i128;
    for (index, (name, decimals)) in UNITS.iter().enumerate() {
        let scale = 10_i128.pow(*decimals);
        let rounded = (magnitude * scale + unit / 2) / unit;
        if rounded >= 1000 * scale && index + 1 < UNITS.len() {
            unit *= 1000;
            continue;
        }
        let whole = rounded / scale;
        let mut fraction = format!("{:0width$}", rounded % scale, width = *decimals as usize);
        while fraction.ends_with('0') {
            fraction.pop();
        }
        let separator = if locale == FormatLocale::EnUsRegionGr { "," } else { "." };
        return if fraction.is_empty() {
            format!("{sign}{whole} {name}")
        } else {
            format!("{sign}{whole}{separator}{fraction} {name}")
        };
    }
    unreachable!("the last unit always answers")
}

/// What `ISO8601DateFormatter` reads, with `.withInternetDateTime` and then with `.withFractionalSeconds` too:
/// "2026-11-02T09:15:00Z", "2026-11-02T10:15:00+02:00", "2026-12-03T09:00:00.000Z". The zone is "Z", "GMT",
/// "±hh", "±hhmm" or "±hh:mm". As Foundation does, hour 24 and days past the month's end run on into the next day
/// ("2026-02-29T10:00:00Z" is 1 March). Foundation also reads some shapes this does not (five-digit years, "+2:00").
pub fn internet_date_time(text: &str) -> Option<Timestamp> {
    let b = text.as_bytes();
    let number = |from: usize, to: usize| -> Option<i64> {
        let digits = b.get(from..to)?;
        digits.iter().all(u8::is_ascii_digit).then(|| digits.iter().fold(0, |n, d| n * 10 + i64::from(d - b'0')))
    };
    let at = |i: usize, c: u8| b.get(i) == Some(&c);
    if !(at(4, b'-') && at(7, b'-') && at(10, b'T') && at(13, b':') && at(16, b':')) {
        return None;
    }
    let (year, month, day) = (number(0, 4)?, number(5, 7)?, number(8, 10)?);
    let (hour, minute, second) = (number(11, 13)?, number(14, 16)?, number(17, 19)?);
    if !(1..=12).contains(&month) || !(1..=31).contains(&day) || hour > 24 || minute > 59 || second > 59 {
        return None;
    }
    let mut i = 19;
    let mut nanos = 0_i64;
    if at(i, b'.') {
        let digits = b[i + 1..].iter().take_while(|d| d.is_ascii_digit()).count();
        if digits == 0 {
            return None;
        }
        let kept = digits.min(9);
        nanos = number(i + 1, i + 1 + kept)? * 10_i64.pow(9 - kept as u32);
        i += 1 + digits;
    }
    let offset = match &b[i..] {
        b"Z" | b"GMT" => 0,
        [sign @ (b'+' | b'-'), rest @ ..] => {
            let (hours, minutes) = match rest.len() {
                2 => (number(i + 1, i + 3)?, 0),
                4 => (number(i + 1, i + 3)?, number(i + 3, i + 5)?),
                5 if rest[2] == b':' => (number(i + 1, i + 3)?, number(i + 4, i + 6)?),
                _ => return None,
            };
            if hours > 23 || minutes > 59 {
                return None;
            }
            let seconds = hours * 3600 + minutes * 60;
            if *sign == b'-' { -seconds } else { seconds }
        }
        _ => return None,
    };
    let days = days_from_civil(year, month, 1) + day - 1;
    let seconds = days * 86_400 + hour * 3600 + minute * 60 + second - offset;
    Timestamp::new(seconds, nanos as i32).ok()
}

/// What the Swift's `DateFormatter` with "yyyy-MM-dd'T'HH:mm" (en_US_POSIX, the current time zone) reads, as
/// measured: fields of one or more digits, spaces around the text allowed, no day or time out of range. A time the
/// clocks skip or repeat is taken as jiff's "compatible" choice (Foundation's choice there was not measured).
fn local_minutes(text: &str, zone: &TimeZone) -> Option<Timestamp> {
    let text = text.trim_matches(|c: char| c == ' ' || c == '\t');
    let (day, time) = text.split_once('T')?;
    let mut date = day.split('-');
    let mut clock = time.split(':');
    let field = |part: Option<&str>, most: usize| -> Option<i64> {
        let part = part?;
        (!part.is_empty() && part.len() <= most && part.bytes().all(|d| d.is_ascii_digit())).then(|| part.parse().ok())?
    };
    let year = field(date.next(), 9)?;
    let (month, day) = (field(date.next(), 2)?, field(date.next(), 2)?);
    let (hour, minute) = (field(clock.next(), 2)?, field(clock.next(), 2)?);
    if date.next().is_some() || clock.next().is_some() || hour > 23 || minute > 59 {
        return None;
    }
    let civil = DateTime::new(
        i16::try_from(year).ok()?,
        i8::try_from(month).ok()?,
        i8::try_from(day).ok()?,
        hour as i8,
        minute as i8,
        0,
        0,
    )
    .ok()?;
    zone.to_timestamp(civil).ok()
}

/// Days from 1970-01-01 to a day of the proleptic Gregorian calendar.
fn days_from_civil(year: i64, month: i64, day: i64) -> i64 {
    let y = if month <= 2 { year - 1 } else { year };
    let era = y.div_euclid(400);
    let yoe = y - era * 400;
    let mp = (month + 9) % 12;
    let doy = (153 * mp + 2) / 5 + day - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    era * 146_097 + doe - 719_468
}

/// `formatted(date: .abbreviated, time: .shortened)`.
fn long(moment: Timestamp, zone: &TimeZone, locale: FormatLocale) -> String {
    let t = zone.to_datetime(moment);
    let (day, month, year) = (t.day(), MONTHS[t.month() as usize - 1], t.year());
    match locale {
        FormatLocale::EnUsRegionGr => format!("{day} {month} {year} at {}", twelve(t.hour(), t.minute())),
        FormatLocale::EnUs => format!("{month} {day}, {year} at {}", twelve(t.hour(), t.minute())),
        FormatLocale::EnGb => format!("{day} {month} {year} at {}:{:02}", t.hour(), t.minute()),
    }
}

/// `formatted(.dateTime.day().month(.abbreviated).hour().minute())`.
fn short(moment: Timestamp, zone: &TimeZone, locale: FormatLocale) -> String {
    let t = zone.to_datetime(moment);
    let (day, month) = (t.day(), MONTHS[t.month() as usize - 1]);
    match locale {
        FormatLocale::EnUsRegionGr => format!("{day} {month} at {}", twelve(t.hour(), t.minute())),
        FormatLocale::EnUs => format!("{month} {day} at {}", twelve(t.hour(), t.minute())),
        FormatLocale::EnGb => format!("{day} {month} at {:02}:{:02}", t.hour(), t.minute()),
    }
}

/// "11:15 AM", "12:05 AM" for five past midnight.
fn twelve(hour: i8, minute: i8) -> String {
    let shown = if hour % 12 == 0 { 12 } else { hour % 12 };
    format!("{shown}:{minute:02}{BEFORE_PERIOD}{}", if hour < 12 { "AM" } else { "PM" })
}
