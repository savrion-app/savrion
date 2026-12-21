//! Whether a command that an agent already ran without a question only read something.
//!
//! Many agents have a list of their own of commands that they run without asking, such as `ls`. One of those doesn't mean
//! that Ask me can't hold the agent. Anything else that it runs without asking does.
//!
//! The text comes from the agent and nobody knows which shell read it, so nothing is parsed here. Only a few programs
//! count, written with plain letters and one space between the words, which mean the same in Bash, PowerShell and cmd.
//! When in doubt it doesn't count. Left out on purpose, although agents often call them safe: `git` (its settings and
//! aliases start programs, also for `git status`), `find` (`-exec`, `-delete`), `sort` and `tree` (`-o`), `sed`, `awk`,
//! `rg` (`--pre`), `env` and `xargs`.

use super::steps::runs_in;
use crate::step::{Place, find};
use serde_json::Value;
use std::path::Path;

/// Each program with the letters that can stand behind one `-`. With every letter here it still only reads.
const READS: [(&str, &str); 9] = [
    ("ls", "1AFRSahlrt"),
    ("dir", ""),
    ("cat", "n"),
    ("type", ""),
    ("head", "0123456789cn"),
    ("tail", "0123456789cn"),
    ("wc", "clmw"),
    ("grep", "EFHLchilnorvwx"),
    ("echo", ""),
];
/// These only as they stand here.
const WHOLE: [&str; 4] = ["pwd", "whoami", "dir /a", "dir /b"];

/// `call`: a step that runs a command, with everything the agent told about it.
pub fn only_reads(call: &Value, root: &Path) -> bool {
    let Some(given) = call["rawInput"].as_object() else {
        return false;
    };
    let mut line = None;
    for (key, value) in given.iter().filter(|(_, v)| !v.is_null()) {
        let fine = match key.as_str() {
            "command" | "cmd" => {
                line.is_none() && {
                    line = value.as_str();
                    line.is_some()
                }
            }
            "description" | "explanation" | "reason" => value.is_string(),
            "timeout" => value.is_u64(),
            "is_background" | "run_in_background" => *value == false,
            // The names below are looked up from the top.
            "cwd" | "workdir" | "directory" | "working_directory" | "dir_path" => value
                .as_str()
                .is_some_and(|folder| runs_in(root, folder).is_none()),
            // Such as `env`, `shell`, `args`, or a second command.
            _ => false,
        };
        if !fine {
            return false;
        }
    }
    line.is_some_and(|line| line_reads(line, root))
}

fn line_reads(line: &str, root: &Path) -> bool {
    let mut words = line.split(' ');
    let name = words.next().unwrap_or_default();
    let fine = WHOLE.contains(&line)
        || READS
            .iter()
            .find(|(n, _)| *n == name)
            .is_some_and(|(_, letters)| words.all(|w| word(w, letters, root)));
    fine && !(cfg!(windows) && planted(name, root))
}

/// Letters that belong to the program, or a name inside the project. Never through a link that leads out of it, to
/// another computer (`//server/share`) or to a device.
fn word(word: &str, letters: &str, root: &Path) -> bool {
    if let Some(set) = word.strip_prefix('-') {
        return !set.is_empty() && set.chars().all(|c| letters.contains(c));
    }
    let plain = |c: char| c.is_ascii_alphanumeric() || "_-./".contains(c);
    !word.is_empty()
        && word.chars().all(plain)
        && !word.split('/').any(|part| part == "..")
        && matches!(find(root, root, word), Place::Inside(..))
}

/// cmd looks for a program in its own folder first, so there `ls` can be the `ls.bat` of the project.
fn planted(name: &str, root: &Path) -> bool {
    const RUNS: [&str; 12] = [
        "com", "exe", "bat", "cmd", "vbs", "vbe", "js", "jse", "wsf", "wsh", "msc", "ps1",
    ];
    RUNS.iter().any(|end| {
        root.join(format!("{name}.{end}"))
            .symlink_metadata()
            .is_ok()
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn reads(line: &str, root: &Path) -> bool {
        only_reads(&json!({ "rawInput": { "command": line } }), root)
    }

    #[test]
    fn a_plain_look_only_reads() {
        let dir = tempfile::tempdir().unwrap();
        for line in [
            "ls",
            "ls -la",
            "ls -l -a src",
            "ls -R ./src/deep",
            "dir",
            "dir /b",
            "pwd",
            "whoami",
            "cat seed.txt",
            "cat -n src/a-b_c.rs notes.md",
            "type notes.txt",
            "head -20 a.txt",
            "head -n 20 a.txt",
            "tail -5 a.txt",
            "wc -l a.txt",
            "grep -rn TODO src",
            "echo done",
        ] {
            assert!(reads(line, dir.path()), "{line}");
        }
    }

    #[test]
    fn nothing_that_can_do_more_counts_as_reading() {
        let dir = tempfile::tempdir().unwrap();
        for line in [
            // Another command behind or inside a harmless one.
            "ls; rm a.txt",
            "ls ;rm a.txt",
            "ls && rm a.txt",
            "ls || rm a.txt",
            "ls & rm a.txt",
            "ls&rm a.txt",
            "ls | xargs rm",
            "cat a.txt | sh",
            "ls $(rm a.txt)",
            "ls `rm a.txt`",
            "ls ${IFS}a",
            "ls \"$(rm a.txt)\"",
            "cat <(rm a.txt)",
            "ls\nrm a.txt",
            "ls\rrm a.txt",
            "ls\r\nrm a.txt",
            "ls -la\n",
            "ls \\\nrm",
            "ls\u{2028}rm a.txt",
            "ls\u{85}rm a.txt",
            "ls\0rm a.txt",
            // Writing with a redirect.
            "cat a.txt > b.txt",
            "cat a.txt >b.txt",
            "cat a.txt >> b.txt",
            "ls >| b.txt",
            "ls 2> b.txt",
            "echo hi > a.txt",
            "echo hi>a.txt",
            "ls &> b.txt",
            "cat << EOF",
            "cat < a.txt",
            // What the shell fills in can become an option or another path.
            "ls *",
            "cat ?.txt",
            "cat [a-z].txt",
            "cat {a,b}",
            "cat ~/.ssh/id_rsa",
            "cat $HOME/a",
            "ls !!",
            "ls # x",
            // Programs that can start another or write.
            "find . -exec rm {} +",
            "find . -execdir rm a ;",
            "find . -delete",
            "find . -name a.txt",
            "xargs rm",
            "env ls",
            "sudo ls",
            "command ls",
            "exec ls",
            "eval ls",
            "sort -o a.txt a.txt",
            "tree -o a.txt",
            "sed -i s/a/b/ a.txt",
            "awk 1 a.txt",
            "rg --pre x a",
            "tee a.txt",
            "rm a.txt",
            "mv a b",
            "touch a",
            "curl example.com",
            "nslookup example.com",
            "npm test",
            "python x.py",
            // Git starts what its settings and aliases say.
            "git status",
            "git log",
            "git diff",
            "git -c core.fsmonitor=x status",
            "git -c alias.st=!rm st",
            "git --exec-path=. status",
            "git st",
            "git diff --ext-diff",
            "git diff --output=a.txt",
            "git push",
            // A shell of its own.
            "bash -c ls",
            "/bin/bash -lc ls",
            "sh -c ls",
            "cmd /c dir",
            "powershell -c ls",
            "powershell -EncodedCommand bABzAA==",
            "pwsh -c ls",
            // PowerShell.
            "Get-ChildItem | Remove-Item",
            "ls | % { rm $_ }",
            "ls (rm a.txt)",
            "ls @(rm a.txt)",
            "ls -Filter a.txt",
            "cat env:PATH",
            "cat a.txt | Set-Content b.txt",
            "iex ls",
            "& ls",
            ". ls",
            "ls -OutVariable x",
            // cmd.
            "dir & del a.txt",
            "dir ^& del a.txt",
            "type a.txt > b.txt",
            "type %USERPROFILE%",
            "dir /s /b",
            "dir/b&del",
            "type a.txt:hidden",
            "for %i in (a) do del %i",
            // Another program with the same name, or a name that only looks like it.
            "./ls",
            "/tmp/ls",
            "bin/ls",
            "LS",
            "ls.exe",
            "\"ls\"",
            "l''s",
            "l\\s",
            "FOO=1 ls",
            "PATH=. ls",
            "\u{217c}s",
            // Outside the project, another computer, or a device.
            "cat ../a.txt",
            "cat src/../../a.txt",
            "cat /etc/passwd",
            "cat //server/share/a.txt",
            "cat \\\\server\\share\\a.txt",
            "cat C:/a.txt",
            "cat https://example.com",
            // Options that we don't know.
            "ls --color",
            "cat --help",
            "tail -f a.txt",
            "grep -f a.txt b.txt",
            "ls -",
            "ls --",
            "pwd x",
            "whoami /all",
            // Not written plainly.
            "",
            " ",
            " ls",
            "ls ",
            "ls  -la",
            "ls\t-la",
            "ls\u{a0}-la",
        ] {
            assert!(!reads(line, dir.path()), "{line:?}");
        }
    }

    #[test]
    fn what_goes_along_with_the_command_counts_too() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        std::fs::create_dir(root.join("sub")).unwrap();
        let judged = |input: Value| only_reads(&json!({ "rawInput": input }), root);
        let whole = root.display().to_string();
        for input in [
            json!({ "command": "ls", "description": "Look; rm -rf /", "timeout": 5000 }),
            json!({ "command": "ls", "is_background": false, "run_in_background": false }),
            json!({ "command": "ls", "cwd": whole, "env": null }),
            json!({ "cmd": "ls", "workdir": "." }),
        ] {
            assert!(judged(input.clone()), "{input}");
        }
        for input in [
            json!({ "command": "ls", "env": { "PATH": "." } }),
            json!({ "command": "ls", "args": ["-la"] }),
            json!({ "command": "ls", "cmd": "rm a.txt" }),
            json!({ "command": "rm a.txt", "cmd": "ls" }),
            json!({ "command": "ls", "shell": "x" }),
            json!({ "command": "ls", "stdin": "x" }),
            json!({ "command": "ls", "is_background": true }),
            json!({ "command": "ls", "cwd": "sub" }),
            json!({ "command": "ls", "cwd": ".." }),
            json!({ "command": "ls", "cwd": "//server/share" }),
            json!({ "command": "ls", "timeout": "5; rm" }),
            json!({ "command": ["ls"] }),
            json!({ "command": ["bash", "-lc", "ls"] }),
            json!({ "command": { "a": "ls" } }),
            json!({ "description": "ls" }),
            json!({}),
            json!("ls"),
            Value::Null,
        ] {
            assert!(!judged(input.clone()), "{input}");
        }
        // Only the words of a title say nothing about what ran.
        assert!(!only_reads(
            &json!({ "kind": "execute", "title": "ls" }),
            root
        ));
    }

    #[cfg(unix)]
    #[test]
    fn a_link_out_of_the_project_is_not_followed() {
        let (dir, other) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
        std::fs::write(dir.path().join("in.txt"), "").unwrap();
        std::os::unix::fs::symlink(other.path(), dir.path().join("out")).unwrap();
        std::os::unix::fs::symlink("in.txt", dir.path().join("near")).unwrap();
        assert!(reads("cat near", dir.path()));
        assert!(!reads("cat out/a.txt", dir.path()));
        // The whole path of something in the project is fine there.
        let whole = dir.path().canonicalize().unwrap().join("in.txt");
        assert!(reads(&format!("cat {}", whole.display()), dir.path()));
    }

    #[cfg(windows)]
    #[test]
    fn a_program_of_the_project_with_that_name_does_not_count() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::write(dir.path().join("LS.Bat"), "").unwrap();
        assert!(!reads("ls", dir.path()) && !reads("ls -la", dir.path()));
        assert!(reads("cat a.txt", dir.path()));
        std::fs::write(dir.path().join("whoami.exe"), "").unwrap();
        assert!(!reads("whoami", dir.path()));
    }
}
