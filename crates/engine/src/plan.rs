//! "Done when" and "Will change" of a plan, only when the agent's plan has a clear heading for them. Nothing is guessed:
//! without such a heading they stay empty.

use protocol::{PlanParts, Question};

/// What an agent offers when its question came without a plan, or with a very short one.
pub const AGAIN: &str = "plan-again";

/// The agent can be asked for its plan again. Then what it wrote may not be one.
pub fn unsure(q: &Question) -> bool {
    let mut answers = q.parts.iter().flat_map(|p| &p.answers);
    answers.any(|a| a.id == AGAIN)
}

const DONE_WHEN: [&str; 6] = [
    "done when",
    "definition of done",
    "success criteria",
    "acceptance criteria",
    "verification",
    "how to verify",
];

const WILL_CHANGE: [&str; 8] = [
    "will change",
    "files to change",
    "files to modify",
    "files to edit",
    "files to create",
    "files changed",
    "critical files",
    "files",
];

/// None: the plan names neither.
pub fn parts(plan: &str) -> Option<PlanParts> {
    let lines: Vec<&str> = plan.lines().collect();
    let done_when = section(&lines, &DONE_WHEN)
        .map(|s| s.join("\n").trim().to_string())
        .filter(|s| !s.is_empty());
    let will_change: Vec<String> = section(&lines, &WILL_CHANGE)
        .map(|s| s.iter().filter_map(|l| item(l)).collect())
        .unwrap_or_default();
    (done_when.is_some() || !will_change.is_empty()).then_some(PlanParts {
        done_when,
        will_change,
    })
}

/// A heading: `## Name`, `**Name**` or `**Name:**` alone on its line. Its level, and its words in lower case.
fn heading(line: &str) -> Option<(usize, String)> {
    let t = line.trim();
    let (level, words) = if t.starts_with('#') {
        let level = t.chars().take_while(|c| *c == '#').count();
        (level, &t[level..])
    } else if t.starts_with("**") && t.ends_with("**") && t.len() > 4 {
        (7, &t[2..t.len() - 2])
    } else {
        return None;
    };
    let words = words
        .trim()
        .trim_matches(['*', ':', ' '])
        .trim()
        .to_lowercase();
    (!words.is_empty()).then_some((level, words))
}

/// The lines under the first heading with one of these names, until a heading of the same level or higher.
fn section<'a>(lines: &[&'a str], names: &[&str]) -> Option<Vec<&'a str>> {
    let at = lines
        .iter()
        .position(|l| heading(l).is_some_and(|(_, w)| names.contains(&w.as_str())))?;
    let (level, _) = heading(lines[at])?;
    let rest = &lines[at + 1..];
    let end = rest
        .iter()
        .position(|l| heading(l).is_some_and(|(n, _)| n <= level || level == 7))
        .unwrap_or(rest.len());
    Some(rest[..end].to_vec())
}

/// A file of a list: the first `code` in the item, or else the item itself.
fn item(line: &str) -> Option<String> {
    let t = line.trim_start();
    let rest = t
        .strip_prefix("- ")
        .or_else(|| t.strip_prefix("* "))
        .or_else(|| {
            t.split_once(". ")
                .filter(|(n, _)| n.chars().all(|c| c.is_ascii_digit()))
                .map(|(_, r)| r)
        })?;
    let code = rest.split('`').nth(1).filter(|c| !c.trim().is_empty());
    let text = code.unwrap_or(rest).trim().trim_matches('*').trim();
    (!text.is_empty()).then(|| text.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_clear_headings_count() {
        let plan = "# Discount codes\n\nAdd codes to the cart.\n\n## Files to modify\n- `src/cart.js` - apply the code\n\
                    - `src/discount.js` (new)\n\n## Done when\nThe tests pass and a known code lowers the total.\n\n\
                    ## Steps\n1. Write it";
        let got = parts(plan).unwrap();
        assert_eq!(got.will_change, ["src/cart.js", "src/discount.js"]);
        assert_eq!(
            got.done_when.as_deref(),
            Some("The tests pass and a known code lowers the total.")
        );

        let bold = "Plan\n\n**Verification:**\n- run `npm test`\n\n**Steps**\n1. x";
        let got = parts(bold).unwrap();
        assert_eq!(got.done_when.as_deref(), Some("- run `npm test`"));
        assert!(got.will_change.is_empty());

        // Words in the text are no heading, and nothing is made up.
        assert_eq!(
            parts("I will change src/cart.js. Done when the tests pass."),
            None
        );
        assert_eq!(parts("## Steps\n1. Read\n2. Write"), None);
    }
}
