//! World clock: `time in Paris`.

use chrono::{DateTime, Offset, Utc};
use chrono_tz::{Tz, TZ_VARIANTS};

/// Places that are not the name of a time zone.
const ALIASES: &[(&str, Tz)] = &[
    ("cambodia", Tz::Asia__Phnom_Penh),
    ("japan", Tz::Asia__Tokyo),
    ("china", Tz::Asia__Shanghai),
    ("beijing", Tz::Asia__Shanghai),
    ("korea", Tz::Asia__Seoul),
    ("thailand", Tz::Asia__Bangkok),
    ("vietnam", Tz::Asia__Ho_Chi_Minh),
    ("hanoi", Tz::Asia__Bangkok),
    ("india", Tz::Asia__Kolkata),
    ("delhi", Tz::Asia__Kolkata),
    ("mumbai", Tz::Asia__Kolkata),
    ("england", Tz::Europe__London),
    ("uk", Tz::Europe__London),
    ("france", Tz::Europe__Paris),
    ("germany", Tz::Europe__Berlin),
    ("san francisco", Tz::America__Los_Angeles),
    ("seattle", Tz::America__Los_Angeles),
    ("boston", Tz::America__New_York),
    ("washington", Tz::America__New_York),
    ("utc", Tz::UTC),
];

pub fn find_zone(place: &str) -> Option<Tz> {
    let place = place.trim().to_lowercase();
    if place.len() < 2 {
        return None;
    }
    if let Some((_, tz)) = ALIASES.iter().find(|(n, _)| *n == place) {
        return Some(*tz);
    }
    TZ_VARIANTS.iter().copied().find(|tz| {
        let name = tz.name();
        let city = name.rsplit('/').next().unwrap_or(name);
        city.replace('_', " ").to_lowercase() == place
    })
}

/// Returns (time, description) for `time in <place>`.
pub fn lookup(query: &str, now: DateTime<Utc>, local_offset_secs: i32) -> Option<(String, String)> {
    let q = query.trim().to_lowercase();
    let place = q.strip_prefix("time in ").or_else(|| q.strip_prefix("time "))?;
    let tz = find_zone(place)?;
    let there = now.with_timezone(&tz);
    let diff = there.offset().fix().local_minus_utc() - local_offset_secs;
    let hours = f64::from(diff) / 3600.0;
    let relative = if diff == 0 {
        "same time as here".to_string()
    } else {
        let way = if hours > 0.0 { "ahead" } else { "behind" };
        format!("{} h {way}", hours.abs())
    };
    Some((
        there.format("%H:%M").to_string(),
        format!("{} · {} · {relative}", there.format("%A %e %B"), tz.name()),
    ))
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::TimeZone;

    #[test]
    fn paris_from_phnom_penh() {
        let now = Utc.with_ymd_and_hms(2026, 1, 15, 12, 0, 0).unwrap();
        let (time, desc) = lookup("time in Paris", now, 7 * 3600).unwrap();
        assert_eq!(time, "13:00");
        assert!(desc.contains("6 h behind"), "{desc}");
        assert!(lookup("time in nowhere", now, 0).is_none());
        assert!(lookup("timesheet", now, 0).is_none());
        assert_eq!(find_zone("new york"), Some(Tz::America__New_York));
    }
}
