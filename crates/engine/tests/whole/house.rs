//! What the settings read and keep: the user's rules, what tasks used, and what they take of this computer.

use crate::window::*;
use protocol::*;

#[tokio::test]
async fn rules_reach_the_agent_and_the_pages_have_their_numbers() {
    let p = Place::new();
    let engine = p.start("50");
    let mut w = p.window().await;
    let project = w.add_project(&p.project()).await;
    let rule = |text: &str| HouseRule {
        id: text.into(),
        text: text.into(),
        on: true,
        projects: vec![],
    };
    let rules = vec![rule("Answer in Dutch"), rule(" ")];
    let Reply::Rules { rules } = w.ask(Call::RulesSet { rules }).await.unwrap() else {
        panic!()
    };
    assert_eq!(rules.len(), 1);
    let task = w.start_task(&project, "fix it", Setting::AskMe).await;
    w.allow_all(&task, TaskState::Ready).await;
    // The chat shows only what the user wrote. The agent got the rules: that is kept, so that it hears them once.
    let chat = w.chat(&task).await;
    assert!(
        !serde_json::to_string(&chat)
            .unwrap()
            .contains("Answer in Dutch")
    );
    let kept = std::fs::read_to_string(p.data().join("rules.json")).unwrap();
    let kept: serde_json::Value = serde_json::from_str(&kept).unwrap();
    assert_eq!(kept["told"][&task][1], "- Answer in Dutch");

    let Reply::Usage { rows, .. } = w.ask(Call::UsageRead { days: 7 }).await.unwrap() else {
        panic!()
    };
    assert!(rows.iter().any(|r| r.task == task && r.turns > 0));
    let Reply::Resources { resources } = w.ask(Call::ResourcesRead {}).await.unwrap() else {
        panic!()
    };
    // The one without a task is Savrion itself.
    let own = resources.loads.iter().find(|l| l.task.is_none()).unwrap();
    if cfg!(windows) {
        assert!(own.memory > 0 && resources.free < resources.memory);
    }
    let Reply::Storage { storage } = w.ask(Call::StorageRead {}).await.unwrap() else {
        panic!()
    };
    assert!(storage.chats > 0);
    if cfg!(windows) {
        assert!(storage.free > 0 && storage.free < storage.size);
    }
    assert!(storage.copies.iter().any(|c| c.task == task && c.size > 0));

    drop(engine);
    let _engine = p.start("50");
    let mut w = p.window().await;
    let Reply::Rules { rules } = w.ask(Call::RulesRead {}).await.unwrap() else {
        panic!()
    };
    assert_eq!(rules[0].text, "Answer in Dutch", "also after a restart");
}
