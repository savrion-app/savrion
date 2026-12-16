//! What an agent of an automation wants to say on GitHub. It names that at the end of its last message, and Savrion puts
//! it there: after a click of the user, or at once when the user gave the automation that right. So there is one door, and
//! every word of it stands in the run.
//!
//! **Never twice.** That a comment is on its way is written down first. When Savrion closes at that moment, or the answer
//! gets lost, it says that it isn't sure, and it never tries again by itself.

use super::*;

const HEAD: &str = "comment for github";

fn plain(line: &str) -> Option<String> {
    let marked = line.trim_start().starts_with(['#', '*']);
    marked.then(|| line.replace(['#', '*', '_'], "").trim().to_lowercase())
}

/// The comments that the last message of an agent names, with the number they are for. `usual`: the one it's about.
pub fn named(said: &str, usual: Option<u32>) -> Vec<(u32, String)> {
    let mut all: Vec<(Option<u32>, String)> = vec![];
    let (mut on, mut fence) = (false, None::<usize>);
    for line in said.lines() {
        let ticks = line.trim_start().chars().take_while(|c| *c == '`').count();
        let inside = fence.is_some();
        match fence {
            None if ticks >= 3 => fence = Some(ticks),
            Some(n) if ticks >= n && line.trim().len() == ticks => fence = None,
            _ => {}
        }
        let name = plain(line).filter(|_| !inside).unwrap_or_default();
        if let Some(rest) = name.strip_prefix(HEAD) {
            let number: String = rest.chars().filter(char::is_ascii_digit).collect();
            all.push((number.parse().ok().or(usual), String::new()));
            on = true;
        } else if name.starts_with("left for you") {
            on = false;
        } else if on && let Some((_, text)) = all.last_mut() {
            *text += line;
            text.push('\n');
        }
    }
    let nothing = |t: &str| {
        ["", "none", "nothing", "n/a"].contains(&t.trim_end_matches('.').to_lowercase().as_str())
    };
    let all = all
        .into_iter()
        .filter_map(|(n, t)| Some((n.filter(|n| *n > 0)?, t.trim().to_string())));
    all.filter(|(_, t)| !nothing(t)).collect()
}

impl Auto {
    /// The agent of this task may not write on GitHub itself now, so it has to leave that to Savrion.
    pub fn refuses(&self, task: &Id, step: &Step) -> bool {
        if !speaks::writes(step) {
            return false;
        }
        let its = |k: &Kept| {
            k.a.running
                .as_ref()
                .is_some_and(|r| r.task.as_ref() == Some(task))
        };
        lock(&self.s).all.iter().any(|k| its(k) && !k.may_post())
    }

    /// Changes one comment of a run that is over, also in its file.
    fn comment(
        &self,
        e: &Engine,
        (id, run, at): (&Id, &Id, u32),
        change: impl FnOnce(&mut AutoComment) -> Result<(), Problem>,
    ) -> Result<(AutoComment, Automation), Problem> {
        let mut s = lock(&self.s);
        let i = s.all.iter().position(|k| k.a.id == *id).ok_or_else(gone)?;
        let found = read_runs(&self.dir, id).into_iter().find(|r| r.id == *run);
        let mut r = found.ok_or_else(|| problem("This run is gone.", None))?;
        let comment = r
            .comments
            .get_mut(at as usize)
            .ok_or_else(|| problem("This comment is gone.", None))?;
        change(comment)?;
        let done = comment.clone();
        add_run(&self.dir, &r).map_err(disk)?;
        if let Some(shown) = s.all[i].a.runs.iter_mut().find(|x| x.id == *run) {
            *shown = r;
        }
        let auto = s.all[i].a.clone();
        self.tell(e, &auto);
        Ok((done, auto))
    }

    pub fn drop_comment(
        &self,
        e: &Engine,
        id: &Id,
        run: &Id,
        at: u32,
        back: bool,
    ) -> Result<Reply, Problem> {
        use CommentState::*;
        let (_, auto) = self.comment(e, (id, run, at), |c| {
            c.state = match (c.state, back) {
                (Draft | Unsure, false) => Dropped,
                (Dropped, true) => Draft,
                (Posted | Posting, _) => return Err(problem("This is on GitHub already.", None)),
                (same, _) => same,
            };
            Ok(())
        })?;
        Ok(Reply::Auto { auto })
    }

    /// `text`: exactly what the user saw when they pressed.
    pub fn post(
        &self,
        e: &Arc<Engine>,
        id: &Id,
        run: &Id,
        at: u32,
        text: String,
    ) -> Result<Reply, Problem> {
        use CommentState::*;
        if text.trim().is_empty() {
            return Err(problem("Write something first.", None));
        }
        let found = lock(&self.s)
            .all
            .iter()
            .find(|k| k.a.id == *id)
            .map(|k| k.a.plan.project.clone());
        let project = found.ok_or_else(gone)?;
        let place = e
            .pulls
            .place(e, &e.hub.project(&project).ok_or_else(no_project)?)?;
        let repo = place.repo.name();
        let (c, _) = self.comment(e, (id, run, at), |c| {
            match c.state {
                Posted => return Err(problem("This is on GitHub already.", None)),
                Posting => return Err(problem("This is being posted already.", None)),
                _ => {}
            }
            let here =
                |r: &String| r.eq_ignore_ascii_case(repo) || r.eq_ignore_ascii_case(&place.from);
            if !c.repo.as_ref().is_none_or(here) {
                let text =
                    "This project belongs to another repository now, so this doesn't go there.";
                return Err(problem(text, None));
            }
            (c.state, c.text, c.problem) = (Posting, text, None);
            Ok(())
        })?;
        let sent = e.pulls.post(
            e,
            &project,
            repo,
            Post::Comment {
                number: c.number,
                text: c.text,
            },
        );
        let (_, auto) = self.comment(e, (id, run, at), |c| {
            match &sent {
                Ok(Reply::Posted { url, .. }) => (c.state, c.url) = (Posted, url.clone()),
                Ok(_) => c.state = Posted,
                // It can be there, so somebody has to look.
                Err(p) if p.text.contains("isn't sure") => {
                    (c.state, c.problem) = (Unsure, Some(p.text.clone()))
                }
                Err(p) => (c.state, c.problem) = (Draft, Some(p.text.clone())),
            }
            Ok(())
        })?;
        sent.map(|_| Reply::Auto { auto })
    }

    /// The comments of automations that may do it themselves.
    pub(super) fn send_comments(&self, e: &Arc<Engine>) {
        let all = std::mem::take(&mut lock(&self.s).sends);
        for (id, r) in all {
            for (at, c) in r
                .comments
                .iter()
                .enumerate()
                .filter(|(_, c)| c.state == CommentState::Draft && c.problem.is_none())
            {
                let at = at as u32;
                if let Err(p) = self.post(e, &id, &r.id, at, c.text.clone()) {
                    let _ = self.comment(e, (&id, &r.id, at), |c| {
                        if c.state == CommentState::Draft {
                            c.problem.get_or_insert(p.text);
                        }
                        Ok(())
                    });
                }
            }
        }
    }
}

/// After a restart nobody knows if what was on its way arrived.
pub fn after_restart(dir: &Path, runs: &mut [AutoRun]) {
    for r in runs {
        let mut any = false;
        for c in r
            .comments
            .iter_mut()
            .filter(|c| c.state == CommentState::Posting)
        {
            c.state = CommentState::Unsure;
            c.problem = Some(
                "Savrion closed while it posted this. Look on GitHub before you post it again."
                    .into(),
            );
            any = true;
        }
        if any {
            let _ = add_run(dir, r);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_comment_is_what_stands_under_its_heading() {
        let text =
            "Thanks! It's in `a.ts`:\n\n```\n# Comment for GitHub #9\n```\n### Why\nBecause.";
        let said = format!(
            "Repaired it.\n\n## Comment for GitHub\n\n{text}\n\n## Left for you\n- Merge it"
        );
        assert_eq!(named(&said, Some(12)), [(12, text.to_string())]);
        let two = "**Comment for GitHub #3:**\nOne\n\n**Comment for GitHub #4**\nTwo";
        assert_eq!(named(two, None), [(3, "One".into()), (4, "Two".into())]);
        for none in [
            "## Comment for GitHub\nNone.",
            "I wrote no comment for GitHub\nx",
            "Done",
        ] {
            assert!(named(none, Some(1)).is_empty(), "{none}");
        }
        // Without a number nobody knows where it goes.
        assert!(named("## Comment for GitHub\nHi", None).is_empty());
    }
}
