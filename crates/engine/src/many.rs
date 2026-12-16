//! One question about an edit that changes several files. Each file is judged by itself, and the strictest one counts.

use crate::rules::{self, Place};
use protocol::*;

/// The first is the one that needs the most attention.
const ORDER: [Place; 4] = [Place::Git, Place::Unknown, Place::Outside, Place::Inside];

/// `all` is never empty. For one step it's exactly the question of the rules.
pub fn question(id: Id, all: Vec<(Step, Place)>, asked: Time) -> Option<Question> {
    let count = all.len();
    let first = all.first()?.0.clone();
    let mut asks = ORDER.iter().filter_map(|place| {
        let here: Vec<&Step> = all
            .iter()
            .filter(|(_, p)| p == place)
            .map(|(s, _)| s)
            .collect();
        let step = (*here.first()?).clone();
        let names = here
            .iter()
            .map(|s| s.title.as_str())
            .collect::<Vec<_>>()
            .join(", ");
        let question = rules::question(id.clone(), step, *place, asked.clone());
        Some((*place, names, question))
    });
    let (worst, names, mut question) = asks.next()?;
    let rest: Vec<_> = asks.filter(|(place, ..)| *place != Place::Inside).collect();
    question.step = Some(first);
    if count == 1 {
        return Some(question);
    }
    if let Some(part) = question.parts.first_mut() {
        if worst == Place::Inside {
            part.title = format!("Change these {count} files?");
            part.line = Some("They're in the task's own copy. Your folder stays as it is.".into());
        } else {
            // Which file it is about, because the others are harmless.
            let of = |names: &str, line: Option<&String>| {
                format!("{names}: {}", line.map_or("", String::as_str))
            };
            let mut line = of(&names, part.line.as_ref());
            for (_, names, other) in &rest {
                let said = other.parts.first().and_then(|p| p.line.as_ref());
                line += &format!("\n{}", of(names, said));
            }
            part.title = format!("{} It's 1 edit of {count} files.", part.title);
            part.line = Some(line);
        }
    }
    question.steps = all.into_iter().map(|(step, _)| step).collect();
    Some(question)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn edit(file: &str) -> Step {
        Step {
            id: file.into(),
            kind: StepKind::Edit,
            title: file.into(),
            why: None,
            file: Some(file.into()),
            diff: None,
            more: vec![],
        }
    }

    fn about(all: &[(&str, Place)]) -> Question {
        let all = all.iter().map(|(f, p)| (edit(f), *p)).collect();
        question("q".into(), all, String::new()).unwrap()
    }

    #[test]
    fn one_question_names_all_files() {
        let q = about(&[
            ("index.html", Place::Inside),
            ("style.css", Place::Inside),
            ("script.js", Place::Inside),
        ]);
        assert_eq!(q.parts.len(), 1);
        assert_eq!(q.parts[0].title, "Change these 3 files?");
        let files: Vec<&str> = q.steps.iter().map(|s| s.title.as_str()).collect();
        assert_eq!(files, ["index.html", "style.css", "script.js"]);
        assert_eq!(q.step.unwrap().title, "index.html");
        // One file stays as it was.
        let one = about(&[("a", Place::Inside)]);
        assert!(one.steps.is_empty() && one.parts[0].title == "Change this file?");
    }

    #[test]
    fn a_file_that_needs_care_is_named_wherever_it_stands() {
        let far = r"C:\far\b.txt";
        let q = about(&[
            ("a.txt", Place::Inside),
            (far, Place::Outside),
            (".git/config", Place::Git),
        ]);
        let part = &q.parts[0];
        let line = part.line.as_ref().unwrap();
        assert!(part.title.contains("settings of Git"), "{}", part.title);
        assert!(part.title.contains("3 files"), "{}", part.title);
        assert!(line.starts_with(".git/config: ") && line.contains("hidden"));
        assert!(line.contains(&format!("{far}: This changes your own file")));
        assert!(!line.contains("a.txt"), "{line}");
        assert_eq!(q.steps.len(), 3);
        // The first one is still the first, so every window shows them in the order of the edit.
        assert_eq!(q.step.unwrap().title, "a.txt");
    }
}
