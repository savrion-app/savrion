//! The pretend plan of the test agent, with `--fake`. `SAVRION_FAKE_LIMITS` steers it, so that a test can reach a used-up
//! limit with a reset time: `5 hours=100@2m;Week=30` is a name, how much of it is used (0 to 100) and, after `@`, when it
//! starts again (`90s`, `2m`, `3h`; a bare number is minutes). While a limit is at 100 every turn of the test agent ends
//! as a used-up plan, until that limit starts again.

use crate::time;
use protocol::Limit;

/// The limits, with their reset times from now. Parts that can't be read are left out; nothing readable gives the default.
pub fn limits(said: Option<&str>) -> Vec<Limit> {
    let read: Vec<Limit> = said
        .map(|s| s.split(';').filter_map(one).collect())
        .unwrap_or_default();
    if !read.is_empty() {
        return read;
    }
    vec![
        Limit {
            name: "5 hours".into(),
            used: 12.0,
            resets: Some(time::after(3 * 3_600_000)),
        },
        Limit {
            name: "Week".into(),
            used: 30.0,
            resets: None,
        },
    ]
}

fn one(part: &str) -> Option<Limit> {
    let (name, rest) = part.split_once('=')?;
    let (used, after) = match rest.split_once('@') {
        Some((used, after)) => (used, Some(after.trim())),
        None => (rest, None),
    };
    let used: f32 = used
        .trim()
        .parse()
        .ok()
        .filter(|u: &f32| (0.0..=100.0).contains(u))?;
    let ms = |n: &str, unit: u64| n.trim().parse::<u64>().ok().map(|n| n.saturating_mul(unit));
    let resets = match after {
        None => None,
        Some(a) => Some(time::after(if let Some(n) = a.strip_suffix('s') {
            ms(n, 1000)?
        } else if let Some(n) = a.strip_suffix('h') {
            ms(n, 3_600_000)?
        } else {
            ms(a.strip_suffix('m').unwrap_or(a), 60_000)?
        })),
    };
    let name = name.trim();
    (!name.is_empty()).then(|| Limit {
        name: name.into(),
        used,
        resets,
    })
}

/// As they are now: a limit whose time has come starts again at nothing used.
pub fn now(limits: &[Limit]) -> Vec<Limit> {
    let now = time::millis(&time::now()).unwrap_or(0);
    limits
        .iter()
        .map(|l| match l.resets.as_deref().and_then(time::millis) {
            Some(at) if at <= now => Limit {
                name: l.name.clone(),
                used: 0.0,
                resets: None,
            },
            _ => l.clone(),
        })
        .collect()
}

/// What the test agent is told while a limit is used up: until when, in milliseconds since 1970 (none: for good), and
/// the limits to report. Nothing when no limit is used up.
pub fn for_agent(limits: &[Limit]) -> Option<String> {
    let full: Vec<&Limit> = limits.iter().filter(|l| l.used >= 100.0).collect();
    if full.is_empty() {
        return None;
    }
    let ends: Option<Vec<u64>> = full
        .iter()
        .map(|l| l.resets.as_deref().and_then(time::millis))
        .collect();
    let until = ends.and_then(|e| e.into_iter().max());
    Some(serde_json::json!({ "until": until, "limits": limits }).to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_pretend_plan_can_be_steered() {
        let l = limits(Some("5 hours=100@2m; Week=30 ;bad;Day=200;x=1@soon"));
        assert_eq!(l.len(), 2, "{l:?}");
        assert_eq!((l[0].name.as_str(), l[0].used), ("5 hours", 100.0));
        let at = time::millis(l[0].resets.as_deref().unwrap()).unwrap();
        let left = at - time::millis(&time::now()).unwrap();
        assert!((110_000..=120_000).contains(&left), "{left}");
        assert_eq!((l[1].name.as_str(), l[1].resets.as_deref()), ("Week", None));
        let told: serde_json::Value = serde_json::from_str(&for_agent(&l).unwrap()).unwrap();
        assert_eq!(told["until"].as_u64(), Some(at));
        assert_eq!(told["limits"][0]["used"].as_f64(), Some(100.0));
        assert_eq!(limits(Some("Day=5@90s"))[0].used, 5.0);

        // Without it, the usual pretend plan, and nothing used up.
        let usual = limits(None);
        assert_eq!(usual.len(), 2);
        assert_eq!(for_agent(&usual), None);

        // Once its time has come, a limit starts again.
        let past = Limit {
            name: "5 hours".into(),
            used: 100.0,
            resets: Some("2020-01-01T00:00:00.000Z".into()),
        };
        assert_eq!(now(&[past])[0].used, 0.0);
    }
}
