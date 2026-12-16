//! The pretend agent puts two versions together: it keeps both, as a careful agent would. The words of the user change that:
//! `leave the marks` does nothing, `slowly` takes its time before each file, and `commands too` runs one command.

use super::*;

impl Fake {
    /// Some: both versions are in this copy, and the agent is asked to make one of them.
    pub(super) fn solves(&self, text: &str) -> bool {
        text.contains(".git/savrion/project")
    }

    pub(super) async fn solve(&mut self, text: &str) -> Result<(), Halt> {
        let top = self.how.cwd.clone();
        let mut names = vec![];
        for side in ["project", "task"] {
            let side = top.join(".git/savrion").join(side);
            files_in(&side, &side, &mut names);
        }
        names.sort();
        names.dedup();
        self.say("I look at what both wanted.").await?;
        let mut lines = vec![];
        for name in names {
            if text.contains("slowly") {
                self.pause(120_000).await?;
            }
            let Ok(now) = std::fs::read_to_string(top.join(&name)) else {
                lines.push(format!(
                    "`{name}`: one of both, because this can't be mixed."
                ));
                continue;
            };
            if text.contains("leave the marks") {
                continue;
            }
            if !now.contains("<<<<<<< ") {
                lines.push(format!("`{name}`: as it was, because both fit."));
                continue;
            }
            let edit = Recorded {
                kind: StepKind::Edit,
                title: name.clone(),
                why: Some("Keeps what both wanted".into()),
                file: Some(name.clone()),
                ms: 100,
                ok: true,
                code: None,
                output: None,
                old: None,
                new: Some(both(&now)),
                also: vec![],
                powershell: false,
            };
            if !self.step(edit).await? {
                return self.say(LEFT_OUT).await;
            }
            lines.push(format!(
                "`{name}`: kept the lines of both, first those of the project."
            ));
        }
        if text.contains("commands too") {
            self.run("npm test".into()).await?;
        }
        let end = match lines.is_empty() {
            true => "I couldn't put these together yet.".into(),
            false => format!("Both are in one version now.\n\n{}", lines.join("\n")),
        };
        self.say(&end).await
    }
}

fn files_in(top: &std::path::Path, dir: &std::path::Path, names: &mut Vec<String>) {
    for f in std::fs::read_dir(dir).into_iter().flatten().flatten() {
        let path = f.path();
        if path.is_dir() {
            files_in(top, &path, names);
        } else if let Ok(name) = path.strip_prefix(top) {
            names.push(name.to_string_lossy().replace('\\', "/"));
        }
    }
}

/// Every line of both sides, without the marks and without how it was before.
fn both(text: &str) -> String {
    let (mut out, mut inside, mut old) = (String::new(), false, false);
    for l in text.split_inclusive('\n') {
        if l.starts_with("<<<<<<< ") {
            inside = true;
        } else if inside && l.starts_with("||||||| ") {
            old = true;
        } else if inside && l.trim_end() == "=======" {
            old = false;
        } else if inside && l.starts_with(">>>>>>> ") {
            inside = false;
        } else if !old {
            out += l;
        }
    }
    out
}

#[cfg(test)]
mod tests {
    #[test]
    fn keeps_the_lines_of_both() {
        let text = "a\n<<<<<<< 1\nb\n||||||| 0\nold\n=======\nc\n>>>>>>> 2\nd\n";
        assert_eq!(super::both(text), "a\nb\nc\nd\n");
    }
}
