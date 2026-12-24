//! Settings of a repository that start a program: each is named in the question, in its own words.

mod common;
use common::*;
use protocol::ProblemKind;

/// What the question names. Nothing: there is no question.
fn asked(w: &World) -> Vec<String> {
    match w.git.ask_programs(&w.user) {
        Ok(()) => vec![],
        Err(p) => {
            assert_eq!(p.kind, ProblemKind::FolderPrograms, "{p:?}");
            let said: serde_json::Value = serde_json::from_str(&p.detail.unwrap()).unwrap();
            said["programs"].as_array().unwrap().iter().map(|n| n.as_str().unwrap().to_string()).collect()
        }
    }
}

fn quiet(w: &World) {
    assert_eq!(asked(w), Vec::<String>::new());
    assert!(w.git.programs_allowed(&w.user));
}

#[test]
fn every_setting_that_starts_something_has_its_sentence() {
    let files = "When Git reads or saves files";
    let compares = "When Git compares files";
    let combines = "When Git combines changes";
    let signs = "When Git signs or checks a signature";
    let edits = "When Git opens an editor";
    let connects = "When Git connects to another computer";
    let shows = "When Git displays results";
    let mails = "When Git sends changes by email";
    let line = "When Git adds a line to a commit message";
    let all = [
        ("core.hooksPath", "A custom folder of Git scripts"),
        ("core.fsmonitor", "A program that watches files"),
        ("core.sshCommand", connects),
        ("core.gitProxy", connects),
        ("core.askPass", "A program that asks for a password"),
        ("core.editor", edits),
        ("core.pager", shows),
        ("core.alternateRefsCommand", "When Git looks for other versions"),
        ("sequence.editor", edits),
        ("pager.log", shows),
        ("gpg.program", signs),
        ("gpg.ssh.program", signs),
        ("gpg.ssh.defaultKeyCommand", signs),
        ("alias.x", "A shortcut that runs a command"),
        ("hook.x.command", "A command Git runs on an event"),
        ("filter.x.clean", files),
        ("filter.x.smudge", files),
        ("filter.x.process", files),
        ("diff.external", compares),
        ("diff.x.command", compares),
        ("diff.x.textconv", compares),
        ("difftool.x.cmd", compares),
        ("difftool.x.path", compares),
        ("merge.x.driver", combines),
        ("mergetool.x.cmd", combines),
        ("mergetool.x.path", combines),
        ("remote.x.uploadpack", connects),
        ("remote.x.receivepack", connects),
        ("remote.x.vcs", connects),
        ("submodule.x.update", "When Git updates another project"),
        ("lfs.customtransfer.x.path", "When Git transfers large files"),
        ("lfs.extension.x.clean", "When Git transfers large files"),
        ("protocol.allow", connects),
        ("protocol.ext.allow", connects),
        ("trailer.x.cmd", line),
        ("trailer.x.command", line),
        ("gc.recentObjectsHook", "When Git cleans up old versions"),
        ("interactive.diffFilter", "When Git lets you choose between changes"),
        ("tar.x.command", "When Git packs files into an archive"),
        ("man.x.cmd", "When Git shows its manual"),
        ("man.x.path", "When Git shows its manual"),
        ("browser.x.cmd", "When Git opens a page in a browser"),
        ("browser.x.path", "When Git opens a page in a browser"),
        ("guitool.x.cmd", "A tool in the window of Git"),
        ("imap.tunnel", mails),
        ("instaweb.httpd", "When Git shows a project in a browser"),
        ("instaweb.modulePath", "When Git shows a project in a browser"),
        ("sendemail.sendmailCmd", mails),
        ("sendemail.smtpServer", mails),
        ("sendemail.toCmd", mails),
        ("sendemail.ccCmd", mails),
        ("sendemail.headerCmd", mails),
        ("sendemail.x.toCmd", mails),
        ("svn.authorsProg", "When Git works with Subversion"),
    ];
    let w = World::new();
    let set = |key: &str, value: &str| sh(&w.user, &["config", key, value]);
    for (key, _) in all {
        // An alias and an update only run something with a `!`. The last is a program as it is.
        let value = if key.starts_with("protocol") { "always" } else { "!/x" };
        set(key, if key.ends_with("smtpServer") { "/x" } else { value });
    }
    set("credential.https://a.example.helper", "x");
    let mut expected: Vec<String> = all.iter().map(|(key, says)| format!("{says} ({})", key.to_lowercase())).collect();
    expected.push("A helper that can handle your Git sign-in".into());
    expected.sort();
    assert_eq!(asked(&w), expected);

    let w = World::new();
    sh(&w.user, &["config", "credential.gitHubHelper", "x"]);
    assert_eq!(asked(&w), ["A helper that can handle your Git sign-in"]);

    // What starts nothing.
    let w = World::new();
    for (key, value) in [
        ("protocol.ext.allow", "never"),
        ("protocol.file.allow", "always"),
        ("sendemail.smtpServer", "mail.example.com"),
        ("sendemail.to", "a@example.com"),
        ("trailer.x.key", "x"),
        ("gc.auto", "0"),
        ("gc.recentObjectsHook", ""),
    ] {
        sh(&w.user, &["config", key, value]);
    }
    quiet(&w);
}
