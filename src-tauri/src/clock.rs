//! Dates without a date library: days since 1970, the PC's local day, and when Sol's RNG
//! resets daily rewards (midnight UK time).

use std::time::{SystemTime, UNIX_EPOCH};

pub fn unix_now() -> i64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_secs() as i64).unwrap_or(0)
}

/// Days since 1970-01-01 for a calendar date (Howard Hinnant's days_from_civil).
pub fn days_from_civil(y: i64, m: i64, d: i64) -> i64 {
    let y = if m <= 2 { y - 1 } else { y };
    let era = y.div_euclid(400);
    let yoe = y - era * 400;
    let mp = (m + 9) % 12;
    let doy = (153 * mp + 2) / 5 + d - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    era * 146_097 + doe - 719_468
}

/// (year, month, day) for days since 1970-01-01.
pub fn civil_from_days(days: i64) -> (i64, i64, i64) {
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    (if m <= 2 { yoe + era * 400 + 1 } else { yoe + era * 400 }, m, d)
}

/// Today on the PC's clock, as days since 1970-01-01.
pub fn local_day() -> i64 {
    use windows_sys::Win32::System::SystemInformation::GetLocalTime;
    let t = unsafe {
        let mut t = std::mem::zeroed();
        GetLocalTime(&mut t);
        t
    };
    days_from_civil(t.wYear as i64, t.wMonth as i64, t.wDay as i64)
}

/// The last Sunday of a month, as days since 1970.
fn last_sunday(y: i64, m: i64) -> i64 {
    let (ny, nm) = if m == 12 { (y + 1, 1) } else { (y, m + 1) };
    let last = days_from_civil(ny, nm, 1) - 1;
    let weekday = (last + 4).rem_euclid(7); // 0 = Sunday (1970-01-01 was a Thursday)
    last - weekday
}

/// How far UK time is ahead of UTC at `t`: an hour in summer time (last Sunday of March to
/// last Sunday of October, 01:00 UTC), else none.
fn uk_ahead(t: i64) -> i64 {
    let (y, _, _) = civil_from_days(t.div_euclid(86_400));
    let start = last_sunday(y, 3) * 86_400 + 3600;
    let end = last_sunday(y, 10) * 86_400 + 3600;
    if (start..end).contains(&t) { 3600 } else { 0 }
}

/// The game resets daily rewards at midnight UK time; look a minute after, and again a few
/// times later in case Roblox was busy (as MMacro does).
const DAILY_AFTER: i64 = 60;
const DAILY_AGAIN: [i64; 3] = [5 * 60, 10 * 60, 60 * 60];

/// When to next look for the daily rewards window, in unix seconds.
pub fn next_daily(now: i64) -> i64 {
    let today = now.div_euclid(86_400);
    (today - 1..=today + 2)
        .flat_map(|d| {
            let midnight = d * 86_400 - uk_ahead(d * 86_400);
            let first = midnight + DAILY_AFTER;
            std::iter::once(first).chain(DAILY_AGAIN.iter().map(move |a| first + a))
        })
        .filter(|&t| t > now)
        .min()
        .unwrap_or(now + 86_400)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn civil_round_trip() {
        for d in [-1000, 0, 19_000, 20_786, 30_000] {
            let (y, m, day) = civil_from_days(d);
            assert_eq!(days_from_civil(y, m, day), d);
        }
        assert_eq!(civil_from_days(0), (1970, 1, 1));
    }

    #[test]
    fn uk_summer_time() {
        // 2026: BST from 29 March to 25 October
        assert_eq!(last_sunday(2026, 3), days_from_civil(2026, 3, 29));
        assert_eq!(last_sunday(2026, 10), days_from_civil(2026, 10, 25));
        assert_eq!(uk_ahead(days_from_civil(2026, 7, 1) * 86_400), 3600);
        assert_eq!(uk_ahead(days_from_civil(2026, 12, 1) * 86_400), 0);
    }

    #[test]
    fn daily_is_just_after_uk_midnight() {
        // winter: midnight UK = midnight UTC
        let noon = days_from_civil(2026, 11, 29) * 86_400 + 12 * 3600;
        assert_eq!(next_daily(noon), days_from_civil(2026, 11, 30) * 86_400 + 60);
        // the follow-up looks come after the first
        let first = next_daily(noon);
        assert_eq!(next_daily(first), first + 5 * 60);
        // summer: midnight UK = 23:00 UTC the day before
        let summer_noon = days_from_civil(2026, 7, 1) * 86_400 + 12 * 3600;
        assert_eq!(next_daily(summer_noon), days_from_civil(2026, 7, 1) * 86_400 + 23 * 3600 + 60);
    }
}
