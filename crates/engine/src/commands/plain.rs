//! Two questions about a command before it runs in the user's own folder: does it clearly only read, and which files does it
//! name? One that only reads never waits for anything. For the rest every file needs a copy first.
//!
//! When in doubt it can write: then it only waits a moment too long.

use super::Shell;
use super::words::{Piece, pieces};

#[derive(Debug, Default, PartialEq)]
pub struct Plain {
    pub reads: bool,
    /// From the top of the folder.
    pub names: Vec<String>,
}

/// Programs that write nothing, whatever their options are.
const BOTH: &str = " echo pwd cd whoami hostname ";
const BASH: &str = " ls cat head tail grep egrep fgrep wc stat du df cut tr cmp diff basename dirname realpath readlink \
    which type true false test nl od md5sum sha1sum sha256sum sha512sum jq comm seq sleep printf column tac rev fold ";
const POWER: &str = " get-content gc cat type get-childitem gci ls dir select-string sls get-location gl get-item gi \
    test-path resolve-path rvpa measure-object measure select-object select sort-object sort format-table ft format-list \
    fl out-string out-null write-output write-host get-date get-command gcm get-filehash convertfrom-json convertto-json \
    get-process ps set-location sl join-path split-path findstr start-sleep ";
/// Git only shows something with these.
const GIT: &str = " status log diff show rev-parse ls-files ls-tree blame describe rev-list merge-base cat-file shortlog \
    name-rev check-ignore count-objects ";
/// With only a question for their version.
const VERSIONS: &str = " node npm npx pnpm yarn bun deno python python3 py pip cargo rustc go java dotnet git ruby php tsc ";

fn listed(list: &str, name: &str) -> bool {
    !name.is_empty() && !name.contains(' ') && list.contains(&format!(" {name} "))
}

pub fn plain(command: &str, shell: Shell, folder: &str) -> Plain {
    let all = pieces(command, shell).map(|(all, _)| all).ok();
    let reads = all
        .as_ref()
        .is_some_and(|all| all.iter().all(|p| reads(p, shell)));
    if reads {
        return Plain {
            reads,
            names: vec![],
        };
    }
    let mut names = vec![];
    let mut at = folder.replace('\\', "/");
    let mut add = |at: &str, name: &str| {
        let name = name.replace('\\', "/");
        let odd = name.is_empty() || name.starts_with('-') || name.contains(['*', '?', '\n']);
        if !odd && let Some(path) = join(at, &name) {
            names.push(path);
        }
    };
    match &all {
        Some(all) => {
            for p in all {
                let words: Vec<&str> = p.words.iter().map(|w| w.text.as_str()).collect();
                if ["cd", "set-location", "sl", "pushd"].contains(&words[0].to_lowercase().as_str())
                {
                    if let Some(to) = words
                        .get(1)
                        .and_then(|to| join(&at, &to.replace('\\', "/")))
                    {
                        at = to;
                    }
                    continue;
                }
                for f in &p.into {
                    add(&at, &f.text);
                }
                // `cat notes.txt` in front of a script says nothing about who changes that file.
                if !self::reads(p, shell) {
                    for w in &words[1..] {
                        add(&at, w.rsplit('=').next().unwrap_or(w));
                    }
                }
            }
        }
        // A part of it can't be read. A name that stands there is still a name.
        None => {
            let words = command.split(|c: char| c.is_whitespace() || "'\"`;|&<>(),".contains(c));
            words.for_each(|w| add(&at, w));
        }
    }
    names.sort();
    names.dedup();
    Plain { reads, names }
}

/// A name from the top. None: it's the top itself, or somewhere else. A whole path stays as it is.
fn join(at: &str, name: &str) -> Option<String> {
    let whole = name.starts_with('/') || name.as_bytes().get(1) == Some(&b':');
    let all = match whole || at.is_empty() {
        true => name.to_string(),
        false => format!("{at}/{name}"),
    };
    let mut parts: Vec<&str> = vec![];
    for p in all.split('/') {
        match p {
            "" | "." => {}
            ".." => drop(parts.pop()?),
            p => parts.push(p),
        }
    }
    let top = if name.starts_with('/') { "/" } else { "" };
    (!parts.is_empty()).then(|| format!("{top}{}", parts.join("/")))
}

fn reads(p: &Piece, shell: Shell) -> bool {
    let power = shell == Shell::PowerShell;
    if p.into.iter().any(|f| power || f.text != "/dev/null") {
        return false;
    }
    let Some((first, args)) = p.words.split_first() else {
        return true;
    };
    // A block or a part in brackets can be anything.
    if first.quoted && power && args.is_empty() {
        return true;
    }
    let args: Vec<&str> = args.iter().map(|a| a.text.as_str()).collect();
    if first.quoted || first.glob || power && args.iter().any(|a| a.contains(['{', '(', '$'])) {
        return false;
    }
    let name = first.text.to_lowercase();
    let name = name.trim_end_matches(".exe");
    let no = |bad: &[&str]| {
        !args.iter().any(|a| {
            bad.iter()
                .any(|b| a == b || a.starts_with(&format!("{b}=")))
        })
    };
    match name {
        _ if listed(VERSIONS, name) && matches!(args[..], ["--version" | "-v" | "-V"]) => true,
        "git" => git(&args),
        "rg" => no(&["--pre", "--hostname-bin"]),
        // Letters can stand together: `-uo out.txt`, `-uoout.txt`.
        "sort" if !power => !args
            .iter()
            .any(|a| short(a, &['o']) || a.starts_with("--o") || a.starts_with("--co")),
        "uniq" if !power => args.iter().filter(|a| !a.starts_with('-')).count() < 2,
        "file" if !power => !args
            .iter()
            .any(|a| short(a, &['C']) || a.starts_with("--co")),
        // With -R it writes a page in every folder.
        "tree" => !args
            .iter()
            .any(|a| short(a, &['o', 'R']) || a.starts_with("--o")),
        "find" if !power => {
            let does = [
                "-exec", "-execdir", "-ok", "-okdir", "-delete", "-fls", "-fprint", "-fprint0",
                "-fprintf",
            ];
            no(&does)
        }
        // Only `sed -n '10,20p' file`.
        "sed" if !power => {
            let lines = |s: &str| {
                s.strip_suffix('p')
                    .is_some_and(|s| !s.is_empty() && s.split(',').all(|n| n == "$" || digits(n)))
            };
            args.first() == Some(&"-n")
                && args.get(1).is_some_and(|s| lines(s))
                && !args[2..].iter().any(|a| a.starts_with('-'))
        }
        // A program of Windows with the name of something else in PowerShell, such as `sort.exe /o`.
        "sort" if first.text.contains('.') => false,
        _ => listed(BOTH, name) || listed(if power { POWER } else { BASH }, name),
    }
}

/// If one of these letters is in options that are written as one word.
fn short(arg: &str, letters: &[char]) -> bool {
    arg.starts_with('-') && !arg.starts_with("--") && arg.contains(letters)
}

fn digits(s: &str) -> bool {
    !s.is_empty() && s.bytes().all(|b| b.is_ascii_digit())
}

fn git(args: &[&str]) -> bool {
    let mut args = args;
    while let ["--no-pager" | "--no-optional-locks", rest @ ..] | ["-C", _, rest @ ..] = args {
        args = rest;
    }
    let Some((what, rest)) = args.split_first() else {
        return false;
    };
    // These write to a file, or start a program.
    let odd = |a: &&str| {
        a.starts_with("--ou") || a.starts_with("--ext") || a.starts_with("--textc") || *a == "-O"
    };
    if rest.iter().any(odd) {
        return false;
    }
    match *what {
        "branch" => rest
            .iter()
            .all(|a| ["-a", "-r", "-v", "-vv", "--list", "--all", "--show-current"].contains(a)),
        "remote" => matches!(rest, [] | ["-v"] | ["get-url", _]),
        "stash" => matches!(rest, ["list"] | ["show", ..]),
        "grep" => !rest
            .iter()
            .any(|a| a.starts_with("-O") || a.starts_with("--open")),
        "config" => matches!(rest, ["--get" | "--get-all" | "-l" | "--list", ..]),
        // It makes lines for a shell to run.
        "rev-parse" => !rest.iter().any(|a| a.starts_with("--parseopt")),
        what => listed(GIT, what),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_only_reads_and_what_does_not() {
        use Shell::{Bash, PowerShell};
        let yes = [
            (Bash, "ls -la src && cat src/a.ts | head -20"),
            (
                Bash,
                "cd web && grep -rn 'x y' . 2>/dev/null | sort | uniq -c",
            ),
            (
                Bash,
                "git status --short; git log -3 --oneline; git diff HEAD~1 -- src",
            ),
            (Bash, "git --no-pager -C web show HEAD"),
            (Bash, "find . -name '*.ts' -not -path './x/*'"),
            (Bash, "sed -n '10,40p' src/a.ts"),
            (Bash, "node --version"),
            (Bash, "git branch --show-current"),
            (
                PowerShell,
                "Get-ChildItem -Recurse src | Select-Object -First 5",
            ),
            (PowerShell, "Get-Content -Raw notes.txt 2>$null"),
        ];
        for (shell, c) in yes {
            assert!(plain(c, shell, "").reads, "{c}");
        }
        let no = [
            (Bash, "npm test"),
            (Bash, "cat a.txt > b.txt"),
            (Bash, "echo hi >> notes.txt"),
            (Bash, "ls; rm a.txt"),
            (Bash, "ls $(rm a.txt)"),
            (Bash, "ls `rm a.txt`"),
            (Bash, "cat <(rm a.txt)"),
            (Bash, "ls & rm a.txt"),
            (Bash, "find . -name '*.txt' -delete"),
            (Bash, "find . -exec rm {} +"),
            (Bash, "sort a.txt -o a.txt"),
            (Bash, "sort -oa.txt a.txt"),
            (Bash, "sort --output=a.txt a.txt"),
            (Bash, "uniq a.txt b.txt"),
            (Bash, "sed -i s/a/b/ a.txt"),
            (Bash, "sed -n 'w b.txt' a.txt"),
            (Bash, "sed -n 1p -i a.txt"),
            (Bash, "rg --pre ./x.sh a"),
            (Bash, "rg --pre=./x.sh a"),
            (Bash, "git diff --output=a.txt"),
            (Bash, "git log --output a.txt"),
            (Bash, "git checkout -- ."),
            (Bash, "git stash"),
            (Bash, "git branch -D old"),
            (Bash, "git -c core.pager=x log"),
            (Bash, "git grep -O./x.sh a"),
            (Bash, "FOO=1 ls"),
            (Bash, "./ls"),
            (Bash, "awk '{print > \"b.txt\"}' a.txt"),
            (Bash, "tee b.txt"),
            (Bash, "cat a.txt | python fix.py"),
            (Bash, "node -v x"),
            (PowerShell, "Get-Content a.txt | Set-Content b.txt"),
            (PowerShell, "Get-Content a.txt > b.txt"),
            (
                PowerShell,
                "Get-ChildItem | ForEach-Object { Remove-Item $_ }",
            ),
            (PowerShell, "Select-Object @{n='x';e={Remove-Item a}}"),
            (PowerShell, "Get-Content (Remove-Item a.txt)"),
            (PowerShell, "find a.txt"),
            (PowerShell, "sort.exe a.txt /o b.txt"),
        ];
        for (shell, c) in no {
            assert!(!plain(c, shell, "").reads, "{c}");
        }
    }

    #[test]
    fn the_files_that_a_command_names() {
        let names = |c: &str, folder: &str| plain(c, Shell::Bash, folder).names;
        assert_eq!(
            names("python fix.py notes.txt > out/log.txt", ""),
            ["fix.py", "notes.txt", "out/log.txt"]
        );
        assert_eq!(
            names("cd web && npx prettier --write src/a.ts", ""),
            ["web/prettier", "web/src/a.ts"]
        );
        assert_eq!(names("rm -rf ./build", "web"), ["web/build"]);
        assert_eq!(names("cat letter.txt | node fix.js", ""), ["fix.js"]);
        assert_eq!(names("sed -i s/a/b/ *.txt", ""), ["s/a/b"]);
        assert_eq!(names("mv ../x.txt y.txt", ""), ["y.txt"]);
        // It can't be read, and the name is there all the same.
        assert!(names("node fix.js \"$(cat list)\" notes.txt", "").contains(&"notes.txt".into()));
    }
}
