//! Does a step of an agent write on GitHub? For two things: what an automation wants to say there waits for the user, and
//! what one made there never starts an automation.
//!
//! This reads the text of a command. A program that does it on its own isn't seen: docs/GAPS.md says so.

use super::*;

/// Between two clocks, and between a command and what GitHub writes down.
const NEAR: i64 = 10_000;

/// The words of each command in a line.
fn parts(text: &str) -> Vec<Vec<String>> {
    let low = text.to_lowercase();
    let words = |part: &str| -> Vec<String> {
        let split = part.split(|c: char| c.is_whitespace() || "'\"`(){}".contains(c));
        split.filter(|w| !w.is_empty()).map(String::from).collect()
    };
    low.split([';', '|', '&', '\n']).map(words).collect()
}

fn is_gh(word: &str) -> bool {
    ["gh", "gh.exe"].contains(&word.rsplit(['/', '\\']).next().unwrap_or_default())
}

fn listed(list: &str, word: &str) -> bool {
    !word.is_empty() && list.contains(&format!(" {word} "))
}

/// It writes an issue, a comment, a review or something else on GitHub itself. Pushing code is something else.
pub fn writes(step: &Step) -> bool {
    match step.kind {
        StepKind::Tool => tool_writes(&step.title),
        StepKind::Command => parts(&step.title).iter().any(|p| part_writes(p)),
        _ => false,
    }
}

fn tool_writes(name: &str) -> bool {
    const DOES: &str =
        " create add update submit merge comment reply delete close edit write push fork assign ";
    let low = name.to_lowercase();
    low.contains("github")
        && low
            .split(|c: char| !c.is_ascii_alphanumeric())
            .any(|w| listed(DOES, w))
}

fn part_writes(p: &[String]) -> bool {
    const DOES: &str = " comment create new edit close reopen delete merge review ready lock unlock transfer pin unpin rerun \
        cancel run enable disable upload update-branch develop set fork rename archive unarchive revert link unlink item-add \
        item-create item-edit item-delete field-create ";
    const LOOKS: &str =
        " list view status diff checks checkout co download watch clone browse ls get verify ";
    let method = |m: &[&str]| {
        p.iter().enumerate().any(|(i, w)| {
            let named = ["-x", "--request", "--method", "-method"].contains(&w.as_str());
            let next = p.get(i + 1).filter(|_| named).map(String::as_str);
            let glued = ["--method=", "--request=", "-x"]
                .iter()
                .find_map(|b| w.strip_prefix(b));
            next.or(glued).is_some_and(|is| m.contains(&is))
        })
    };
    let changes = || method(&["post", "patch", "put", "delete"]);
    if let Some(at) = p.iter().position(|w| is_gh(w)) {
        let rest: Vec<&str> = p[at + 1..]
            .iter()
            .map(String::as_str)
            .filter(|w| !w.starts_with('-'))
            .collect();
        if rest.first() == Some(&"api") {
            if rest.contains(&"graphql") {
                return p.iter().any(|w| w.contains("mutation"));
            }
            // With a field it's a POST, unless it says something else.
            let field = |w: &String| {
                ["-f", "--field", "--raw-field", "--input"]
                    .iter()
                    .any(|b| w == b || w.starts_with(&format!("{b}=")))
            };
            return changes() || p.iter().any(field) && !method(&["get"]);
        }
        let verb = rest
            .iter()
            .skip(1)
            .find(|w| listed(DOES, w) || listed(LOOKS, w));
        return verb.is_some_and(|w| listed(DOES, w));
    }
    let sends = |w: &String| {
        listed(
            " -d --data --data-raw --data-binary --json -body -f --form ",
            w,
        )
    };
    p.iter().any(|w| w.contains("api.github.com")) && (changes() || p.iter().any(sends))
}

/// It can have changed something on GitHub, or made a commit: wider than `writes`.
fn reaches(step: &Step) -> bool {
    match step.kind {
        StepKind::Tool => true,
        StepKind::Command => {
            let low = step.title.to_lowercase();
            let git = |w: &String| {
                is_gh(w)
                    || ["git", "git.exe"]
                        .contains(&w.rsplit(['/', '\\']).next().unwrap_or_default())
            };
            ["github", "http", "curl", "invoke-", "iwr", "irm"]
                .iter()
                .any(|w| low.contains(w))
                || parts(&low).iter().flatten().any(git)
        }
        _ => false,
    }
}

/// A step of this task that can reach GitHub ran at that moment.
pub fn reached(e: &Engine, t: &Task, at: i64) -> bool {
    let busy = matches!(
        t.state,
        TaskState::Starting | TaskState::Working | TaskState::Question
    );
    if millis(&t.created) > at + NEAR || !busy && millis(&t.since) < at - NEAR {
        return false;
    }
    let Ok((events, _)) = e.store.read(&t.chat, None, u32::MAX) else {
        return false;
    };
    let mut began: HashMap<Id, i64> = HashMap::new();
    for ev in &events {
        match &ev.body {
            Body::StepStarted { step } if reaches(step) => {
                began.insert(step.id.clone(), millis(&ev.at));
            }
            Body::StepDone { step, .. } => {
                let ran = began.remove(&step.id);
                if ran.is_some_and(|from| from - NEAR <= at && at <= millis(&ev.at) + NEAR) {
                    return true;
                }
            }
            _ => {}
        }
    }
    began.values().any(|from| from - NEAR <= at)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_writes_on_github() {
        for yes in [
            "gh issue comment 12 --body hi",
            "cd x && gh pr review 4 --approve",
            "\"C:\\tools\\gh.exe\" issue create -t a -b b",
            "gh issue -R a/b comment 3 -b x",
            "gh api repos/a/b/issues/1/comments -f body=hi",
            "gh api -X POST repos/a/b/issues",
            "gh api --method=DELETE repos/a/b",
            "gh api graphql -f query='mutation { addComment }'",
            "curl -X POST https://api.github.com/repos/a/b/issues",
            "Invoke-RestMethod https://api.github.com/x -Method Post",
            "bash -c 'gh pr merge 3'",
        ] {
            assert!(parts(yes).iter().any(|p| part_writes(p)), "{yes}");
        }
        for no in [
            "gh issue view 12 --comments",
            "gh pr list --search create",
            "gh pr checkout 5",
            "gh api repos/a/b/issues",
            "gh api -X GET search/issues -f q=x",
            "gh api graphql -f query='query { viewer { login } }'",
            "curl https://api.github.com/repos/a/b",
            "git push",
            "npm run create",
            "echo weigh; issue comment",
        ] {
            assert!(!parts(no).iter().any(|p| part_writes(p)), "{no}");
        }
        assert!(tool_writes("github: add_issue_comment"));
        assert!(!tool_writes("github: get_issue") && !tool_writes("notes: create"));
    }
}
