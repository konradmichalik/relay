//! The lenient `Expires` date algorithm of RFC 6265 §5.1.1, which accepts the
//! IMF-fixdate, RFC 850 and asctime forms as well as the dashed variants servers send.

use std::time::{Duration, SystemTime, UNIX_EPOCH};

const MONTHS: [&str; 12] = [
    "jan", "feb", "mar", "apr", "may", "jun", "jul", "aug", "sep", "oct", "nov", "dec",
];

#[derive(Default)]
struct Parts {
    time: Option<(u64, u64, u64)>,
    day: Option<u64>,
    month: Option<u64>,
    year: Option<u64>,
}

/// The point in time `text` names, or `None` when it is not a cookie date.
/// Dates before 1970 come back as the epoch: they are expired either way.
pub(super) fn parse(text: &str) -> Option<SystemTime> {
    let mut parts = Parts::default();
    for token in text.split(is_delimiter).filter(|token| !token.is_empty()) {
        if parts.time.is_none()
            && let Some(time) = time_of(token)
        {
            parts.time = Some(time);
        } else if parts.day.is_none()
            && let Some(day) = leading_number(token, 1, 2)
        {
            parts.day = Some(day);
        } else if parts.month.is_none()
            && let Some(month) = month_of(token)
        {
            parts.month = Some(month);
        } else if parts.year.is_none()
            && let Some(year) = leading_number(token, 2, 4)
        {
            parts.year = Some(year);
        }
    }
    to_time(&parts)
}

fn is_delimiter(c: char) -> bool {
    matches!(c, '\t' | ' '..='/' | ';'..='@' | '['..='`' | '{'..='~')
}

/// `min..=max` digits at the start of `token`, followed by nothing or a non-digit.
fn leading_number(token: &str, min: usize, max: usize) -> Option<u64> {
    let digits = token.bytes().take_while(u8::is_ascii_digit).count();
    if !(min..=max).contains(&digits) {
        return None;
    }
    token[..digits].parse().ok()
}

fn time_of(token: &str) -> Option<(u64, u64, u64)> {
    let mut fields = token.splitn(3, ':');
    let hour = exact_number(fields.next()?)?;
    let minute = exact_number(fields.next()?)?;
    let second = leading_number(fields.next()?, 1, 2)?;
    Some((hour, minute, second))
}

fn exact_number(field: &str) -> Option<u64> {
    let valid = (1..=2).contains(&field.len()) && field.bytes().all(|b| b.is_ascii_digit());
    valid.then(|| field.parse().ok()).flatten()
}

fn month_of(token: &str) -> Option<u64> {
    let prefix = token.get(..3)?.to_ascii_lowercase();
    let index = MONTHS.iter().position(|month| *month == prefix)?;
    u64::try_from(index + 1).ok()
}

fn to_time(parts: &Parts) -> Option<SystemTime> {
    let (hour, minute, second) = parts.time?;
    let day = parts.day?;
    let month = parts.month?;
    let year = match parts.year? {
        year @ 70..=99 => year + 1900,
        year @ 0..=69 => year + 2000,
        year => year,
    };
    let valid =
        (1..=31).contains(&day) && year >= 1601 && hour <= 23 && minute <= 59 && second <= 59;
    if !valid {
        return None;
    }
    let seconds = days_from_civil(year, month, day) * 86_400
        + i64::try_from(hour * 3600 + minute * 60 + second).ok()?;
    Some(u64::try_from(seconds).map_or(UNIX_EPOCH, |s| UNIX_EPOCH + Duration::from_secs(s)))
}

/// Days since 1970-01-01 in the proleptic Gregorian calendar (Howard Hinnant's algorithm).
fn days_from_civil(year: u64, month: u64, day: u64) -> i64 {
    let year = i64::try_from(year).unwrap_or(i64::MAX / 1024) - i64::from(month <= 2);
    let month = i64::try_from(month).unwrap_or(1);
    let day = i64::try_from(day).unwrap_or(1);
    let era = year.div_euclid(400);
    let year_of_era = year - era * 400;
    let day_of_year = (153 * (month + if month > 2 { -3 } else { 9 }) + 2) / 5 + day - 1;
    let day_of_era = year_of_era * 365 + year_of_era / 4 - year_of_era / 100 + day_of_year;
    era * 146_097 + day_of_era - 719_468
}

#[cfg(test)]
mod tests {
    use super::*;

    fn seconds(text: &str) -> Option<u64> {
        parse(text).map(|time| {
            time.duration_since(UNIX_EPOCH)
                .expect("after epoch")
                .as_secs()
        })
    }

    #[test]
    fn imf_fixdate() {
        assert_eq!(
            seconds("Wed, 21 Oct 2026 07:28:00 GMT"),
            Some(1_792_567_680)
        );
    }

    #[test]
    fn dashed_and_two_digit_year_forms() {
        assert_eq!(
            seconds("Wed, 21-Oct-2026 07:28:00 GMT"),
            Some(1_792_567_680)
        );
        assert_eq!(
            seconds("Wednesday, 21-Oct-26 07:28:00 GMT"),
            Some(1_792_567_680)
        );
    }

    #[test]
    fn asctime() {
        assert_eq!(seconds("Wed Oct 21 07:28:00 2026"), Some(1_792_567_680));
    }

    #[test]
    fn leap_day_and_epoch() {
        assert_eq!(seconds("Thu, 01 Jan 1970 00:00:00 GMT"), Some(0));
        assert_eq!(
            seconds("Thu, 29 Feb 2024 00:00:00 GMT"),
            Some(1_709_164_800)
        );
    }

    #[test]
    fn dates_before_the_epoch_are_the_epoch() {
        assert_eq!(seconds("Sat, 01 Jan 1601 00:00:00 GMT"), Some(0));
    }

    #[test]
    fn invalid_dates_are_rejected() {
        assert_eq!(parse("tomorrow"), None);
        assert_eq!(parse("Wed, 32 Oct 2026 07:28:00 GMT"), None);
        assert_eq!(parse("Wed, 21 Foo 2026 07:28:00 GMT"), None);
        assert_eq!(parse("Wed, 21 Oct 2026 24:00:00 GMT"), None);
        assert_eq!(parse("Wed, 21 Oct 1500 07:28:00 GMT"), None);
    }
}
