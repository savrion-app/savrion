//! Takes the values of `.env` files out of everything that is saved.
//!
//! Which values? Hiding `user`, `true` or `3000` in every sentence makes a chat unreadable and protects nothing, because
//! anyone can guess them. So a value is hidden everywhere when it can be a real secret:
//! - 8 characters or more, or 5 when its name says that it's secret and it isn't only letters or only digits;
//! - not a number of less than 12 digits, an address of this computer, or a word from `COMMON`;
//! - not a plain word of less than 16 letters, unless its name says that it's secret.
//!
//! Every other value with a secret name is still hidden right behind that name, as in `DB_PASSWORD=user`.

use serde_json::Value;

/// Words that stand in many `.env` files and in every second sentence.
const COMMON: [&str; 10] = [
    "development",
    "production",
    "localhost",
    "127.0.0.1",
    "undefined",
    "disabled",
    "password",
    "username",
    "changeme",
    "postgres",
];
const SECRET: [&str; 8] = ["KEY", "SECRET", "TOKEN", "PASS", "PWD", "AUTH", "CREDENTIAL", "PRIVATE"];
/// Fields the app reads itself: types, ids, times and fixed words. Text in here never comes from a program.
const OURS: [&str; 17] = [
    "type", "id", "kind", "commit", "full", "question", "setting", "effort", "model", "by", "until", "asked", "resets",
    "into", "answers", "what", "end",
];

/// See the top of this file.
fn everywhere(value: &str, secret: bool) -> bool {
    let all = |is: fn(&char) -> bool| value.chars().all(|c| is(&c));
    let (letters, digits) = (all(char::is_ascii_alphabetic), all(char::is_ascii_digit));
    let long = value.chars().count();
    let here =
        ["http://localhost", "http://127.0.0.1"].iter().any(|h| value.starts_with(h)) && !value.contains(['@', '?']);
    let common = here || COMMON.iter().any(|c| value.eq_ignore_ascii_case(c));
    let enough = long >= 8 || (secret && long >= 5 && !letters && !digits);
    enough && !common && !(digits && long < 12) && (secret || !letters || long >= 16)
}

/// The values worth hiding, each with the text that takes its place. The longest first, because one can be a part of
/// another.
pub fn values(env: &str) -> Vec<(String, String)> {
    let mut found: Vec<(String, String)> = Vec::new();
    let mut rest = env;
    while !rest.is_empty() {
        let end = rest.find('\n').map_or(rest.len(), |i| i + 1);
        let line = rest[..end].trim();
        let line = line.strip_prefix("export ").unwrap_or(line);
        let Some((name, value)) = line.split_once('=').filter(|_| !line.starts_with('#')) else {
            rest = &rest[end..];
            continue;
        };
        let (name, value) = (name.trim(), value.trim_start());
        let quote = value.chars().next().filter(|c| matches!(c, '"' | '\'' | '`'));
        let value = match quote {
            // A value in quotes can go on over several lines.
            Some(q) => {
                let from = rest.len() - rest.split_once('=').map_or("", |x| x.1).trim_start().len() + 1;
                match quote_end(&rest[from..], q) {
                    Some(i) => {
                        let value = &rest[from..from + i];
                        let after = from + i + 1;
                        rest = &rest[after + rest[after..].find('\n').map_or(rest.len() - after, |i| i + 1)..];
                        value
                    }
                    None => {
                        rest = &rest[end..];
                        &value[1..]
                    }
                }
            }
            None => {
                rest = &rest[end..];
                value.split(" #").next().unwrap_or("").trim_end()
            }
        };
        let secret = SECRET.iter().any(|s| name.to_uppercase().contains(s));
        let mut add = |text: &str| {
            let instead = format!("[hidden: {name}]");
            let behind = ["=", "=\"", "='", ": ", "\": \"", "\":\""].map(|sign| format!("{name}{sign}"));
            let pairs = if everywhere(text, secret) {
                vec![(text.to_string(), instead)]
            } else if secret && !text.is_empty() {
                behind.iter().map(|b| (format!("{b}{text}"), format!("{b}{instead}"))).collect()
            } else {
                vec![]
            };
            for pair in pairs {
                if !found.iter().any(|(v, _)| *v == pair.0) {
                    found.push(pair);
                }
            }
        };
        let real = value.replace("\\r", "\r").replace("\\n", "\n").replace("\\\"", "\"");
        for text in [value, &real] {
            add(text);
            add(&text.replace('\\', "\\\\").replace('"', "\\\""));
            if text.contains('\n') {
                text.lines().filter(|l| l.len() >= 16 && !l.starts_with("-----")).for_each(&mut add);
            }
        }
    }
    found.sort_by_key(|(v, _)| std::cmp::Reverse(v.len()));
    found
}

fn quote_end(text: &str, quote: char) -> Option<usize> {
    let mut after_slash = false;
    text.char_indices().find_map(|(i, c)| {
        let end = c == quote && !after_slash;
        after_slash = c == '\\' && !after_slash && quote != '\'';
        end.then_some(i)
    })
}

pub fn text(text: &str, values: &[(String, String)]) -> String {
    let mut out = text.to_string();
    for (value, instead) in values {
        if out.contains(value.as_str()) {
            out = out.replace(value.as_str(), instead);
        }
    }
    out
}

/// How much of a text that is still being written can be shown. The rest could be the beginning of a value.
pub fn sure(text: &str, values: &[(String, String)]) -> usize {
    let begins = |at: usize| values.iter().any(|(v, _)| v.len() > text.len() - at && v.starts_with(&text[at..]));
    let mut end = text.char_indices().map(|(i, _)| i).find(|i| begins(*i)).unwrap_or(text.len());
    // Never through the middle of another value.
    while let Some(i) = values
        .iter()
        .flat_map(|(v, _)| text.match_indices(v.as_str()))
        .find_map(|(i, v)| (i < end && end < i + v.len()).then_some(i))
    {
        end = i;
    }
    end
}

/// `ours`: this is one of our own types. False inside the raw line of an agent, where every text may hold a secret.
pub fn json(value: &mut Value, values: &[(String, String)], ours: bool) {
    match value {
        Value::String(s) => *s = text(s, values),
        Value::Array(a) => a.iter_mut().for_each(|v| json(v, values, ours)),
        Value::Object(o) => o
            .iter_mut()
            .filter(|(k, v)| !(ours && OURS.contains(&k.as_str()) && words(v)))
            .for_each(|(k, v)| json(v, values, ours && k != "raw")),
        _ => {}
    }
}

/// A text, or a list of texts. The field `question` can also be a whole question, and then we look inside.
fn words(v: &Value) -> bool {
    v.is_string() || v.as_array().is_some_and(|a| a.iter().all(Value::is_string))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Text that is still being written arrives in pieces, and a secret can be cut anywhere.
    #[test]
    fn live_text_never_shows_a_piece_of_a_value() {
        let values =
            vec![("sk_live_42abc".to_string(), "KEY".to_string()), ("hunter2".to_string(), "PASS".to_string())];
        let all = "the key is sk_live_42abc and hunter2, done";
        for cut in 1..all.len() {
            let (mut held, mut shown) = (String::new(), String::new());
            for piece in [&all[..cut], &all[cut..]] {
                held.push_str(piece);
                let at = sure(&held, &values);
                shown += &text(&held[..at], &values);
                held.drain(..at);
            }
            shown += &text(&held, &values);
            assert!(!shown.contains("sk_") && !shown.contains("hunt"), "{cut}: {shown}");
            assert!(shown.ends_with(", done"));
        }
    }
}
