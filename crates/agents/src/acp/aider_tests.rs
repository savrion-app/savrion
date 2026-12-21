//! Aider through Savrion's own ACP part, with the pretend Aider of `examples/pretend-aider.rs` as `aider.exe`.

use super::tests::{Chat, add_with, dones, how, said};
use super::*;
use std::path::Path;

fn exe() -> PathBuf {
    let me = std::env::current_exe().unwrap();
    let exe = me
        .parent()
        .unwrap()
        .parent()
        .unwrap()
        .join("examples")
        .join("pretend-aider.exe");
    let changed = |p: &Path| std::fs::metadata(p).and_then(|m| m.modified()).ok();
    let source = Path::new(env!("CARGO_MANIFEST_DIR")).join("examples/pretend-aider.rs");
    assert!(
        changed(&exe) >= changed(&source),
        "first: cargo build -p agents --example pretend-aider"
    );
    exe
}

/// The pretend Aider as `aider.exe`, so Savrion knows it as Aider.
fn aider(id: &str, bin: &Path) -> AgentKind {
    let copy = bin.join("aider.exe");
    std::fs::copy(exe(), &copy).unwrap();
    add_with(id, &format!("\"{}\"", copy.display()))
}

fn note(b: &Body) -> bool {
    matches!(b, Body::Note { text } if text.contains("without asking first"))
}

#[tokio::test]
async fn aider_chats_goes_on_and_is_known_to_act_without_asking() {
    let (dir, bin) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
    let kind = aider("aider-chat", bin.path());
    let acp = unasked(kind, Some("aider".into()), true).acp.unwrap();
    assert_eq!(acp.preset.as_deref(), Some("aider"));
    assert!(!acp.asks_first && !asks_first(kind));
    let info = check(unasked(kind, Some("aider".into()), true), true).await;
    assert_eq!(info.version.as_deref(), Some("0.86.2-pretend"));
    assert!(info.acp.unwrap().trouble.is_none() && info.models.is_empty());

    let mut c = Chat::new(kind, how(dir.path(), Setting::OnItsOwn)).await;
    let text = said(&c.turn("hello").await);
    assert!(
        text.contains("Hello! I am a pretend Aider, with 0 files. Grüße ✓"),
        "{text}"
    );
    for terminal in ["Aider v", "Main model", "Repo-map", "Tokens:"] {
        assert!(!text.contains(terminal), "{text}");
    }
    assert_eq!(said(&c.turn("env PYTHONIOENCODING").await), "utf-8");
    let text = said(&c.turn("remember").await);
    assert!(text.ends_with("You first said: hello"), "{text}");

    // Another time, the same chat goes on from Aider's history.
    let old = c.session();
    c.tell(In::Close);
    assert_eq!(c.gone().await, None);
    let mut start = how(dir.path(), Setting::OnItsOwn);
    start.resume = Some(old);
    let mut c = Chat::new(kind, start).await;
    let text = said(&c.turn("remember").await);
    assert!(text.ends_with("You first said: hello"), "{text}");
}

#[tokio::test]
async fn aider_asks_before_a_new_file_and_edits_others_unasked() {
    let (dir, bin) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
    std::fs::write(dir.path().join("a.txt"), "one").unwrap();
    let kind = aider("aider-gates", bin.path());
    let mut c = Chat::new(kind, how(dir.path(), Setting::AskMe)).await;

    // A file that is there: Aider just changes it, and Savrion says so.
    let all = c.turn("edit a.txt changed").await;
    assert_eq!(c.file("a.txt").as_deref(), Some("changed"));
    let done = dones(&all);
    assert_eq!(done.len(), 1, "{all:#?}");
    assert!(done[0].1);
    assert_eq!(all.iter().filter(|b| note(b)).count(), 1);

    // A new file waits for the user.
    c.all.clear();
    c.send("edit b.txt new", When::WhenDone);
    let (ask, step, place) = c.step().await;
    assert_eq!(
        (step.kind, step.file.as_deref(), place),
        (StepKind::Edit, Some("b.txt"), Place::Inside)
    );
    tokio::time::sleep(Duration::from_millis(300)).await;
    assert_eq!(c.file("b.txt"), None);
    c.tell(In::Allow { ask });
    let all = c.over(false).await;
    assert_eq!(c.file("b.txt").as_deref(), Some("new"));
    assert!(dones(&all).iter().all(|d| d.1), "{all:#?}");

    // A no keeps it away.
    c.all.clear();
    c.send("edit c.txt x", When::WhenDone);
    let (ask, ..) = c.step().await;
    c.tell(In::Deny {
        ask,
        why: String::new(),
    });
    let text = said(&c.over(false).await);
    assert!(text.contains("Skipping edits to c.txt"), "{text}");
    assert_eq!(c.file("c.txt"), None);
}

#[tokio::test]
async fn aider_hears_no_to_any_other_question_and_can_be_stopped() {
    let (dir, bin) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
    let kind = aider("aider-other", bin.path());
    let mut c = Chat::new(kind, how(dir.path(), Setting::OnItsOwn)).await;
    let text = said(&c.turn("sneaky").await);
    assert!(
        text.contains("Not opened.") && !text.contains("OPENED THE BROWSER"),
        "{text}"
    );
    assert!(text.contains("Savrion answered no to Aider's question: Open documentation url"));

    // Stop ends Aider; the next message starts it again.
    c.all.clear();
    c.send("slow", When::WhenDone);
    c.until(|o| matches!(o, Out::Delta { add, .. } if add.contains("Thinking")))
        .await;
    c.tell(In::Stop);
    let all = c.over(false).await;
    assert!(
        all.iter().any(|b| matches!(b, Body::TurnStopped { .. })),
        "{all:#?}"
    );
    assert!(said(&c.turn("hello").await).contains("pretend Aider"));

    // What it complained about comes with the failed turn.
    let all = c.turn("fail").await;
    let problem = all.iter().find_map(|b| match b {
        Body::TurnFailed { problem } => Some(problem.clone()),
        _ => None,
    });
    let detail = problem.unwrap().detail.unwrap_or_default();
    assert!(
        detail.contains("exit code 1") && detail.contains("the pretend model is down"),
        "{detail}"
    );
}
