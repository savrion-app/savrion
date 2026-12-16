//! A pretend `gh` for tests. It never goes to the internet: it answers from `answers.json` in `PRETEND_GH_DIR` and writes
//! down every call in `calls.jsonl` there. The engine's tests build it too, as `engine-gh`.
//!
//! A key is `GET repos/tide/pool/pulls/1` or `graphql SavrionPulls`. A value has `body` (or `text`), and can have
//! `status`, `heads`, and `then`: answers that change because of this call. `mode` is a file with `signed out`,
//! `offline`, `limited` or `slow`. A sign-in goes on until there is a file `typed`.

use serde_json::{Value, json};
use std::hash::{DefaultHasher, Hash, Hasher};
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::process::exit;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

fn main() {
    let dir = PathBuf::from(std::env::var_os("PRETEND_GH_DIR").expect("PRETEND_GH_DIR"));
    let args: Vec<String> = std::env::args().skip(1).collect();
    let after = |name: &str| args.iter().position(|a| a == name).and_then(|i| args.get(i + 1)).cloned();
    let mode = std::fs::read_to_string(dir.join("mode")).unwrap_or_default();
    match args.first().map(String::as_str) {
        Some("api") => {}
        Some("auth") if args.get(1).is_some_and(|a| a == "login") => return sign_in(&dir, &args, mode.trim()),
        _ => {
            note(&dir, &json!({ "args": args }));
            eprintln!("unknown command");
            exit(1)
        }
    }
    let body: Value = match after("--input") {
        Some(_) => {
            let mut all = vec![];
            std::io::stdin().read_to_end(&mut all).unwrap();
            serde_json::from_slice(&all).unwrap()
        }
        None => Value::Null,
    };
    let path = args.last().unwrap();
    let query = body["query"].as_str().unwrap_or_default();
    let key = match path.as_str() {
        "graphql" => format!("graphql {}", query.split([' ', '(']).nth(1).unwrap_or_default()),
        _ => format!("{} {path}", after("--method").unwrap()),
    };
    let etag = args.iter().find_map(|a| a.strip_prefix("If-None-Match: "));
    note(&dir, &json!({ "key": key, "body": body, "again": etag.is_some() }));
    match mode.trim() {
        "signed out" => {
            eprintln!("To get started with GitHub CLI, please run:  gh auth login");
            exit(4)
        }
        "offline" => {
            eprintln!("error connecting to api.github.com\ncheck your internet connection or https://githubstatus.com");
            exit(1)
        }
        "limited" => {
            let reset = SystemTime::now().duration_since(UNIX_EPOCH).unwrap().as_secs() + 600;
            let heads = [("X-Ratelimit-Remaining", "0".to_string()), ("X-Ratelimit-Reset", reset.to_string())];
            say(403, &heads, br#"{"message":"API rate limit exceeded for user ID 1."}"#)
        }
        "slow" => std::thread::sleep(Duration::from_millis(1500)),
        _ => {}
    }
    let file = dir.join("answers.json");
    let mut answers: Value = serde_json::from_slice(&std::fs::read(&file).unwrap()).unwrap();
    // A moment in a question is never the same twice, so an answer can have `*` there.
    let any = |name: &str, key: &str| match key.split_once(name) {
        Some((a, b)) => format!("{a}{name}*{}", b.find('&').map_or("", |i| &b[i..])),
        None => key.to_string(),
    };
    let loose = any("since=", &any("created=", &key));
    let Some(found) = answers.get(&key).or_else(|| answers.get(&loose)).cloned() else {
        say(404, &[], br#"{"message":"Not Found"}"#);
    };
    if let Some(then) = found["then"].as_object() {
        for (key, value) in then {
            answers[key] = value.clone();
        }
        // At once, because another call may read it now.
        let new = dir.join(format!("answers.{}", std::process::id()));
        std::fs::write(&new, answers.to_string()).unwrap();
        std::fs::rename(new, file).unwrap();
    }
    let mut found = found;
    for (name, after) in [("contexts", "checks"), ("checkSuites", "suites")] {
        let most =
            query.split(&format!("{name}(first: ")).nth(1).and_then(|q| q.split([',', ')']).next()?.parse().ok());
        if let Some(most) = most {
            let after = body["variables"][after].as_str().and_then(|a| a.parse().ok()).unwrap_or(0);
            pages(&mut found["body"], name, most, after);
        }
    }
    let body = found["text"].as_str().map_or_else(|| found["body"].to_string(), String::from);
    let mut hash = DefaultHasher::new();
    body.hash(&mut hash);
    let tag = format!("W/\"{:x}\"", hash.finish());
    if etag == Some(&tag) {
        say(304, &[("Etag", tag)], b"");
    }
    let mut heads = vec![("Content-Type", "application/json; charset=utf-8".to_string())];
    if after("--method").as_deref() == Some("GET") {
        heads.push(("Etag", tag));
    }
    let more: Vec<(String, String)> = found["heads"]
        .as_object()
        .into_iter()
        .flatten()
        .map(|(k, v)| (k.clone(), v.as_str().unwrap().into()))
        .collect();
    heads.extend(more.iter().map(|(k, v)| (k.as_str(), v.clone())));
    say(found["status"].as_u64().unwrap_or(200) as u16, &heads, body.as_bytes())
}

/// Like GitHub, a list in an answer is never longer than what the question asked for, and says if there's more.
fn pages(v: &mut Value, name: &str, most: usize, after: usize) {
    if let Some(list) = v.get_mut(name).filter(|l| l["nodes"].is_array()) {
        let all = list["nodes"].as_array().cloned().unwrap_or_default();
        let end = (after + most).min(all.len());
        list["nodes"] = json!(all[after.min(end)..end]);
        list["totalCount"] = json!(all.len());
        list["pageInfo"] = json!({ "hasNextPage": end < all.len(), "endCursor": end.to_string() });
    }
    match v {
        Value::Object(o) => o.values_mut().for_each(|v| pages(v, name, most, after)),
        Value::Array(a) => a.iter_mut().for_each(|v| pages(v, name, most, after)),
        _ => {}
    }
}

/// As `gh api --include` does: what isn't good ends with 1, and its message goes to the other output too.
fn say(status: u16, heads: &[(&str, String)], body: &[u8]) -> ! {
    let mut out = format!("HTTP/2.0 {status} Pretend\r\n").into_bytes();
    for (name, value) in heads {
        out.extend(format!("{name}: {value}\r\n").bytes());
    }
    out.extend(b"\r\n");
    out.extend(body);
    std::io::stdout().write_all(&out).unwrap();
    if !(200..300).contains(&status) {
        eprintln!("gh: HTTP {status}");
        exit(1)
    }
    exit(0)
}

fn sign_in(dir: &Path, args: &[String], mode: &str) {
    note(dir, &json!({ "args": args }));
    if mode == "offline" {
        eprintln!("error connecting to github.com");
        exit(1)
    }
    eprintln!("\n! First copy your one-time code: AB12-9XYZ");
    eprintln!("Open this URL to continue in your web browser: https://github.com/login/device");
    for _ in 0..600 {
        if dir.join("typed").exists() {
            let _ = std::fs::remove_file(dir.join("mode"));
            eprintln!("Authentication complete.\nLogged in as sam");
            return;
        }
        std::thread::sleep(Duration::from_millis(50));
    }
    eprintln!("failed to authenticate via web browser: context deadline exceeded");
    exit(1)
}

fn note(dir: &Path, call: &Value) {
    let mut f = std::fs::OpenOptions::new().create(true).append(true).open(dir.join("calls.jsonl")).unwrap();
    f.write_all(format!("{call}\n").as_bytes()).unwrap();
}
