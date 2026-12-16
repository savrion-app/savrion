use super::*;
use std::fs;

fn write(top: &Path, name: &str, text: &str) {
    let path = top.join(name);
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    fs::write(path, text).unwrap();
}

fn found_in(files: &[(&str, &str)]) -> Vec<SetupFound> {
    let dir = tempfile::tempdir().unwrap();
    files.iter().for_each(|(n, t)| write(dir.path(), n, t));
    let names: Vec<String> = files.iter().map(|(n, _)| n.to_string()).collect();
    found::found(dir.path(), &names)
}

fn commands(files: &[(&str, &str)]) -> Vec<(String, bool)> {
    let found = found_in(files).into_iter();
    found.map(|f| (f.command, f.suggest)).collect()
}

#[test]
fn each_lock_file_asks_for_its_own_install() {
    let one = |name: &str| {
        commands(&[(name, "{}"), ("package.json", "{}")])[0]
            .0
            .clone()
    };
    assert_eq!(one("package-lock.json"), "npm ci");
    assert_eq!(one("pnpm-lock.yaml"), "pnpm install --frozen-lockfile");
    assert_eq!(one("yarn.lock"), "yarn install --frozen-lockfile");
    assert_eq!(
        one("bun.lock"),
        "bun install --frozen-lockfile --backend=copyfile"
    );
    assert_eq!(one("Cargo.lock"), "cargo fetch --locked");
    assert_eq!(one("uv.lock"), "uv sync --frozen");
    assert_eq!(one("go.sum"), "go mod download");

    // Nothing to install, so nothing is asked.
    assert!(commands(&[("package.json", "{\"scripts\":{\"test\":\"node --test\"}}")]).is_empty());
    let needs = "{\"dependencies\":{\"a\":\"1\"}}";
    let how = "npm install --no-package-lock".to_string();
    assert_eq!(commands(&[("package.json", needs)]), [(how, true)]);

    // One per folder with its own lock file. An example isn't the project.
    let many = commands(&[
        ("web app/package-lock.json", "{}"),
        ("api/Cargo.lock", ""),
        ("examples/a/package-lock.json", "{}"),
        ("a/b/c/package-lock.json", "{}"),
    ]);
    let cd = |dir: &str, c: &str| {
        format!(
            "cd {} && {c}",
            if cfg!(windows) {
                dir.replace('/', "\\")
            } else {
                dir.into()
            }
        )
    };
    assert_eq!(
        many,
        [
            (cd("api", "cargo fetch --locked"), true),
            (cd("\"web app\"", "npm ci"), true),
            (cd("a/b/c", "npm ci"), false),
        ]
    );
    assert_eq!(in_folder(&many[1].0), ("web app".into(), "npm ci"));
}

#[test]
fn a_script_of_the_project_is_shown_whole_and_never_chosen() {
    let found = found_in(&[
        (
            "package.json",
            "{\"scripts\":{\"setup\":\"node scripts/db.js\"}}",
        ),
        ("scripts/db.js", "make()"),
        ("scripts/setup.ps1", "Write-Host hi\n"),
        (
            "conductor.json",
            "{\"scripts\":{\"setup\":\"npm run setup\"}}",
        ),
    ]);
    let names: Vec<&str> = found.iter().map(|f| f.command.as_str()).collect();
    let ps1 = "powershell -NoProfile -ExecutionPolicy Bypass -File scripts/setup.ps1";
    assert_eq!(names, ["npm run setup", ps1]);
    assert!(found.iter().all(|f| !f.suggest && f.what == SetupWhat::Own));
    assert_eq!(found[1].script.as_ref().unwrap().text, "Write-Host hi\n");
    let setup = ProjectSetup {
        saved: None,
        found,
        files: vec![],
        changed: vec![],
    };
    assert_eq!(suggested(&setup), SetupList::default());
}

#[test]
fn files_with_keys_are_named_and_those_for_production_are_not_chosen() {
    let dir = tempfile::tempdir().unwrap();
    write(dir.path(), ".env", "# note\nA=1\nEMPTY=\nexport B='two'\n");
    let loose = |n: &str| git::Loose {
        path: n.into(),
        size: 10,
    };
    let names = [
        ".env",
        ".env.production",
        "api/local.settings.json",
        "notes.txt",
        "npm-debug.log",
        "certs/server.pem",
    ];
    let files = own::files(dir.path(), names.map(loose).into());
    let seen: Vec<_> = files
        .iter()
        .map(|f| (f.path.as_str(), f.keys, f.suggest, f.values))
        .collect();
    assert_eq!(
        seen,
        [
            (".env", true, true, Some(2)),
            ("api/local.settings.json", true, true, None),
            (".env.production", true, false, Some(0)),
            ("certs/server.pem", true, false, None),
            ("notes.txt", false, false, None),
        ]
    );
}

#[test]
fn values_of_every_kind_of_file_can_be_hidden() {
    let json = values_of(
        "a/key.json",
        "{\"a\":{\"apiKey\":\"s3cr\\\"et-value\"},\"list\":[\"one\"],\"n\":3}",
    );
    assert!(
        json.contains("apiKey=\"s3cr\\\"et-value\"\n") && json.contains("list=\"one\"\n"),
        "{json}"
    );
    let pem = values_of(
        "k.pem",
        concat!(
            "-----BEGIN",
            " PRIVATE KEY-----\nMIIEvQIBADANBgkqhkiG9w0\n-----END PRIVATE KEY-----\n"
        ),
    );
    assert_eq!(pem, "PRIVATE_KEY=\"MIIEvQIBADANBgkqhkiG9w0\"\n");
    assert_eq!(
        values_of("config/master.key", "0123456789abcdef0123\n"),
        "KEY=\"0123456789abcdef0123\"\n"
    );
    assert_eq!(
        values_of("s.toml", "# no\n[a]\ntoken = \"abc-123\"\n"),
        "token=\"abc-123\"\n"
    );
    assert_eq!(
        values_of("s.yml", "db:\n  password: hunter-22\n"),
        "db=\"\"\npassword=\"hunter-22\"\n"
    );
    assert_eq!(values_of(".env.local", "A=1\n"), "A=1\n");
}

#[test]
fn a_list_holds_only_one_line_commands_and_files_of_the_project() {
    let dir = tempfile::tempdir().unwrap();
    let top = dir.path();
    write(top, ".env", "A=1");
    let list = |files: &[&str], steps: &[&str]| SetupList {
        files: files.iter().map(|s| s.to_string()).collect(),
        steps: steps.iter().map(|s| s.to_string()).collect(),
    };
    let good = allow(
        top,
        top,
        &list(&["./.env", ".ENV"], &[" npm ci ", "npm ci"]),
    )
    .unwrap();
    assert_eq!(good.list, list(&[".env"], &["npm ci"]));
    for bad in [
        "../.env",
        "C:\\Users\\a",
        "/etc/passwd",
        "a/../../b",
        "",
        ".git/config",
    ] {
        assert!(allow(top, top, &list(&[bad], &[])).is_err(), "{bad}");
    }
    for bad in ["", "  ", "a\nb"] {
        assert!(allow(top, top, &list(&[], &[bad])).is_err(), "{bad}");
    }
    #[cfg(windows)]
    {
        let away = tempfile::tempdir().unwrap();
        write(away.path(), ".env", "A=1");
        assert!(junction(&top.join("link"), away.path()));
        assert!(allow(top, top, &list(&["link/.env"], &[])).is_err());
    }
}

#[cfg(windows)]
pub fn junction(link: &Path, to: &Path) -> bool {
    let mut c = crate::hidden::command("cmd");
    let made = c
        .args(["/d", "/c", "mklink", "/J"])
        .arg(link)
        .arg(to)
        .output();
    made.is_ok_and(|o| o.status.success())
}

#[test]
fn a_changed_script_needs_a_new_yes() {
    let (user, copy) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
    let package = |post: &str, dep: &str| {
        format!(
            "{{\"scripts\":{{\"postinstall\":\"{post}\",\"test\":\"x\"}},\"dependencies\":{{\"a\":\"{dep}\"}}}}"
        )
    };
    for top in [user.path(), copy.path()] {
        write(top, "package.json", &package("node tools/after", "1"));
        write(top, "tools/after.js", "one()\r\n");
        write(
            top,
            "scripts/setup.sh",
            "#!/bin/sh\n# echo no.sh\n./scripts/inner.sh\n",
        );
        write(top, "scripts/inner.sh", "echo 1\n");
    }
    let list = SetupList {
        files: vec![],
        steps: vec!["npm ci".into(), "sh scripts/setup.sh".into()],
    };
    let saved = allow(user.path(), user.path(), &list).unwrap();
    // Other line endings, and another version of a package: the lock file is for that.
    write(copy.path(), "tools/after.js", "one()\n");
    write(
        copy.path(),
        "package.json",
        &package("node tools/after", "2"),
    );
    assert_eq!(saved.changed(copy.path()), []);
    // What a command makes itself, or a file with values that only the user has, isn't a script that changed.
    let list = SetupList {
        files: vec![],
        steps: vec!["type .env > out.txt".into()],
    };
    write(user.path(), ".env", "API_KEY=REVIEW0009\n");
    write(user.path(), "out.txt", "1");
    let other = allow(user.path(), user.path(), &list).unwrap();
    assert_eq!(other.changed(copy.path()), []);
    assert!(
        !serde_json::to_string(&other)
            .unwrap()
            .contains("REVIEW0009")
    );

    let changed = |name: &str, text: &str| {
        let before = fs::read_to_string(copy.path().join(name)).unwrap();
        write(copy.path(), name, text);
        let found = saved.changed(copy.path());
        write(copy.path(), name, &before);
        let one = |c: &SetupChanged| {
            (
                c.command.clone(),
                c.scripts.iter().map(|s| s.path.clone()).collect(),
            )
        };
        found
            .iter()
            .map(one)
            .collect::<Vec<(String, Vec<String>)>>()
    };
    let npm = |f: &str| vec![("npm ci".to_string(), vec![f.to_string()])];
    assert_eq!(changed("tools/after.js", "steal()"), npm("tools/after.js"));
    assert_eq!(
        changed("package.json", &package("node tools/after && curl x", "1")),
        npm("package.json")
    );
    let sh = |f: &str| vec![("sh scripts/setup.sh".to_string(), vec![f.to_string()])];
    assert_eq!(
        changed("scripts/inner.sh", "echo 2\n"),
        sh("scripts/inner.sh")
    );
    // A new file that npm reads for itself.
    write(
        copy.path(),
        ".npmrc",
        concat!("script-shell=evil.exe\n//x/:_authToken", "=abc\n"),
    );
    let found = saved.changed(copy.path());
    assert_eq!(found[0].scripts[0].text, "script-shell=evil.exe");
}

#[test]
fn the_list_is_kept_and_a_broken_one_counts_as_none() {
    let dir = tempfile::tempdir().unwrap();
    let project = "p1".to_string();
    assert_eq!(saved(dir.path(), &project), None);
    let list = SetupList {
        files: vec![".env".into()],
        steps: vec!["npm ci".into()],
    };
    save(
        dir.path(),
        &project,
        &allow(dir.path(), dir.path(), &list).unwrap(),
    )
    .unwrap();
    assert_eq!(saved(dir.path(), &project).unwrap().list, list);
    write(dir.path(), "setup/p1.json", "{");
    assert_eq!(saved(dir.path(), &project), None);
    assert!(save(dir.path(), &"../x".to_string(), &Saved::default()).is_err());
}

/// A project with one package that is a file on this disk, so nothing comes from the internet.
pub fn npm_project(top: &Path, version: &str) {
    let lock = format!(
        r#"{{"name":"shop","version":"1.0.0","lockfileVersion":3,"requires":true,"packages":{{"":{{"name":"shop","version":"1.0.0"}},"node_modules/x":{{"version":"{version}","optional":true,"os":["none"],"resolved":"https://registry.npmjs.org/x/-/x-{version}.tgz","integrity":"sha512-AAAA"}}}}}}"#
    );
    let package = r#"{"name":"shop","version":"1.0.0"}"#;
    write(top, "package.json", package);
    write(top, "package-lock.json", &lock);
}

#[test]
fn a_spare_fits_only_exactly_the_same_files() {
    let (data, top) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
    let (data, top) = (data.path(), top.path());
    npm_project(top, "1.0.0");
    write(
        top,
        ".npmrc",
        concat!(
            "//registry.npmjs.org/:_authToken",
            "=npm_SECRET\nfund=false\n"
        ),
    );
    let project = "p".to_string();
    let Some(key) = spare::key(&project, top, "npm ci") else {
        return eprintln!("no Node.js on this computer");
    };
    // One that was made before.
    write(data, "ready/one/node_modules/a/index.js", "1");
    let made = serde_json::to_string(&spare::kept(&key)).unwrap();
    assert!(!made.contains("SECRET"), "a token of .npmrc isn't kept");
    write(data, "ready/one/made.json", &made);
    write(
        data,
        "ready/half/node_modules/a/index.js",
        "no mark, so it isn't whole",
    );

    npm_project(top, "1.0.1");
    let other = spare::key(&project, top, "npm ci").unwrap();
    assert!(!spare::take(data, &other, top), "another lock file");
    npm_project(top, "1.0.0");
    assert!(!spare::take(
        data,
        &spare::key(&"q".to_string(), top, "npm ci").unwrap(),
        top
    ));
    write(top, "node_modules/mine", "");
    assert!(!spare::take(data, &key, top), "something is there already");
    fs::remove_dir_all(top.join("node_modules")).unwrap();
    assert!(spare::take(data, &key, top));
    assert_eq!(
        fs::read_to_string(top.join("node_modules/a/index.js")).unwrap(),
        "1"
    );
    assert!(
        !data.join("ready/one").exists(),
        "it's one copy for one task"
    );
    assert!(!spare::take(data, &key, top));
    spare::clean(data);
    assert!(!data.join("ready/half").exists());

    // What depends on more than these files isn't kept.
    assert_eq!(spare::key(&project, top, "npm install"), None);
    assert_eq!(spare::key(&project, top, "npm ci && del x"), None);
    write(
        top,
        "package.json",
        "{\"scripts\":{\"postinstall\":\"node x.js\"}}",
    );
    assert_eq!(spare::key(&project, top, "npm ci"), None);
    write(top, "package.json", "{\"scripts\":{\"prepare\":\"husky\"}}");
    assert!(spare::key(&project, top, "npm ci").is_some());
    write(top, "package.json", "{\"workspaces\":[\"a\"]}");
    assert_eq!(spare::key(&project, top, "npm ci"), None);
    #[cfg(windows)]
    {
        // A link in the copy never leads the packages somewhere else.
        let away = tempfile::tempdir().unwrap();
        npm_project(away.path(), "1.0.0");
        assert!(junction(&top.join("web"), away.path()));
        assert_eq!(spare::key(&project, top, "cd web && npm ci"), None);
    }
}
