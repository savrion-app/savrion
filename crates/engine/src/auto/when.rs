//! When an automation starts. Only arithmetic: the clock and the time zone come from outside, so a test can pretend any
//! moment anywhere. Moments are milliseconds since 1970 in UTC. A wall time is the same number, read off a clock on the wall.

use crate::problem;
use protocol::{Every, GitHubEvent, Problem, Starts};

const MINUTE: i64 = 60_000;
pub const DAY: i64 = 1440 * MINUTE;
/// A clock that goes back by less than this never repeats a moment that already had its run. More means that the clock
/// was plainly wrong before, so that moment says nothing.
const SMALL_STEP: i64 = 26 * 60 * MINUTE;

/// How far the clock on the wall is ahead of UTC at that moment, in milliseconds.
pub type Zone<'a> = &'a dyn Fn(i64) -> i64;

/// Days since 1970 of a date. https://howardhinnant.github.io/date_algorithms.html
pub fn days(year: i64, month: i64, day: i64) -> i64 {
    let y = year - i64::from(month <= 2);
    let yoe = y.rem_euclid(400);
    let doy = (153 * ((month + 9) % 12) + 2) / 5 + day - 1;
    y.div_euclid(400) * 146_097 + yoe * 365 + yoe / 4 - yoe / 100 + doy - 719_468
}

/// Year, month and day.
pub fn date(days: i64) -> (i64, i64, i64) {
    let z = days + 719_468;
    let doe = z.rem_euclid(146_097);
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let month = if mp < 10 { mp + 3 } else { mp - 9 };
    let year = yoe + z.div_euclid(146_097) * 400 + i64::from(month <= 2);
    (year, month, doy - (153 * mp + 2) / 5 + 1)
}

/// 0 is Monday. 1 January 1970 was a Thursday.
pub fn weekday(days: i64) -> i64 {
    (days + 3).rem_euclid(7)
}

/// The moments at which the clock on the wall shows this, earliest first: one, two when the clock goes back over it, or
/// none when it's skipped. Then the moment that the clock would have shown it without the skip.
fn moments(wall: i64, zone: Zone) -> (Vec<i64>, i64) {
    // No zone is more than a day from UTC, and two changes are never this close together.
    let (before, after) = (zone(wall - DAY), zone(wall + DAY));
    let mut found: Vec<i64> = [before, after]
        .map(|o| wall - o)
        .into_iter()
        .filter(|t| t + zone(*t) == wall)
        .collect();
    found.sort_unstable();
    found.dedup();
    (found, wall - before)
}

/// All its moments on one day of the calendar.
fn on_day(every: &Every, day: i64, zone: Zone) -> Vec<i64> {
    let once = |at: u16| {
        let (found, instead) = moments(day * DAY + i64::from(at) * MINUTE, zone);
        vec![found.first().copied().unwrap_or(instead)]
    };
    let workday = weekday(day) < 5;
    match every {
        Every::Day { at } => once(*at),
        Every::Weekdays { at } if workday => once(*at),
        Every::Week { days, at } if days.iter().any(|d| i64::from(*d) == weekday(day)) => once(*at),
        Every::Month { day: wanted, at } => {
            let (year, month, today) = date(day);
            let next = if month == 12 {
                days_of(year + 1, 1)
            } else {
                days_of(year, month + 1)
            };
            let last = next - days_of(year, month);
            if today == i64::from(*wanted).min(last) {
                once(*at)
            } else {
                vec![]
            }
        }
        Every::Minutes { minutes, weekdays } if workday || !weekdays => {
            let mut all: Vec<i64> = (0..1440 / i64::from((*minutes).max(1)))
                .flat_map(|n| {
                    let wall = day * DAY + n * i64::from(*minutes) * MINUTE;
                    let (found, instead) = moments(wall, zone);
                    // In the hour that comes twice "every 15 minutes" goes on. "Every 6 hours" comes once.
                    if *minutes <= 60 {
                        found
                    } else {
                        vec![found.first().copied().unwrap_or(instead)]
                    }
                })
                .collect();
            all.sort_unstable();
            all.dedup();
            all
        }
        _ => vec![],
    }
}

fn days_of(year: i64, month: i64) -> i64 {
    days(year, month, 1)
}

/// The first moment after `after`. None only for a plan that `check` refuses.
pub fn next(every: &Every, after: i64, zone: Zone) -> Option<i64> {
    let today = (after + zone(after)).div_euclid(DAY);
    // The day before too: a skipped time can move past midnight. And the longest wait is a month.
    (today - 1..=today + 63)
        .find_map(|day| on_day(every, day, zone).into_iter().find(|t| *t > after))
}

/// All moments after `from`, up to `to`.
pub fn between(every: &Every, from: i64, to: i64, zone: Zone) -> Vec<i64> {
    let day = |t: i64| (t + zone(t)).div_euclid(DAY);
    let mut all: Vec<i64> = (day(from) - 1..=day(to))
        .flat_map(|d| on_day(every, d, zone))
        .filter(|t| *t > from && *t <= to)
        .collect();
    all.sort_unstable();
    all
}

/// Until when everything has had its run, after the clock was maybe set back.
pub fn seen(seen: i64, now: i64) -> i64 {
    if seen > now + SMALL_STEP { now } else { seen }
}

/// Whether this can be a plan at all, in words for the user.
pub fn check(starts: &Starts) -> Result<(), Problem> {
    let no = |text: &str| Err(problem(text, None));
    let time = |at: &u16| {
        if *at < 1440 {
            Ok(())
        } else {
            no("This isn't a time of the day.")
        }
    };
    match starts {
        Starts::Hand {} | Starts::Task { .. } => Ok(()),
        Starts::Files { only: None, .. } => Ok(()),
        Starts::GitHub { event, .. } => match event {
            GitHubEvent::Issue { label: Some(l) }
                if l.trim().is_empty() || l.contains(char::is_control) =>
            {
                no("Write the name of the label, or leave it out.")
            }
            GitHubEvent::Check { branch: Some(b) }
                if b.is_empty()
                    || b.starts_with(['/', '-'])
                    || b.contains("..")
                    || b.contains([' ', '~', '^', ':', '?', '*', '[', '\\'])
                    || b.contains(char::is_control) =>
            {
                no("This can't be the name of a branch.")
            }
            _ => Ok(()),
        },
        Starts::Files {
            only: Some(only), ..
        } => {
            let odd =
                only.contains([':', '\\', '\n', '\r', '\0']) || only.split('/').any(|p| p == "..");
            if only.trim().is_empty() || odd || only.starts_with('/') {
                no(
                    "Write a folder or file from the top of the project, such as docs, or an ending, such as *.md.",
                )
            } else {
                Ok(())
            }
        }
        Starts::Time { every } => match every {
            Every::Day { at } | Every::Weekdays { at } => time(at),
            Every::Week { days, .. } if days.is_empty() || days.iter().any(|d| *d > 6) => {
                no("Choose at least one day of the week.")
            }
            Every::Month { day, .. } if !(1..=31).contains(day) => no("Choose a day from 1 to 31."),
            Every::Week { at, .. } | Every::Month { at, .. } => time(at),
            Every::Minutes { minutes, .. } if *minutes == 0 || 1440 % minutes != 0 => {
                no("This doesn't fit in a day. Choose for example 15 minutes, 1 hour or 6 hours.")
            }
            Every::Minutes { .. } => Ok(()),
        },
    }
}

#[cfg(test)]
pub mod tests {
    use super::*;

    const HOUR: i64 = 60 * MINUTE;

    fn utc(y: i64, m: i64, d: i64, h: i64, min: i64) -> i64 {
        days(y, m, d) * DAY + h * HOUR + min * MINUTE
    }
    /// The last Sunday of a month that has 31 days.
    fn last_sunday(y: i64, m: i64) -> i64 {
        let last = days(y, m, 31);
        last - (weekday(last) + 1) % 7
    }
    fn amsterdam(t: i64) -> i64 {
        let y = date(t.div_euclid(DAY)).0;
        let summer = last_sunday(y, 3) * DAY + HOUR..last_sunday(y, 10) * DAY + HOUR;
        if summer.contains(&t) { 2 * HOUR } else { HOUR }
    }
    /// From 2 am on the second Sunday of March to 2 am on the first of November.
    fn new_york(t: i64) -> i64 {
        let y = date(t.div_euclid(DAY)).0;
        let sunday = |m: i64, n: i64| {
            let first = days(y, m, 1);
            first + (6 - weekday(first)) + 7 * n
        };
        let summer = sunday(3, 1) * DAY + 7 * HOUR..sunday(11, 0) * DAY + 6 * HOUR;
        if summer.contains(&t) {
            -4 * HOUR
        } else {
            -5 * HOUR
        }
    }
    /// Changes by half an hour, and summer is at the other end of the year.
    fn lord_howe(t: i64) -> i64 {
        let y = date(t.div_euclid(DAY)).0;
        let sunday = |m: i64| days(y, m, 1) + (6 - weekday(days(y, m, 1)));
        let winter = sunday(4) * DAY - 9 * HOUR..sunday(10) * DAY - 8 * HOUR - 30 * MINUTE;
        if winter.contains(&t) {
            10 * HOUR + 30 * MINUTE
        } else {
            11 * HOUR
        }
    }
    /// What the clock on the wall shows.
    fn shows(t: i64, zone: Zone) -> String {
        let wall = t + zone(t);
        let ((y, m, d), min) = (date(wall.div_euclid(DAY)), wall.rem_euclid(DAY) / MINUTE);
        format!("{y}-{m:02}-{d:02} {:02}:{:02}", min / 60, min % 60)
    }
    fn row(every: &Every, from: i64, n: usize, zone: Zone) -> Vec<String> {
        let mut at = from;
        (0..n)
            .map(|_| {
                at = next(every, at, zone).unwrap();
                shows(at, zone)
            })
            .collect()
    }

    #[test]
    fn dates_go_there_and_back() {
        assert_eq!(days(1970, 1, 1), 0);
        assert_eq!(date(days(2028, 2, 29)), (2028, 2, 29));
        for d in -200_000..200_000 {
            let (y, m, day) = date(d);
            assert_eq!(days(y, m, day), d);
        }
        assert_eq!(weekday(days(2026, 12, 14)), 0);
    }

    #[test]
    fn every_kind_of_time() {
        let from = utc(2026, 12, 14, 12, 0); // a Monday, 13:00 in Amsterdam
        let z: Zone = &amsterdam;
        assert_eq!(
            row(&Every::Day { at: 420 }, from, 2, z),
            ["2026-12-15 07:00", "2026-12-16 07:00"]
        );
        assert_eq!(
            row(&Every::Day { at: 781 }, from, 1, z),
            ["2026-12-14 13:01"]
        );
        // The moment itself has had its run.
        assert_eq!(
            row(&Every::Day { at: 780 }, from, 1, z),
            ["2026-12-15 13:00"]
        );
        assert_eq!(
            row(&Every::Weekdays { at: 0 }, from, 6, z),
            [
                "2026-12-15 00:00",
                "2026-12-16 00:00",
                "2026-12-17 00:00",
                "2026-12-18 00:00",
                "2026-12-21 00:00",
                "2026-12-22 00:00"
            ]
        );
        assert_eq!(
            row(
                &Every::Week {
                    days: vec![6, 0],
                    at: 1439
                },
                from,
                3,
                z
            ),
            ["2026-12-14 23:59", "2026-12-20 23:59", "2026-12-21 23:59"]
        );
        assert_eq!(
            row(&Every::Month { day: 31, at: 480 }, from, 4, z),
            [
                "2026-12-31 08:00",
                "2027-01-31 08:00",
                "2027-02-28 08:00",
                "2027-03-31 08:00"
            ]
        );
        assert_eq!(
            row(
                &Every::Minutes {
                    minutes: 360,
                    weekdays: false
                },
                from,
                3,
                z
            ),
            ["2026-12-14 18:00", "2026-12-15 00:00", "2026-12-15 06:00"]
        );
        let friday = utc(2026, 12, 18, 22, 40);
        assert_eq!(
            row(
                &Every::Minutes {
                    minutes: 15,
                    weekdays: true
                },
                friday,
                2,
                z
            ),
            ["2026-12-18 23:45", "2026-12-21 00:00"]
        );
    }

    #[test]
    fn a_time_that_is_skipped_moves_along_and_one_that_comes_twice_counts_once() {
        // Sunday 28 March 2027, 02:00 becomes 03:00.
        let z: Zone = &amsterdam;
        let from = utc(2027, 3, 26, 12, 0);
        assert_eq!(
            row(&Every::Day { at: 150 }, from, 3, z),
            ["2027-03-27 02:30", "2027-03-28 03:30", "2027-03-29 02:30"]
        );
        assert_eq!(
            row(&Every::Day { at: 420 }, from, 2, z),
            ["2027-03-27 07:00", "2027-03-28 07:00"]
        );
        // Sunday 25 October 2026, 03:00 becomes 02:00.
        let from = utc(2026, 10, 23, 12, 0);
        let all = between(&Every::Day { at: 150 }, from, from + 4 * DAY, z);
        assert_eq!(
            all.iter().map(|t| shows(*t, z)).collect::<Vec<_>>(),
            [
                "2026-10-24 02:30",
                "2026-10-25 02:30",
                "2026-10-26 02:30",
                "2026-10-27 02:30"
            ]
        );
        assert_eq!(all[1], utc(2026, 10, 25, 0, 30), "the first of the two");

        let z: Zone = &new_york;
        let from = utc(2027, 3, 13, 12, 0);
        assert_eq!(
            row(&Every::Day { at: 150 }, from, 2, z),
            ["2027-03-14 03:30", "2027-03-15 02:30"]
        );
        let from = utc(2026, 10, 31, 12, 0);
        assert_eq!(
            next(&Every::Day { at: 90 }, from, z),
            Some(utc(2026, 11, 1, 5, 30))
        );

        // Half an hour: 02:00 becomes 02:30 on 4 October 2026.
        let z: Zone = &lord_howe;
        assert_eq!(
            row(&Every::Day { at: 135 }, utc(2026, 10, 2, 22, 0), 2, z),
            ["2026-10-04 02:45", "2026-10-05 02:15"]
        );
    }

    #[test]
    fn short_steps_go_on_through_both_changes() {
        let z: Zone = &amsterdam;
        let quarter = Every::Minutes {
            minutes: 15,
            weekdays: false,
        };
        for (from, hours) in [
            (utc(2027, 3, 27, 23, 0), 23),
            (utc(2026, 10, 24, 22, 0), 25),
        ] {
            let day = between(&quarter, from - 1, from + hours * HOUR - 1, z);
            assert_eq!(day.len() as i64, hours * 4);
            assert!(
                day.windows(2).all(|w| w[1] - w[0] == 15 * MINUTE),
                "never a gap, never double"
            );
        }
        // Every 2 hours keeps to the clock on the wall.
        let two = Every::Minutes {
            minutes: 120,
            weekdays: false,
        };
        assert_eq!(
            row(&two, utc(2027, 3, 27, 22, 59), 3, z),
            ["2027-03-28 00:00", "2027-03-28 03:00", "2027-03-28 04:00"]
        );
        assert_eq!(
            row(&two, utc(2026, 10, 24, 21, 59), 3, z),
            ["2026-10-25 00:00", "2026-10-25 02:00", "2026-10-25 04:00"]
        );
    }

    /// Whatever the plan, zone and moment: `next` and `between` agree, and time only goes forward.
    #[test]
    fn next_and_between_always_agree() {
        let zones: [Zone; 4] = [&amsterdam, &new_york, &lord_howe, &|_| {
            5 * HOUR + 45 * MINUTE
        }];
        let plans = [
            Every::Day { at: 150 },
            Every::Weekdays { at: 0 },
            Every::Week {
                days: vec![6],
                at: 125,
            },
            Every::Month { day: 31, at: 1439 },
            Every::Minutes {
                minutes: 45,
                weekdays: false,
            },
            Every::Minutes {
                minutes: 180,
                weekdays: true,
            },
        ];
        for zone in zones {
            for plan in &plans {
                let (from, to) = (utc(2026, 9, 20, 7, 13), utc(2027, 4, 20, 0, 0));
                let all = between(plan, from, to, zone);
                assert!(all.windows(2).all(|w| w[0] < w[1]), "{plan:?}");
                let (mut at, mut one_by_one) = (from, vec![]);
                while let Some(t) = next(plan, at, zone).filter(|t| *t <= to) {
                    one_by_one.push(t);
                    at = t;
                }
                assert_eq!(all, one_by_one, "{plan:?}");
            }
        }
    }

    #[test]
    fn a_clock_that_goes_back_repeats_nothing() {
        let now = utc(2026, 12, 14, 6, 0);
        // It ran at 07:00, and then the clock went back an hour: not at 07:00 again.
        assert_eq!(seen(now, now - HOUR), now);
        assert_eq!(
            next(&Every::Day { at: 420 }, seen(now, now - HOUR), &amsterdam),
            Some(now + DAY)
        );
        // The clock had been a year ahead. Waiting a year would be wrong.
        assert_eq!(seen(now + 365 * DAY, now), now);
    }

    #[test]
    fn plans_that_cannot_work_are_refused() {
        let time = |every| check(&Starts::Time { every });
        assert!(time(Every::Day { at: 1439 }).is_ok() && time(Every::Day { at: 1440 }).is_err());
        assert!(
            time(Every::Week {
                days: vec![],
                at: 0
            })
            .is_err()
        );
        assert!(
            time(Every::Week {
                days: vec![7],
                at: 0
            })
            .is_err()
        );
        assert!(time(Every::Month { day: 0, at: 0 }).is_err());
        assert!(
            time(Every::Minutes {
                minutes: 0,
                weekdays: false
            })
            .is_err()
        );
        assert!(
            time(Every::Minutes {
                minutes: 300,
                weekdays: false
            })
            .is_err()
        );
        assert!(
            time(Every::Minutes {
                minutes: 720,
                weekdays: false
            })
            .is_ok()
        );
        let files = |only: &str| {
            check(&Starts::Files {
                only: Some(only.into()),
                quiet: 5,
            })
        };
        assert!(files("docs").is_ok() && files("*.md").is_ok() && files("src/a b.ts").is_ok());
        for bad in ["", " ", "/etc", "../x", "a/../../b", r"C:\x", "a\nb"] {
            assert!(files(bad).is_err(), "{bad:?}");
        }
    }
}
