use std::time::{SystemTime, UNIX_EPOCH};

use uuid::Uuid;

pub(super) enum Dynamic {
    Value(String),
    /// `$env.NAME`; reading it is subject to trust.
    Env(String),
    Unsupported,
}

/// Interprets a `$`-name. Every call produces a fresh value.
pub(super) fn dynamic(name: &str) -> Dynamic {
    if let Some(var) = name.strip_prefix("$env.") {
        return Dynamic::Env(var.to_owned());
    }
    let value = match name {
        "$uuid" | "$random.uuid" => Uuid::new_v4().to_string(),
        "$timestamp" => now().0.to_string(),
        "$isoTimestamp" => iso_timestamp(),
        "$randomInt" => (Uuid::new_v4().as_u128() % 1000).to_string(),
        _ => return Dynamic::Unsupported,
    };
    Dynamic::Value(value)
}

fn now() -> (u64, u32) {
    let elapsed = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default();
    (elapsed.as_secs(), elapsed.subsec_micros())
}

/// UTC with microseconds, as `ijhttp` prints it: `2026-11-10T09:30:49.615256Z`.
fn iso_timestamp() -> String {
    let (secs, micros) = now();
    let days = secs / 86_400;
    let rem = secs % 86_400;
    let (year, month, day) = civil_from_days(days);
    format!(
        "{year:04}-{month:02}-{day:02}T{:02}:{:02}:{:02}.{micros:06}Z",
        rem / 3600,
        rem % 3600 / 60,
        rem % 60
    )
}

/// Howard Hinnant's `civil_from_days` for dates after 1970.
fn civil_from_days(days: u64) -> (u64, u64, u64) {
    let z = days + 719_468;
    let era = z / 146_097;
    let doe = z % 146_097;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let day = doy - (153 * mp + 2) / 5 + 1;
    let month = if mp < 10 { mp + 3 } else { mp - 9 };
    let year = yoe + era * 400 + u64::from(month <= 2);
    (year, month, day)
}

#[cfg(test)]
mod tests {
    use super::civil_from_days;

    #[test]
    fn civil_dates() {
        assert_eq!(civil_from_days(0), (1970, 1, 1));
        assert_eq!(civil_from_days(20_767), (2026, 11, 10));
        assert_eq!(civil_from_days(11_016), (2000, 2, 29));
    }
}
