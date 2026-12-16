//! What an agent is told when it lost its own copy of a chat: the chat as we saved it. A long chat doesn't fit in one
//! message, and sending it again would fail again. So the message has how it began and its newest part, and a file has
//! all of it.

use agents::fenced;
use protocol::{Body, Event};
use std::path::Path;

/// How many letters of the chat go in the message. About 10,000 tokens: much less than any model takes.
const ROOM: usize = 40_000;
/// Of one message. The rest of it is in the file.
const ONE: usize = 8_000;

pub const FIRST: &str = "Your own copy of this chat was lost. This is the chat so far, as Savrion saved it. Go on from there.";

/// The same for a chat that another program had, and that it can't go on with.
pub const BEGINS: &str = "The user goes on with an older chat that you don't have anymore. This is that chat, as Savrion saved it.";

/// The chat for the message, and all of it for a file when that isn't the same.
pub fn words(events: &[Event]) -> (String, Option<String>) {
    let said: Vec<(&str, &str)> = events
        .iter()
        .filter(|e| e.helper.is_none())
        .filter_map(|e| match &e.body {
            Body::User { text, .. } => Some(("The user wrote", text.as_str())),
            Body::Agent { text, .. } => Some(("You wrote", text.as_str())),
            _ => None,
        })
        .collect();
    // Quoted, so nothing in it can pass for words of Savrion or of the user.
    let quoted = |who: &str, text: &str| format!("\n\n{who}:\n{}", fenced(text));
    let short = |(who, text): &(&str, &str)| match cut(text) {
        Some(part) => (quoted(&format!("{who} (shortened)"), &part), true),
        None => (quoted(who, text), false),
    };
    let Some((first, later)) = said.split_first() else {
        return (String::new(), None);
    };
    let (mut words, mut missing) = short(first);
    let mut room = ROOM.saturating_sub(words.len());
    let mut newest = vec![];
    for one in later.iter().rev() {
        let (text, cut) = short(one);
        if text.len() > room {
            break;
        }
        room -= text.len();
        missing |= cut;
        newest.push(text);
    }
    let left_out = later.len() - newest.len();
    if left_out > 0 {
        missing = true;
        words += &format!("\n\n({left_out} messages are left out here.)");
    }
    words.extend(newest.into_iter().rev());
    let all = || said.iter().map(|(who, text)| quoted(who, text)).collect();
    (words, missing.then(all))
}

/// Where all of it is. `None`: it couldn't be saved.
pub fn pointer(file: Option<&Path>) -> String {
    match file {
        Some(file) => format!(
            "\n\nThat isn't all of it. The whole chat is in the file {}. Read what you need from it before you go on.",
            file.display()
        ),
        None => "\n\nThat isn't all of it. Ask the user when you miss something.".into(),
    }
}

/// The beginning and the end of a long text.
fn cut(text: &str) -> Option<String> {
    if text.len() <= ONE {
        return None;
    }
    let half = ONE / 2;
    let a = (0..=half).rev().find(|i| text.is_char_boundary(*i))?;
    let b = (text.len() - half..text.len()).find(|i| text.is_char_boundary(*i))?;
    Some(format!("{}\n[...]\n{}", &text[..a], &text[b..]))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn chat(all: &[&str]) -> Vec<Event> {
        let one = |(i, text): (usize, &&str)| {
            let text = text.to_string();
            let id = i.to_string();
            let body = if i % 2 == 0 {
                Body::User {
                    id,
                    text,
                    files: vec![],
                }
            } else {
                Body::Agent { id, text }
            };
            Event {
                v: 1,
                seq: i as u64 + 1,
                at: String::new(),
                task: "t".into(),
                chat: "c".into(),
                turn: 1,
                helper: None,
                body,
            }
        };
        all.iter().enumerate().map(one).collect()
    }

    #[test]
    fn a_short_chat_goes_whole() {
        let (words, file) = words(&chat(&["Make a clock", "Done", "Now in blue"]));
        assert!(file.is_none());
        let at = |t: &str| words.find(t).unwrap();
        assert!(at("Make a clock") < at("Done") && at("Done") < at("Now in blue"));
        assert_eq!(words.matches("The user wrote:").count(), 2);
        assert_eq!(super::words(&[]), (String::new(), None));
    }

    #[test]
    fn a_long_chat_keeps_its_start_and_its_newest_part_and_has_the_rest_in_a_file() {
        let many: Vec<String> = (0..20_000).map(|i| format!("message {i}é")).collect();
        let mut many: Vec<&str> = many.iter().map(String::as_str).collect();
        let huge = format!("begin{}end", "é".repeat(3_000_000));
        many.push(&huge);
        let (words, file) = words(&chat(&many));
        assert!(words.len() < ROOM + 2 * ONE, "{}", words.len());
        for there in ["message 0é", "message 19999é", "begin", "end", "left out"] {
            assert!(words.contains(there), "{there}");
        }
        let file = file.unwrap();
        assert!(file.contains("message 777é") && file.contains(&huge));
    }
}
