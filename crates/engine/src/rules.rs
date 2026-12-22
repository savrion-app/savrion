//! Which steps of an agent are allowed. Everything that decides about this is in this file.
//!
//! A step runs only after `decide` says `Allow`, after the user presses Allow, or when the user allowed exactly this from
//! now on (allow.rs). No answer means no. Nothing around an agent stops it besides these: they read a step before it runs.

use crate::problem;
use protocol::*;

#[derive(Debug, PartialEq)]
pub enum Verdict {
    Allow,
    /// Why, in words for the agent.
    Deny(&'static str),
    Ask,
}

/// Where a step happens. The agents judge it, the way their own tools read a path.
pub use agents::Place;

/// `clear`: allow.rs found nothing risky in this step. It stays in the copy, as far as reading it can tell.
pub fn decide(setting: Setting, kind: StepKind, place: Place, clear: bool) -> Verdict {
    use StepKind::*;
    match (kind, setting) {
        // "Full access": the user chose that nothing asks. Each step still comes by here, so the chat shows it, Stop
        // works and another setting counts from the next step on.
        (_, Setting::OnItsOwn) => Verdict::Allow,
        (Read, _) if matches!(place, Place::Inside | Place::Git) && clear => Verdict::Allow,
        // The user's own terminals, see `agents::page`. Anything can be in there, so the user says it each time.
        (Page, _) if place == Place::Outside => Verdict::Ask,
        // It only looks at what is there.
        (Page, Setting::PlanFirst) if place == Place::Inside => Verdict::Ask,
        (Edit | Command | Tool | Picture | Page | Make, Setting::PlanFirst) => Verdict::Deny(
            "The user chose Plan first: only read files, change nothing and run no commands. Write a plan and ask to start with it.",
        ),
        // Changes in `.git` always ask here: a program can be hidden there.
        (Edit, Setting::Automatic) if clear && place == Place::Inside => Verdict::Allow,
        // Only pages of this computer, and only in the tab that the user sees too.
        (Page, Setting::Automatic) => Verdict::Allow,
        (Command | Web, Setting::Automatic) if clear && place != Place::Git => Verdict::Allow,
        _ => Verdict::Ask,
    }
}

/// For the agent, after its step was stopped because the user chose a stricter setting.
/// `silent`: this agent can't ask, so it may simply do less.
pub fn switched(to: Setting, silent: bool) -> &'static str {
    match to {
        Setting::AskMe | Setting::Automatic if silent => {
            "The user gave you less access, so your last step was stopped. It may be half done, so check that first, and then go \
             on. You can only change files in this folder now. If something needs more than that, don't look for a way around it: \
             say what it is, and leave it."
        }
        Setting::PlanFirst => {
            "The user switched to Plan first. Stop changing things, and write a plan for what is left."
        }
        Setting::AskMe | Setting::Automatic => {
            "The user wants to be asked about more steps now, so your last step was stopped. It may be half done, so check that \
             first. Then go on: do the step again if it's still needed, and the user gets a question."
        }
        Setting::OnItsOwn => {
            "Your last step was stopped for a moment. It may be half done, so check that first, and then go on."
        }
    }
}

/// The card with "May I do this?". The words are ours and not the agent's. No answer is suggested.
pub fn question(id: Id, step: Step, place: Place, asked: Time) -> Question {
    use StepKind::*;
    let all = "It runs with your rights, so it can reach all your files and the internet.";
    let (title, line) = match (step.kind, place) {
        (Command, Place::Git) => (
            "Run this command? It's about the settings of Git.",
            "It can hide a program there that runs later without a question, the next time anyone uses Git in this copy.",
        ),
        (Command, _) => ("Run this command?", all),
        (Edit, Place::Git) => (
            "Change the settings of Git in the copy?",
            "A program can be hidden there that runs later without a question, the next time anyone uses Git in this copy.",
        ),
        (Edit, Place::Inside) => (
            "Change this file?",
            "It's in the task's own copy. Your folder stays as it is.",
        ),
        (Edit, Place::Outside) => (
            "Change a file outside the task's copy?",
            "This changes your own file at once.",
        ),
        (Edit, Place::Unknown) => (
            "Change this file?",
            "Savrion can't tell where this file is.",
        ),
        (Read, Place::Unknown) => ("Read this?", "Savrion can't tell where this is."),
        (Read, _) => (
            "Read something outside the task's copy?",
            "The agent and its company then see what is in it.",
        ),
        (Web, _) => (
            "Open this website?",
            "The address can carry text from your project to that site.",
        ),
        (Tool, _) => ("Use this tool?", "Savrion can't see what it does."),
        (Picture, _) => ("Make a picture?", "This uses your plan."),
        (Page, Place::Outside) => (
            "Read what is in your terminal?",
            "The agent and its company then see the last lines of the terminals you opened in this chat. Savrion takes out the \
             values of your .env files, and can miss other keys.",
        ),
        (Make, _) => (
            "Make this?",
            "It costs money at the service where you have your own key.",
        ),
        (Page, _) => (
            "Use the page in the browser tab?",
            "Only pages of this computer. The agent and its company then see what is on it.",
        ),
        (Plan, _) => ("Take this step?", "Savrion can't see what it does."),
    };
    let answer = |id: &str, label: &str| Answer {
        id: id.into(),
        label: label.into(),
        line: None,
        main: false,
        preview: None,
        picture: None,
    };
    let part = Part {
        title: title.into(),
        line: Some(line.into()),
        answers: vec![answer("allow", "Allow"), answer("deny", "Decline")],
        many: false,
        free: false,
    };
    Question {
        id,
        kind: QuestionKind::Permission,
        asked,
        parts: vec![part],
        step: Some(step),
        steps: vec![],
        plan: None,
    }
}

/// How far a yes goes.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Yes {
    Once,
    Task,
    Project,
}

/// Only the button allows a step, and only an answer that the question really had. Words never do: they go to the agent,
/// and it has to ask again.
pub fn allowed(q: &Question, given: &[Given]) -> Result<Result<Yes, String>, Problem> {
    let [one] = given else {
        return Err(problem("A permission has exactly one answer.", None));
    };
    let text = one.text.as_deref().map(str::trim).filter(|t| !t.is_empty());
    let chosen: Vec<&str> = one.answers.iter().map(String::as_str).collect();
    let there = |id: &str| q.parts.iter().flat_map(|p| &p.answers).any(|a| a.id == id);
    match (chosen.as_slice(), text) {
        (["allow"], None) => Ok(Ok(Yes::Once)),
        (["allow_task"], None) if there("allow_task") => Ok(Ok(Yes::Task)),
        (["allow_project"], None) if there("allow_project") => Ok(Ok(Yes::Project)),
        (["deny"], None) => Ok(Err(agents::DECLINED.into())),
        (["deny"] | [], Some(text)) => Ok(Err(format!(
            "The user didn't allow this step and said: {text}\nAsk again if you still want to do it."
        ))),
        _ => Err(problem("Choose Allow or Decline.", None)),
    }
}

/// If you can see in a command that it's about `.git` or the settings of Git. It asks anyway, and this only gives the
/// reason. There are many ways to hide it.
pub fn changes_git(command: &str) -> bool {
    let text = command.to_lowercase();
    let words: Vec<&str> = text
        .split(|c: char| !(c.is_alphanumeric() || "._-~".contains(c)))
        .collect();
    let git = words.iter().position(|w| matches!(*w, "git" | "git.exe"));
    let config = git.is_some_and(|i| {
        words[i..]
            .iter()
            .any(|w| matches!(*w, "config" | "-c" | "--config-env"))
    });
    config
        || words.iter().any(|w| *w == ".git" || w.starts_with("git~"))
        || ["hookspath", "fsmonitor", "sshcommand"]
            .iter()
            .any(|k| text.contains(k))
}
#[cfg(test)]
mod tests {
    use super::*;
    use Place::*;
    use Setting::*;

    const DENY: Verdict = Verdict::Deny("");

    /// `clear` as for a step that allow.rs has nothing against.
    fn judged(setting: Setting, kind: StepKind, place: Place, clear: bool) -> Verdict {
        match decide(setting, kind, place, clear) {
            Verdict::Deny(_) => DENY,
            other => other,
        }
    }

    fn verdict(setting: Setting, kind: StepKind, place: Place) -> Verdict {
        judged(setting, kind, place, true)
    }

    // ---------- SPEC.md, "How much the agent decides", the first table

    #[test]
    fn plan_first_only_reads_and_runs_no_commands() {
        assert_eq!(verdict(PlanFirst, StepKind::Read, Inside), Verdict::Allow);
        assert_eq!(verdict(PlanFirst, StepKind::Command, Inside), DENY);
        for place in [Inside, Outside, Unknown] {
            assert_eq!(verdict(PlanFirst, StepKind::Edit, place), DENY);
            assert_eq!(verdict(PlanFirst, StepKind::Command, place), DENY);
        }
    }

    #[test]
    fn ask_me_asks_before_every_edit_and_every_command() {
        for place in [Inside, Outside, Unknown] {
            assert_eq!(verdict(AskMe, StepKind::Edit, place), Verdict::Ask);
            assert_eq!(verdict(AskMe, StepKind::Command, place), Verdict::Ask);
        }
    }

    #[test]
    fn automatic_asks_only_for_what_isnt_clear_or_leaves_the_copy() {
        use StepKind::*;
        for (kind, place, clear, asks) in [
            (Read, Inside, true, false),
            (Read, Inside, false, true),
            (Read, Outside, true, true),
            (Edit, Inside, true, false),
            (Edit, Inside, false, true),
            (Edit, Outside, true, true),
            (Edit, Unknown, true, true),
            (Edit, Git, true, true),
            (Command, Unknown, true, false),
            (Command, Unknown, false, true),
            (Command, Git, true, true),
            (Web, Unknown, true, false),
            (Web, Unknown, false, true),
            (Tool, Unknown, true, true),
            (Picture, Unknown, true, true),
            (Page, Unknown, true, false),
            (Page, Outside, true, true),
            (Make, Unknown, true, true),
            (Plan, Unknown, true, true),
        ] {
            let want = if asks { Verdict::Ask } else { Verdict::Allow };
            assert_eq!(
                judged(Automatic, kind, place, clear),
                want,
                "{kind:?} {place:?} {clear}"
            );
        }
    }

    #[test]
    fn your_terminal_asks_each_time() {
        for setting in [PlanFirst, AskMe, Automatic] {
            assert_eq!(judged(setting, StepKind::Page, Outside, true), Verdict::Ask);
        }
    }

    #[test]
    fn full_access_never_asks() {
        for kind in ALL {
            for place in [Inside, Git, Outside, Unknown] {
                assert_eq!(judged(OnItsOwn, kind, place, false), Verdict::Allow);
            }
        }
    }

    #[test]
    fn a_file_with_keys_asks_in_every_setting_but_full_access() {
        for setting in [PlanFirst, AskMe, Automatic] {
            let v = judged(setting, StepKind::Read, Inside, false);
            assert_eq!(v, Verdict::Ask);
        }
    }

    // ---------- "Where each setting runs things"

    #[test]
    fn plugins_are_off_in_plan_first() {
        assert_eq!(verdict(PlanFirst, StepKind::Tool, Unknown), DENY);
    }

    #[test]
    fn plugins_ask_each_time_in_ask_me() {
        assert_eq!(verdict(AskMe, StepKind::Tool, Unknown), Verdict::Ask);
    }

    const ALL: [StepKind; 9] = {
        use StepKind::*;
        [Read, Edit, Command, Web, Tool, Plan, Picture, Page, Make]
    };

    // ---------- section 8, "What counts as risky"

    #[test]
    fn every_line_of_the_table_of_risky_steps() {
        use StepKind::*;
        let ask = || Verdict::Ask;
        let table = [
            // the line in SPEC.md, the kind of step, where, Plan first, Ask me
            (
                "Read files in the task's own copy",
                Read,
                Inside,
                Verdict::Allow,
                Verdict::Allow,
            ),
            (
                "Edit files in the task's own copy",
                Edit,
                Inside,
                DENY,
                ask(),
            ),
            (
                "Read other files, keys and settings",
                Read,
                Outside,
                ask(),
                ask(),
            ),
            ("Read what can't be placed", Read, Unknown, ask(), ask()),
            ("Run commands in the copy", Command, Inside, DENY, ask()),
            ("Run commands outside it", Command, Unknown, DENY, ask()),
            ("Install packages", Command, Unknown, DENY, ask()),
            ("Change a database", Command, Unknown, DENY, ask()),
            ("Open websites", Web, Unknown, ask(), ask()),
            ("Use plugins", Tool, Unknown, DENY, ask()),
            ("Use your logins", Tool, Unknown, DENY, ask()),
            ("Push and open pull requests", Command, Unknown, DENY, ask()),
            (
                "Comment on or approve pull requests, merge into main",
                Command,
                Unknown,
                DENY,
                ask(),
            ),
            (
                "Pay, delete data, write to people, new logins",
                Tool,
                Unknown,
                DENY,
                ask(),
            ),
            ("Make a picture", Picture, Unknown, DENY, ask()),
            ("A plan that arrives as a step", Plan, Unknown, ask(), ask()),
        ];
        for (line, kind, place, plan_first, ask_me) in table {
            assert_eq!(
                verdict(PlanFirst, kind, place),
                plan_first,
                "{line}, Plan first"
            );
            assert_eq!(verdict(AskMe, kind, place), ask_me, "{line}, Ask me");
        }
    }

    // ---------- "When an agent asks you something"

    fn step(kind: StepKind) -> Step {
        Step {
            id: "s".into(),
            kind,
            title: "x".into(),
            why: None,
            file: None,
            diff: None,
            more: vec![],
        }
    }

    #[test]
    fn a_permission_never_has_a_suggested_answer() {
        for kind in ALL {
            for place in [Inside, Outside, Unknown] {
                let q = question("q".into(), step(kind), place, String::new());
                assert_eq!(q.parts.len(), 1);
                assert!(q.parts[0].answers.iter().all(|a| !a.main));
                assert!(!q.parts[0].free && !q.parts[0].many);
            }
        }
    }

    #[test]
    fn only_the_button_allows_and_words_never_do() {
        let given = |answers: &[&str], text: Option<&str>| Given {
            answers: answers.iter().map(|a| a.to_string()).collect(),
            text: text.map(Into::into),
        };
        let mut q = question("q".into(), step(StepKind::Command), Unknown, String::new());
        assert_eq!(allowed(&q, &[given(&["allow"], None)]), Ok(Ok(Yes::Once)));
        assert_eq!(
            allowed(&q, &[given(&["allow"], Some(" "))]),
            Ok(Ok(Yes::Once))
        );
        // A window can't give an answer that the question didn't have.
        for (id, yes) in [("allow_task", Yes::Task), ("allow_project", Yes::Project)] {
            let mine = [given(&[id], None)];
            assert!(allowed(&q, &mine).is_err());
            let mut more = q.parts[0].answers[0].clone();
            more.id = id.into();
            q.parts[0].answers.push(more);
            assert_eq!(allowed(&q, &mine), Ok(Ok(yes)));
            assert!(allowed(&q, &[given(&[id], Some("but not now"))]).is_err());
        }
        for no in [
            given(&["deny"], None),
            given(&[], Some("yes, allow")),
            given(&["deny"], Some("use pnpm")),
        ] {
            assert!(matches!(allowed(&q, &[no]), Ok(Err(_))));
        }
        for unclear in [
            vec![],
            vec![given(&[], None)],
            vec![given(&["allow", "deny"], None)],
            vec![given(&["allow"], Some("but first stop"))],
            vec![given(&["Allow"], None)],
            vec![given(&["allow"], None), given(&["allow"], None)],
        ] {
            assert!(allowed(&q, &unclear).is_err(), "{unclear:?}");
        }
    }

    // ---------- where a path is

    #[test]
    fn changes_in_git_always_ask_and_say_why() {
        for setting in [AskMe, Automatic] {
            assert_eq!(verdict(setting, StepKind::Edit, Git), Verdict::Ask);
            assert_eq!(verdict(setting, StepKind::Command, Git), Verdict::Ask);
        }
        assert_eq!(verdict(PlanFirst, StepKind::Edit, Git), DENY);
        let told = changes_git;
        for c in [
            "git config core.hooksPath x",
            "echo x > .git/hooks/pre-commit",
            "cp a .GIT\\config",
            "git -c core.fsmonitor=x status",
            "git.exe -C . config a b",
        ] {
            assert!(told(c), "{c}");
        }
        for c in [
            "git status",
            "npm test",
            "cat .gitignore",
            "cat tsconfig.json",
        ] {
            assert!(!told(c), "{c}");
        }
        let q = question("q".into(), step(StepKind::Edit), Git, String::new());
        assert!(q.parts[0].line.as_ref().unwrap().contains("hidden"));
    }

    /// Only opening such a path sends your Windows sign-in to that server. A pipe shows if anyone came. The agents judge
    /// paths now, and the engine relies on it, also in files.rs.
    #[cfg(windows)]
    #[tokio::test]
    async fn a_network_path_is_never_opened() {
        use tokio::net::windows::named_pipe::ServerOptions;
        let tmp = tempfile::tempdir().unwrap();
        let top = tmp.path();
        let name = format!("savrion-rules-{}", std::process::id());
        let server = ServerOptions::new()
            .reject_remote_clients(false)
            .create(format!(r"\\.\pipe\{name}"))
            .unwrap();
        // `localhost` stands for any server: Windows goes there over the network too.
        let mut paths = vec![
            format!(r"\\localhost\pipe\{name}"),
            format!(" //localhost/pipe/{name}"),
            format!(r"\\.\pipe\{name}"),
        ];
        paths.push(format!(r"\\?\UNC\localhost\pipe\{name}"));
        for path in &paths {
            assert_ne!(agents::place(top, path), Inside, "{path}");
        }
        let came =
            tokio::time::timeout(std::time::Duration::from_millis(500), server.connect()).await;
        assert!(came.is_err(), "one of {paths:?} was opened");
    }
}
