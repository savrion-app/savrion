//! A pretend `codex app-server` for tests of the plan and its saved resets. No model, no internet, no sign-in. What the
//! account has is in `pretend.json`, in the folder of `CODEX_HOME`, or else of `PRETEND_CODEX_HOME`. It never looks
//! anywhere else, so it can't touch the real one:
//!
//! `{"id":"acc-1","mail":"a@example.com","five":100,"week":62,"credits":[{"id":"c1","until":1800000000}],"keys":[]}`
//!
//! `version`: "0.140.0" knows no resets, "0.141.0" tells only how many. `next` is how the next use goes, once:
//! "lost-before" and "lost-after" end without an answer before or after it is used, "late" says that OpenAI didn't answer
//! after it was used, "nothing", and "slow" takes 2 seconds. Every use that was asked is a line in `asked.txt`.

use serde_json::{Value, json};
use std::io::{BufRead, Write};
use std::path::{Path, PathBuf};
use std::time::Duration;

fn put(v: &Value) {
    let mut out = std::io::stdout().lock();
    let _ = writeln!(out, "{v}");
    let _ = out.flush();
}

fn load(home: &Path) -> Value {
    let text = std::fs::read(home.join("pretend.json")).unwrap_or_default();
    serde_json::from_slice(&text).unwrap_or_else(|_| json!({}))
}

fn save(home: &Path, state: &Value) {
    let new = home.join("pretend.new");
    std::fs::write(&new, state.to_string()).unwrap();
    std::fs::rename(new, home.join("pretend.json")).unwrap();
}

/// The number in the middle of the version.
fn minor(state: &Value) -> u32 {
    let version = state["version"].as_str().unwrap_or("0.179.0");
    version.split('.').nth(1).unwrap().parse().unwrap()
}

fn limits(state: &Value) -> Value {
    let now = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap()
        .as_secs();
    let window = |used: &Value, minutes: u64| json!({"usedPercent":used.as_f64().unwrap_or(0.0),"windowDurationMins":minutes,"resetsAt":now + minutes * 30});
    let mut v = json!({"rateLimits":{"limitId":"codex","limitName":null,"primary":window(&state["five"], 300),"secondary":window(&state["week"], 10_080)}});
    let credits = state["credits"].as_array().cloned().unwrap_or_default();
    if minor(state) >= 141 {
        v["rateLimitResetCredits"] = json!({"availableCount":credits.len()});
    }
    if minor(state) >= 143 {
        let one = |c: &Value| json!({"id":c["id"],"resetType":"codexRateLimits","status":"available","grantedAt":1,"expiresAt":c["until"],"title":"Full reset","description":null});
        v["rateLimitResetCredits"]["credits"] = credits.iter().map(one).collect();
    }
    if minor(state) >= 179 {
        v["accountId"] = state["id"].clone();
        v["ordinaryUsageAllowed"] = json!(state["five"].as_f64() < Some(100.0));
    }
    v
}

fn consume(home: &Path, params: &Value) -> Result<Value, (i64, String)> {
    let mut state = load(home);
    let mut asked = std::fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(home.join("asked.txt"))
        .unwrap();
    writeln!(asked, "{params}").unwrap();
    if minor(&state) < 141 {
        let unknown = "Invalid request: unknown variant `account/rateLimitResetCredit/consume`";
        return Err((-32600, unknown.into()));
    }
    let next = state["next"].as_str().unwrap_or_default().to_string();
    state["next"] = Value::Null;
    save(home, &state);
    match next.as_str() {
        "lost-before" => std::process::exit(3),
        "nothing" => return Ok(json!({"outcome":"nothingToReset"})),
        "slow" => std::thread::sleep(Duration::from_secs(2)),
        _ => {}
    }
    let key = &params["idempotencyKey"];
    let mut keys = state["keys"].as_array().cloned().unwrap_or_default();
    if keys.contains(key) {
        return Ok(json!({"outcome":"alreadyRedeemed"}));
    }
    let mut credits = state["credits"].as_array().cloned().unwrap_or_default();
    let at = match params["creditId"].as_str() {
        Some(id) => credits.iter().position(|c| c["id"] == id),
        None => (!credits.is_empty()).then_some(0),
    };
    let Some(at) = at else {
        return Ok(json!({"outcome":"noCredit"}));
    };
    credits.remove(at);
    keys.push(key.clone());
    (state["credits"], state["keys"]) = (json!(credits), json!(keys));
    (state["five"], state["week"]) = (json!(0), json!(0));
    save(home, &state);
    match next.as_str() {
        "lost-after" => std::process::exit(3),
        "late" => Err((-32603, "rate limit reset consume timed out".into())),
        _ => Ok(json!({"outcome":"reset"})),
    }
}

fn main() {
    let home = std::env::var_os("CODEX_HOME").or_else(|| std::env::var_os("PRETEND_CODEX_HOME"));
    let home = PathBuf::from(home.expect("a folder for the pretend account"));
    for line in std::io::stdin().lock().lines() {
        let Ok(line) = line else { return };
        let v: Value = serde_json::from_str(&line).unwrap_or_default();
        let Some(method) = v["method"].as_str().filter(|_| !v["id"].is_null()) else {
            continue;
        };
        let state = load(&home);
        let answer = match method {
            "initialize" => {
                let version = state["version"].as_str().unwrap_or("0.179.0");
                Ok(json!({"userAgent":format!("pretend/{version} (test)")}))
            }
            "account/read" => Ok(
                json!({"requiresOpenaiAuth":true,"account":{"type":"chatgpt","email":state["mail"],"planType":"plus"}}),
            ),
            "model/list" => {
                Ok(json!({"data":[{"model":"pretend","displayName":"Pretend","isDefault":true}]}))
            }
            "account/rateLimits/read" => Ok(limits(&state)),
            "account/rateLimitResetCredit/consume" => consume(&home, &v["params"]),
            other => Err((
                -32600,
                format!("Invalid request: unknown variant `{other}`"),
            )),
        };
        put(&match answer {
            Ok(result) => json!({"id":v["id"],"result":result}),
            Err((code, message)) => json!({"id":v["id"],"error":{"code":code,"message":message}}),
        });
    }
}
