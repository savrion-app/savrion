//! "Done when" from an issue: only lists that people wrote themselves.

use crate::one_line;

/// Items to tick (`- [ ] text`), or else the list under a heading such as "Done when". Each once, in their order.
pub fn points(texts: &[&str]) -> Vec<String> {
    let mut found: Vec<String> = vec![];
    for only_ticks in [true, false] {
        for text in texts {
            let (mut under, mut code) = (false, false);
            for line in text.lines() {
                let line = line.trim();
                if line.starts_with("```") {
                    code = !code;
                }
                if code || line.is_empty() {
                    continue;
                }
                let item = ["- ", "* ", "+ "].iter().find_map(|b| line.strip_prefix(b)).or_else(|| numbered(line));
                match item {
                    Some(item) => {
                        let tick = ["[ ] ", "[x] ", "[X] "].iter().find_map(|t| item.strip_prefix(t));
                        let item = if only_ticks { tick } else { under.then_some(tick.unwrap_or(item)) };
                        let item = item.map(|i| one_line(&i.replace("**", "").replace('`', "")));
                        if let Some(item) = item.filter(|i| !i.is_empty() && !found.contains(i)) {
                            found.push(item);
                        }
                    }
                    None => under = heads(line),
                }
            }
        }
        if !found.is_empty() {
            break;
        }
    }
    found
}

fn numbered(line: &str) -> Option<&str> {
    let (n, rest) = line.split_once(['.', ')'])?;
    (!n.is_empty() && n.len() < 3 && n.bytes().all(|b| b.is_ascii_digit())).then(|| rest.strip_prefix(' ')).flatten()
}

/// `## Done when`, `**Acceptance criteria:**` and `Done when:`.
fn heads(line: &str) -> bool {
    let plain = line.trim_matches(|c: char| !c.is_alphanumeric()).to_lowercase();
    [
        "done when",
        "acceptance criteria",
        "definition of done",
        "requirements",
        "expected behavior",
        "expected behaviour",
    ]
    .contains(&plain.as_str())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_lists_that_someone_wrote() {
        let text = "It breaks.\n\n- first step\n\n## Done when\n- The link **works**\n2) A test\n\nThanks!\n- not this";
        assert_eq!(points(&[text]), ["The link works", "A test"]);
        assert_eq!(points(&[text, "- [ ] Ticked one\n- [x] done\n```\n- [ ] code\n```"]), ["Ticked one", "done"]);
        assert!(points(&["- a\n- b"]).is_empty());
    }
}
