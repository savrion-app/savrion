//! The skills that come with Savrion. We wrote them ourselves. Nobody has one until they press Add. Each is here because it does
//! something that a normal message doesn't: a fixed order of looking, a form that the answer always has, or a brake before
//! something is changed. A skill that would only say "do it well" isn't one of them.

use super::look::Files;
use protocol::ReadySkill;

struct Ready {
    id: &'static str,
    title: &'static str,
    about: &'static str,
    group: &'static str,
    recommended: Option<u32>,
    text: &'static str,
}

macro_rules! ready { ($($id:literal, $group:literal, $title:literal, $about:literal, $recommended:expr;)*) => {
    const READY: &[Ready] = &[$(Ready { id: $id, title: $title, about: $about, group: $group, recommended: $recommended, text: include_str!(concat!("ready/", $id, ".md")) }),*];
} }

ready! {
    // It has to follow one thing through the code, and to say what it didn't find. Asked plainly, an agent often retells the readme.
    "explain-project", "code", "Explain this project", "What it is, how it works and where things are, from the code itself", Some(1);
    // First make it go wrong, then name the cause, then the smallest repair with proof. Without this the first guess is repaired.
    "fix-bug", "code", "Find and fix one bug", "Finds the real cause, repairs only that and shows that it works", None;
    // A fixed list that people forget: phone, keyboard, wrong input, speed. And no general tips.
    "check-website", "design", "Check my website", "Looks at it as a visitor would, and names what to repair first", None;
    // Each find has to be proven, and at most ten are told. Changes nothing.
    "review-changes", "code", "Review my changes", "Looks for real problems before you keep or merge them", None;
    // Begins at the last version, puts commits together, and writes what people notice.
    "release-notes", "writing", "Release notes", "What is new, in words that the people who use it understand", None;
    // Keeps facts and voice, marks what is missing, and doesn't rewrite what was good.
    "better-text", "writing", "Better text", "Writes or improves an email, letter or post in your own voice", Some(5);
    // The place of each point, and what couldn't be read. That is what makes a summary one to trust.
    "summarise", "documents", "Summarise long documents", "The main points with the page they are on, and what to watch out for", None;
    // Counts before and after, never fills in a guess, and leaves the original alone.
    "make-table", "data", "Make a table", "Turns notes, lists or messy sheets into a clean table, and counts if all is in it", None;
    // Asks what is fixed, counts back from the end, and marks prices and times that nobody checked.
    "make-plan", "everyday", "Make a plan", "For a trip, a move or a project: what to do when, and what it costs", None;
    // One sentence first, slides after that, then notes that fit in the time.
    "presentation", "documents", "Prepare a presentation", "One clear story, slides with few words, and what to say with them", None;
    // Shows the list and waits for a yes, deletes nothing, and writes down where everything was.
    "tidy-folder", "everyday", "Tidy a folder", "Sorts files after your yes, deletes nothing and can put it all back", None;
}

pub fn all() -> Vec<ReadySkill> {
    READY
        .iter()
        .map(|r| ReadySkill {
            id: r.id.into(),
            title: r.title.into(),
            about: r.about.into(),
            group: r.group.into(),
            recommended: r.recommended,
        })
        .collect()
}

/// Its files, its title and its line.
pub fn get(id: &str) -> Option<(Files, &'static str, &'static str)> {
    let r = READY.iter().find(|r| r.id == id)?;
    // Git can give the text other line ends on another computer. It has to be the same one everywhere.
    Some((
        vec![("SKILL.md".into(), r.text.replace("\r\n", "\n").into_bytes())],
        r.title,
        r.about,
    ))
}
