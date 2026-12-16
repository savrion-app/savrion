//! The files of the user that Git doesn't have: which ones a project needs to run, and which ones hold keys.

use protocol::SetupFile;
use serde_json::Value;
use std::path::Path;

/// Larger files that Git ignores are data or a build, and not settings.
const LARGEST: u64 = 4 << 20;

/// Programs read these when they start, and people keep them out of Git because they differ per computer.
const NEEDED: [&str; 14] = [
    "local.settings.json",
    "local.properties",
    "google-services.json",
    "googleservice-info.plist",
    "master.key",
    "terraform.tfvars",
    "firebase-config.json",
    "secrets.toml",
    "appsettings.development.json",
    "appsettings.local.json",
    "config.local.json",
    "config.local.js",
    "config.local.ts",
    "local_settings.py",
];
const KEYS: [&str; 16] = [
    "key",
    "secret",
    "credential",
    "token",
    "password",
    "service",
    "settings",
    "tfvars",
    "local",
    "config",
    "npmrc",
    "netrc",
    ".pem",
    ".pfx",
    ".p12",
    ".jks",
];
/// What programs leave next to the code for themselves.
const LEFT: [&str; 16] = [
    ".log",
    ".tmp",
    ".bak",
    ".swp",
    ".tsbuildinfo",
    ".pyc",
    ".lock",
    ".pid",
    ".map",
    ".user",
    ".suo",
    ".o",
    ".obj",
    ".exe",
    ".dll",
    ".pdb",
];
const LEFT_NAMES: [&str; 7] = [
    ".ds_store",
    "thumbs.db",
    "desktop.ini",
    ".eslintcache",
    ".stylelintcache",
    "next-env.d.ts",
    ".coverage",
];

/// Only development values belong in a copy, so a file for one of these is never chosen for the user.
const LIVE: [&str; 3] = ["prod", "live", "staging"];

pub fn files(top: &Path, loose: Vec<git::Loose>) -> Vec<SetupFile> {
    let has = |name: &str, list: &[&str]| list.iter().any(|w| name.contains(w));
    let file = |l: git::Loose| {
        let name = short(&l.path);
        let env = env_like(&name);
        let left = LEFT.iter().any(|e| name.ends_with(e)) || LEFT_NAMES.contains(&name.as_str());
        if l.size > LARGEST || !super::plain_name(&l.path) || (left && !env) {
            return None;
        }
        let values = env.then(|| super::read(top, &l.path).map_or(0, |t| count(&t)));
        Some(SetupFile {
            keys: env || has(&name, &KEYS),
            suggest: !has(&name, &LIVE) && (env || NEEDED.contains(&name.as_str())),
            values,
            size: l.size,
            path: l.path,
        })
    };
    let mut found: Vec<SetupFile> = loose.into_iter().filter_map(file).collect();
    found.sort_by(|a, b| b.suggest.cmp(&a.suggest).then(a.path.cmp(&b.path)));
    found
}

fn short(path: &str) -> String {
    path.rsplit('/').next().unwrap_or(path).to_lowercase()
}

/// By its name. Not for scripts: what those hold has to be shown before they run.
pub fn holds_keys(path: &str) -> bool {
    let name = short(path);
    let data = [
        "json",
        "yaml",
        "yml",
        "toml",
        "txt",
        "ini",
        "properties",
        "key",
        "pem",
        "pfx",
        "p12",
        "jks",
    ];
    let end = name.rsplit_once('.').map_or("", |(_, e)| e);
    let secret = ["key", "secret", "credential", "token", "password"];
    let ends = ["pem", "pfx", "p12", "jks"].contains(&end);
    let words = data.contains(&end) && secret.iter().any(|w| name.contains(w));
    env_like(&name) || ends || words
}

/// Holds lines such as `NAME=value`.
fn env_like(name: &str) -> bool {
    git::is_env(name) || name == ".dev.vars" || name.ends_with(".env")
}

/// How many values an `.env` file has.
pub fn count(text: &str) -> u32 {
    let value = |l: &&str| match l.trim().split_once('=') {
        Some((name, value)) => !name.starts_with('#') && !value.trim().is_empty(),
        None => false,
    };
    text.lines().filter(value).count() as u32
}

/// The values of a file as lines that `Store::hide` understands, so they stay out of the chat too.
pub fn values_of(path: &str, text: &str) -> String {
    if env_like(&short(path)) {
        return text.into();
    }
    let mut out = String::new();
    if let Ok(v) = serde_json::from_str::<Value>(text) {
        json("", &v, &mut out);
        return out;
    }
    if text.contains("-----BEGIN") {
        // One line of such a key is already too much.
        let body = |l: &&str| l.len() >= 16 && !l.starts_with("-----");
        for line in text.lines().map(str::trim).filter(body) {
            add("PRIVATE_KEY", line, &mut out);
        }
        return out;
    }
    for line in text.lines().map(str::trim) {
        if line.starts_with(['#', ';']) || line.starts_with("//") {
            continue;
        }
        if let Some((name, value)) = line.split_once(['=', ':']) {
            let value = value.trim().trim_end_matches([',', ';']);
            let value = value.trim_matches(['"', '\'', '`']);
            add(name, value, &mut out);
        } else if line.len() >= 16 && !line.contains(char::is_whitespace) {
            // Nothing but the key, such as in `master.key`.
            add("KEY", line, &mut out);
        }
    }
    out
}

fn json(name: &str, v: &Value, out: &mut String) {
    match v {
        Value::String(s) => add(name, s, out),
        Value::Array(all) => all.iter().for_each(|v| json(name, v, out)),
        Value::Object(all) => all.iter().for_each(|(k, v)| json(k, v, out)),
        _ => {}
    }
}

fn add(name: &str, value: &str, out: &mut String) {
    let plain = |c: &char| c.is_alphanumeric() || matches!(c, '_' | '.' | '-');
    let name: String = name.chars().filter(plain).collect();
    let name = if name.is_empty() { "VALUE" } else { &name };
    *out += &format!("{name}=\"{}\"\n", value.replace('"', "\\\""));
}
