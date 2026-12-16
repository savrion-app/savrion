//! The clock of this computer, with its time zone. With `--fake`, `SAVRION_FAKE_CLOCK` names a file that pretends one.

#[cfg(any(windows, test))]
use super::when;
use crate::time;
use std::path::PathBuf;

pub enum Clock {
    Real,
    /// `2026-12-14T06:59:00Z 60`: the moment, and how many minutes the zone is ahead of UTC then.
    Pretend(PathBuf),
}

impl Clock {
    pub fn new(fake: bool) -> Self {
        match std::env::var_os("SAVRION_FAKE_CLOCK") {
            Some(file) if fake => Self::Pretend(file.into()),
            _ => Self::Real,
        }
    }

    pub fn pretends(&self) -> bool {
        matches!(self, Self::Pretend(_))
    }

    pub fn now(&self) -> i64 {
        let real = || time::millis(&time::now()).unwrap_or(0) as i64;
        match self {
            Self::Real => real(),
            Self::Pretend(file) => read(file).map_or_else(real, |(at, _)| at),
        }
    }

    /// How far the clock on the wall is ahead of UTC at that moment, in milliseconds.
    pub fn zone(&self, at: i64) -> i64 {
        match self {
            Self::Real => local(at).map_or(0, |wall| wall - at.div_euclid(1000) * 1000),
            Self::Pretend(file) => read(file).map_or(0, |(_, zone)| zone),
        }
    }
}

fn read(file: &std::path::Path) -> Option<(i64, i64)> {
    // A test may be writing it right now.
    let text = (0..20).find_map(|_| {
        let text = std::fs::read_to_string(file)
            .ok()
            .filter(|t| t.ends_with('\n'));
        if text.is_none() {
            std::thread::sleep(std::time::Duration::from_millis(5));
        }
        text
    })?;
    let (at, zone) = text.trim().split_once(' ')?;
    Some((time::millis(at)? as i64, zone.parse::<i64>().ok()? * 60_000))
}

/// What the clock on the wall shows at that moment, to the second. With the rules of that year for summer time.
#[cfg(windows)]
fn local(at: i64) -> Option<i64> {
    use windows_sys::Win32::Foundation::SYSTEMTIME;
    use windows_sys::Win32::System::Time::SystemTimeToTzSpecificLocalTimeEx;
    let ((year, month, day), s) = (
        when::date(at.div_euclid(when::DAY)),
        at.rem_euclid(when::DAY) / 1000,
    );
    let utc = SYSTEMTIME {
        wYear: year.try_into().ok()?,
        wMonth: month as u16,
        wDayOfWeek: 0,
        wDay: day as u16,
        wHour: (s / 3600) as u16,
        wMinute: (s / 60 % 60) as u16,
        wSecond: (s % 60) as u16,
        wMilliseconds: 0,
    };
    let mut wall = utc;
    // SAFETY: both live on this stack, and without a zone Windows uses its own.
    if unsafe { SystemTimeToTzSpecificLocalTimeEx(std::ptr::null(), &utc, &mut wall) } == 0 {
        return None;
    }
    let days = when::days(wall.wYear.into(), wall.wMonth.into(), wall.wDay.into());
    let s = i64::from(wall.wHour) * 3600 + i64::from(wall.wMinute) * 60 + i64::from(wall.wSecond);
    Some(days * when::DAY + s * 1000)
}

#[cfg(unix)]
fn local(at: i64) -> Option<i64> {
    // SAFETY: `tm` is only numbers and a pointer we don't use, and localtime_r fills it.
    let mut tm: libc::tm = unsafe { std::mem::zeroed() };
    let t = at.div_euclid(1000) as libc::time_t;
    if unsafe { libc::localtime_r(&t, &mut tm) }.is_null() {
        return None;
    }
    let offset = tm.tm_gmtoff;
    #[cfg(target_pointer_width = "32")]
    let offset = i64::from(offset);
    Some((offset + t as i64) * 1000)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Whatever the zone of this computer: it has a sensible distance to UTC, in whole quarters of an hour.
    #[test]
    fn this_computer_knows_its_zone() {
        for at in (0..400).map(|n| 1_767_225_600_123 + n * when::DAY) {
            let ahead = Clock::Real.zone(at) / 60_000;
            assert!((-720..=840).contains(&ahead) && ahead % 15 == 0, "{ahead}");
        }
    }

    #[test]
    fn a_pretend_clock_comes_from_a_file() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("clock");
        std::fs::write(&file, "2026-12-14T06:00:00Z 60\n").unwrap();
        let c = Clock::Pretend(file);
        assert_eq!((c.now(), c.zone(0)), (1_797_228_000_000, 3_600_000));
    }
}
