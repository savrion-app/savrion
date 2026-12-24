//! Ids and times in the form the protocol uses.

use protocol::{Id, Time};
use std::time::{SystemTime, UNIX_EPOCH};

/// Now, in milliseconds since 1970.
pub fn millis_now() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_millis() as u64
}

pub fn now() -> Time {
    text(millis_now())
}

/// This many milliseconds from now.
pub fn after(ms: u64) -> Time {
    text(millis_now() + ms)
}

/// That many milliseconds before now.
pub fn ago(ms: u64) -> Time {
    text(millis_now().saturating_sub(ms))
}

/// A ULID: the time, then 80 random bits.
pub fn new_id() -> Id {
    ulid((millis_now() as u128) << 80 | random() >> 48)
}

/// 26 letters and digits, five bits each.
pub fn ulid(n: u128) -> Id {
    let letter = |i| b"0123456789ABCDEFGHJKMNPQRSTVWXYZ"[(n >> (5 * i)) as usize & 31] as char;
    (0..26).rev().map(letter).collect()
}

/// When an ID was made, in milliseconds since 1970. None: it isn't one.
pub fn made(id: &str) -> Option<u64> {
    let letter = |b| {
        b"0123456789ABCDEFGHJKMNPQRSTVWXYZ"
            .iter()
            .position(|l| *l == b)
    };
    // The first letter has only three bits left.
    if id.len() != 26 || id.as_bytes()[0] > b'7' || !id.bytes().all(|b| letter(b).is_some()) {
        return None;
    }
    let ten = id.bytes().take(10).filter_map(letter);
    Some(ten.fold(0, |n, l| n << 5 | l as u64))
}

pub fn random() -> u128 {
    let mut bytes = [0; 16];
    getrandom::fill(&mut bytes).expect("Windows can always make random numbers");
    u128::from_le_bytes(bytes)
}

/// From milliseconds since 1970. Dates: https://howardhinnant.github.io/date_algorithms.html
pub fn text(ms: u64) -> Time {
    let z = ms / 86_400_000 + 719_468;
    let doe = z % 146_097;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let day = doy - (153 * mp + 2) / 5 + 1;
    let month = if mp < 10 { mp + 3 } else { mp - 9 };
    let year = yoe + z / 146_097 * 400 + u64::from(month <= 2);
    let s = ms / 1000;
    let (hour, minute, second, ms) = (s / 3600 % 24, s / 60 % 60, s % 60, ms % 1000);
    format!("{year:04}-{month:02}-{day:02}T{hour:02}:{minute:02}:{second:02}.{ms:03}Z")
}

/// Whether two texts are the same moment, less than a minute apart: agents write one time in more than one way.
pub fn same(a: &str, b: &str) -> bool {
    let close = |a: u64, b: u64| a.abs_diff(b) < 60_000;
    a == b || millis(a).zip(millis(b)).is_some_and(|(a, b)| close(a, b))
}

/// Back to milliseconds since 1970.
pub fn millis(time: &str) -> Option<u64> {
    let utc = time
        .strip_suffix('Z')
        .or_else(|| time.strip_suffix("+00:00"))?;
    let date = utc.get(..19)?;
    let n = |from: usize, to: usize| {
        let digits = date.get(from..to)?;
        if !digits.bytes().all(|b| b.is_ascii_digit()) {
            return None;
        }
        digits.parse::<u64>().ok()
    };
    if date.get(4..5)? != "-"
        || date.get(7..8)? != "-"
        || date.get(10..11)? != "T"
        || date.get(13..14)? != ":"
        || date.get(16..17)? != ":"
    {
        return None;
    }
    let mut ms = 0;
    if utc.len() > 19 {
        let digits = utc[19..].strip_prefix('.')?;
        if digits.is_empty() || !digits.bytes().all(|b| b.is_ascii_digit()) {
            return None;
        }
        for (digit, factor) in digits.bytes().zip([100, 10, 1]) {
            ms += u64::from(digit - b'0') * factor;
        }
    }
    let (year, month, day) = (n(0, 4)?, n(5, 7)?, n(8, 10)?);
    let (hour, minute, second) = (n(11, 13)?, n(14, 16)?, n(17, 19)?);
    let last = match month {
        2 if year % 4 == 0 && (year % 100 != 0 || year % 400 == 0) => 29,
        2 => 28,
        4 | 6 | 9 | 11 => 30,
        1..=12 => 31,
        _ => return None,
    };
    if year < 1970 || day == 0 || day > last || hour > 23 || minute > 59 || second > 59 {
        return None;
    }
    let year = year - u64::from(month <= 2);
    let yoe = year % 400;
    let doy = (153 * ((month + 9) % 12) + 2) / 5 + day - 1;
    let days = year / 400 * 146_097 + yoe * 365 + yoe / 4 - yoe / 100 + doy - 719_468;
    let seconds = days * 86_400 + hour * 3600 + minute * 60 + second;
    Some(seconds * 1000 + ms)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn invalid_deadlines_cannot_turn_into_earlier_times() {
        for at in [
            "2026-13-01T10:00:00Z",
            "2026-02-29T10:00:00Z",
            "2026-04-31T10:00:00Z",
            "2026-03-00T10:00:00Z",
            "0000-01-01T00:00:00Z",
            "1969-12-31T23:59:59Z",
            "2026/12/14T13:19:08Z",
            "2026-12-14T24:00:00Z",
            "2026-12-14T23:60:00Z",
            "2026-12-14T23:59:60Z",
            "2026-12-14T23:59:00.badZ",
            "2026-12-14T23:59:00Zx",
        ] {
            assert_eq!(millis(at), None, "{at}");
        }
    }

    #[test]
    fn times_go_there_and_back() {
        assert_eq!(text(1_797_254_348_120), "2026-12-14T13:19:08.120Z");
        for ms in [
            0,
            951_782_399_999,
            951_782_400_000,
            1_797_254_348_120,
            1_830_297_600_000,
            4_102_444_800_000,
        ] {
            assert_eq!(millis(&text(ms)), Some(ms));
        }
        assert_eq!(millis("2026-12-14T13:19:08Z"), Some(1_797_254_348_000));
        assert_eq!(
            millis("2026-12-14T13:19:08.1+00:00"),
            Some(1_797_254_348_100)
        );
        assert_eq!(
            millis("2026-12-14T13:19:08.123456Z"),
            Some(1_797_254_348_123)
        );
        assert_eq!(millis("yesterday"), None);
    }

    #[test]
    fn ids_sort_by_time() {
        let a = new_id();
        std::thread::sleep(std::time::Duration::from_millis(3));
        assert!(a.len() == 26 && a < new_id());
    }
}
