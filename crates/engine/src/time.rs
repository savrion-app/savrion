//! Ids and times in the form the protocol uses.

use protocol::{Id, Time};
use std::time::{SystemTime, UNIX_EPOCH};

fn millis_now() -> u64 {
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

/// Back to milliseconds since 1970.
pub fn millis(time: &str) -> Option<u64> {
    let n = |from: usize, to: usize| time.get(from..to)?.parse::<u64>().ok();
    let (year, month, day) = (n(0, 4)?, n(5, 7)?, n(8, 10)?);
    let year = year - u64::from(month <= 2);
    let yoe = year % 400;
    let doy = (153 * ((month + 9) % 12) + 2) / 5 + day - 1;
    let days = year / 400 * 146_097 + yoe * 365 + yoe / 4 - yoe / 100 + doy - 719_468;
    let seconds = days * 86_400 + n(11, 13)? * 3600 + n(14, 16)? * 60 + n(17, 19)?;
    Some(seconds * 1000 + n(20, 23).unwrap_or(0))
}

#[cfg(test)]
mod tests {
    use super::*;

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
        assert_eq!(millis("yesterday"), None);
    }

    #[test]
    fn ids_sort_by_time() {
        let a = new_id();
        std::thread::sleep(std::time::Duration::from_millis(3));
        assert!(a.len() == 26 && a < new_id());
    }
}
