//! Pictures in what a tool gives back, as Claude Code sends them: blocks of the Messages API.

use super::tests::Test;
use super::*;

/// A tool that the user allowed, from the call to its result.
fn uses(t: &mut Test, id: &str, name: &str, content: Value) -> Vec<Out> {
    let call = json!({ "type": "tool_use", "id": id, "name": name, "input": {} });
    t.says(json!({ "type": "assistant", "parent_tool_use_id": null, "message": { "content": [call] } }));
    let input = json!({ "hook_event_name": "PreToolUse", "tool_name": name, "tool_input": {}, "tool_use_id": id });
    let hook = json!({ "subtype": "hook_callback", "callback_id": "step", "input": input });
    t.says(json!({ "type": "control_request", "request_id": format!("h-{id}"), "request": hook }));
    for out in t.told() {
        if let Out::Step { ask, .. } = out {
            t.chat.command(In::Allow { ask });
        }
    }
    let ask =
        json!({ "subtype": "can_use_tool", "tool_name": name, "input": {}, "tool_use_id": id });
    t.says(json!({ "type": "control_request", "request_id": format!("p-{id}"), "request": ask }));
    t.told();
    let result = json!({ "type": "tool_result", "tool_use_id": id, "content": content });
    t.says(
        json!({ "type": "user", "parent_tool_use_id": null, "message": { "content": [result] } }),
    );
    t.told()
}

#[test]
fn a_picture_of_a_tool_comes_with_its_step_and_not_as_a_word() {
    let mut t = Test::new(Setting::AskMe);
    let picture = |data: &str| json!({ "type": "image", "source": { "type": "base64", "media_type": "image/png", "data": data } });
    let far =
        json!({ "type": "image", "source": { "type": "url", "url": "https://x.test/a.png" } });
    let content =
        json!([picture("AAAA"), { "type": "text", "text": "Took it." }, picture("BBBB"), far]);
    let told = uses(&mut t, "1", "mcp__browser__shot", content);
    let [
        Out::Pictures {
            helper: None,
            step: Some(of),
            all,
        },
        Out::Body {
            body:
                Body::StepDone {
                    step,
                    ok: true,
                    output,
                    ..
                },
            ..
        },
    ] = &told[..]
    else {
        panic!("{told:?}")
    };
    assert_eq!(*of, step.id);
    assert_eq!(output.as_deref(), Some("Took it."));
    let data = |d: &str| Picture::Data(d.into());
    assert_eq!(*all, [data("AAAA"), data("BBBB"), Picture::Address]);

    // Only a picture: no words at all. And no picture: nothing about one.
    let told = uses(&mut t, "2", "mcp__browser__shot", json!([picture("AAAA")]));
    assert!(matches!(
        &told[..],
        [
            Out::Pictures { .. },
            Out::Body {
                body: Body::StepDone { output: None, .. },
                ..
            }
        ]
    ));
    let told = uses(&mut t, "3", "mcp__browser__shot", json!("[image]"));
    assert!(
        matches!(&told[..], [Out::Body { body: Body::StepDone { output: Some(o), .. }, .. }] if o == "[image]")
    );
}
