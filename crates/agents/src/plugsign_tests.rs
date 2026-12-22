//! The agent is played here, over a pipe in memory. What the real ones answer is in `real_plugs.rs`.

use super::*;
use tokio::io::{DuplexStream, duplex};

const QUICK: Duration = Duration::from_millis(5);
const PAGE: &str = "https://auth.example/authorize?state=S-1&code_challenge=C-1";

/// Plays Claude: `says` gets each request and how many of its kind came before.
async fn claude(at: DuplexStream, mut says: impl FnMut(&Value, usize) -> Result<Value, String>) {
    let (from, mut to) = tokio::io::split(at);
    let mut lines = BufReader::new(from).lines();
    let mut before: Vec<Value> = vec![];
    while let Ok(Some(line)) = lines.next_line().await {
        let v: Value = serde_json::from_str(&line).unwrap();
        let (id, request) = (&v["request_id"], &v["request"]);
        let n = before.iter().filter(|b| **b == request["subtype"]).count();
        before.push(request["subtype"].clone());
        let response = match says(request, n) {
            Ok(r) => json!({ "subtype": "success", "request_id": id, "response": r }),
            Err(e) => json!({ "subtype": "error", "request_id": id, "error": e }),
        };
        // Something else can always come in between.
        let line = json!({ "type": "control_response", "response": response });
        let all = format!("{}\nnot json\n{line}\n", json!({ "type": "system" }));
        if to.write_all(all.as_bytes()).await.is_err() {
            return;
        }
    }
}

fn status(is: &str) -> Result<Value, String> {
    Ok(
        json!({ "mcpServers": [{ "name": "other", "status": "failed" }, { "name": "notes", "status": is }] }),
    )
}

async fn claude_signs(
    says: impl FnMut(&Value, usize) -> Result<Value, String>,
) -> (Result<SignEnd, Problem>, Vec<String>) {
    let (ours, theirs) = duplex(4096);
    let (from, to) = tokio::io::split(ours);
    let mut pages = vec![];
    let mut heard = |url| pages.push(url);
    let mut talk = Claude::new(to, from);
    let end = tokio::select! {
        end = talk.sign_in("notes", QUICK, &mut heard) => end,
        _ = claude(theirs, says) => panic!("it ended first"),
    };
    (end, pages)
}

#[tokio::test]
async fn claude_opens_one_page_and_then_it_works() {
    let (end, pages) = claude_signs(|r, n| match r["subtype"].as_str().unwrap() {
        "mcp_status" => status(["pending", "needs-auth", "needs-auth", "connected"][n.min(3)]),
        "mcp_authenticate" => {
            assert_eq!(r["serverName"], "notes");
            Ok(json!({ "authUrl": PAGE, "requiresUserAction": true }))
        }
        "mcp_oauth_callback_url" => {
            assert!(!r["callbackUrl"].as_str().unwrap().contains("code"));
            Err("Invalid callback URL: missing authorization code.".into())
        }
        _ => Ok(json!({})),
    })
    .await;
    assert_eq!((end, pages), (Ok(SignEnd::In), vec![PAGE.to_string()]));
}

#[tokio::test]
async fn claude_does_not_say_no_so_we_notice_it() {
    let (end, _) = claude_signs(|r, n| match r["subtype"].as_str().unwrap() {
        "mcp_status" => status("needs-auth"),
        "mcp_authenticate" => Ok(json!({ "authUrl": PAGE, "requiresUserAction": true })),
        "mcp_oauth_callback_url" if n > 1 => Err("No active OAuth flow for server: notes".into()),
        "mcp_oauth_callback_url" => Err("Invalid callback URL".into()),
        _ => Ok(json!({})),
    })
    .await;
    assert_eq!(end, Ok(SignEnd::Refused));
}

#[tokio::test]
async fn one_that_works_already_needs_no_page() {
    let (end, pages) = claude_signs(|r, _| match r["subtype"].as_str().unwrap() {
        "mcp_status" => status("connected"),
        "initialize" => Ok(json!({})),
        other => panic!("{other}"),
    })
    .await;
    assert_eq!((end, pages.len()), (Ok(SignEnd::In), 0));
}

#[tokio::test]
async fn what_goes_wrong_is_said_in_our_words() {
    let said = "SDK auth failed: does not support dynamic client registration ?code=SECRET";
    let (end, _) = claude_signs(|r, _| match r["subtype"].as_str().unwrap() {
        "mcp_status" => status("needs-auth"),
        "mcp_authenticate" => Err(said.into()),
        _ => Ok(json!({})),
    })
    .await;
    let p = end.unwrap_err();
    assert!(p.text.contains("only lets in programs"), "{p:?}");
    assert!(!format!("{p:?}").contains("SECRET"));
}

#[tokio::test]
async fn claude_forgets_it() {
    let (ours, theirs) = duplex(4096);
    let (from, to) = tokio::io::split(ours);
    let mut talk = Claude::new(to, from);
    let says = |r: &Value, _| match r["subtype"].as_str().unwrap() {
        "mcp_status" => status("connected"),
        "mcp_clear_auth" if r["serverName"] == "notes" => Ok(json!({})),
        "initialize" => Ok(json!({})),
        other => panic!("{other}"),
    };
    let end = tokio::select! {
        end = talk.sign_out("notes", QUICK) => end,
        _ = claude(theirs, says) => panic!("it ended first"),
    };
    assert_eq!(end, Ok(()));
}

async fn codex(after: Vec<Value>) -> (Result<SignEnd, Problem>, Vec<String>) {
    let (ours, theirs) = duplex(4096);
    let (from, to) = tokio::io::split(ours);
    let plays = async move {
        let (from, mut to) = tokio::io::split(theirs);
        let mut lines = BufReader::new(from).lines();
        for method in ["initialize", "initialized", "mcpServer/oauth/login"] {
            let line = lines.next_line().await.unwrap().unwrap();
            let v: Value = serde_json::from_str(&line).unwrap();
            assert_eq!(v["method"], method);
            if method == "mcpServer/oauth/login" {
                assert_eq!(v["params"]["name"], "notes");
            }
        }
        for line in after {
            to.write_all(format!("{line}\n").as_bytes()).await.unwrap();
        }
        // The pipe closes here.
    };
    let mut pages = vec![];
    let mut heard = |url| pages.push(url);
    let (end, ()) = tokio::join!(codex_signs(to, from, json!({}), "notes", &mut heard), plays);
    (end, pages)
}

fn done(name: &str, ok: bool, error: &str) -> Value {
    json!({ "method": "mcpServer/oauthLogin/completed", "params": { "name": name, "success": ok, "error": error } })
}

#[tokio::test]
async fn codex_tells_how_it_ended() {
    let page = json!({ "id": 1, "result": { "authorizationUrl": PAGE } });
    let (end, pages) = codex(vec![
        json!({ "id": 0, "result": {} }),
        page.clone(),
        done("other", false, ""),
        done("notes", true, ""),
    ])
    .await;
    assert_eq!((end, pages), (Ok(SignEnd::In), vec![PAGE.to_string()]));
    let said = "OAuth provider returned `access_denied`: You said no";
    let (end, _) = codex(vec![page.clone(), done("notes", false, said)]).await;
    assert_eq!(end, Ok(SignEnd::Refused));
    let (end, _) = codex(vec![page.clone(), done("notes", false, "bad ?code=SECRET")]).await;
    assert_eq!(end.unwrap_err(), no(AGAIN));
    // It ended in the middle.
    let (end, _) = codex(vec![page]).await;
    assert!(end.unwrap_err().text.contains("Codex stopped"));
    let error =
        json!({ "id": 1, "error": { "message": "Dynamic client registration not supported" } });
    let (end, _) = codex(vec![error]).await;
    assert!(end.unwrap_err().text.contains("only lets in programs"));
}

#[test]
fn only_a_real_page_opens() {
    for fine in [PAGE, "http://127.0.0.1:81/a?b=1", "http://localhost/a"] {
        assert_eq!(page(fine).as_deref(), Ok(fine));
    }
    for bad in [
        "",
        "file:///C:/x.exe",
        "ms-settings:",
        "javascript:alert(1)",
        "http://auth.example/a",
        "https://",
        "https://auth.example@evil.example/",
        "https://auth.example/\" & calc",
        "http://127.0.0.1.evil.example/",
        "http://localhost@evil.example/",
    ] {
        assert!(page(bad).is_err(), "{bad}");
    }
}
