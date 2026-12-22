//! Speech for the player in the chat, whole or the part that it asks for.

use tauri::http::{Error, Response};

pub fn answer(bytes: Vec<u8>, kind: &str, range: Option<&str>) -> Result<Response<Vec<u8>>, Error> {
    let all = bytes.len();
    let made = Response::builder()
        .header("Content-Type", kind)
        .header("X-Content-Type-Options", "nosniff")
        .header("Cache-Control", "no-store")
        .header("Accept-Ranges", "bytes");
    match range.and_then(|r| part(r, all)) {
        Some((from, to)) => made
            .status(206)
            .header("Content-Range", format!("bytes {from}-{}/{all}", to - 1))
            .body(bytes[from..to].to_vec()),
        None => made.body(bytes),
    }
}

/// From where until before where. None: all of it.
fn part(range: &str, all: usize) -> Option<(usize, usize)> {
    let (from, to) = range.strip_prefix("bytes=")?.split_once('-')?;
    let (from, to) = match (from.parse::<usize>(), to.parse::<usize>()) {
        (Ok(from), Ok(to)) => (from, to.saturating_add(1).min(all)),
        (Ok(from), Err(_)) if to.is_empty() => (from, all),
        // The last so many.
        (Err(_), Ok(last)) if from.is_empty() => (all.saturating_sub(last), all),
        _ => return None,
    };
    (from < to).then_some((from, to))
}

#[test]
fn a_player_gets_the_part_it_asks_for() {
    for (range, want) in [
        ("bytes=0-", Some((0, 10))),
        ("bytes=3-5", Some((3, 6))),
        ("bytes=8-99", Some((8, 10))),
        ("bytes=-4", Some((6, 10))),
        ("bytes=10-", None),
        ("bytes=5-3", None),
        ("bytes=0-1,4-5", None),
        ("lines=1-2", None),
    ] {
        assert_eq!(part(range, 10), want, "{range}");
    }
    let one = answer(vec![1, 2, 3], "audio/mpeg", Some("bytes=1-")).unwrap();
    assert_eq!(
        (one.status().as_u16(), &one.headers()["content-range"]),
        (206, &"bytes 1-2/3".parse().unwrap())
    );
    assert_eq!(one.body(), &[2, 3]);
}
