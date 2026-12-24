use super::*;
use Shell::{Bash as B, PowerShell as P};

/// A folder with a few things in it.
struct Pretend;

impl World for Pretend {
    fn folder(&self, path: &str) -> Option<bool> {
        assert!(
            !path.starts_with("//"),
            "it asked for {path} on the network"
        );
        match path.trim_end_matches('/') {
            "" | "." | "C:/work" | "raw" | "old" | "web" | "web/raw" | "dist" | "node_modules" => {
                Some(true)
            }
            "a" | "b" | "a.txt" | "raw/a.mov" | "web/a.txt" => Some(false),
            _ => None,
        }
    }
    fn env(&self, name: &str) -> Option<String> {
        let temp = if cfg!(windows) { "C:\\Temp" } else { "C:/Temp" };
        (name == "TEMP").then(|| temp.into())
    }
    fn top(&self, path: &str) -> Option<String> {
        assert!(
            !path.starts_with("//"),
            "it asked for {path} on the network"
        );
        Some("C:/work".into())
    }
}

/// What `find` asks, in short. What comes after the goal doesn't matter.
fn asks(r: &Rule, goal: usize) -> String {
    let two = |a: &Rule, b: &Rule, s: &str| format!("({}{s}{})", asks(a, goal), asks(b, goal));
    match r {
        Rule::And(a, b) if matches!(**b, Rule::Does(n, _) if n == goal) => asks(a, goal),
        Rule::And(a, b) => two(a, b, " & "),
        Rule::Or(a, b) => two(a, b, " | "),
        Rule::Not(a) => format!("!{}", asks(a, goal)),
        Rule::Name(n, ..) => n.clone(),
        Rule::Kind(k) => format!("<{k}>"),
        Rule::Does(..) => "does".into(),
        other => format!("{other:?}").to_lowercase(),
    }
}

/// `!`: it waits. `/r` isn't there when the command would refuse a folder. `?`: it can't be read.
fn seen(shell: Shell, command: &str) -> String {
    let g = gone(command, shell, "", &Pretend);
    let waits = |w: bool| if w { "!" } else { "" };
    let paths = g.paths.iter().map(|p| {
        let deep = if p.deep { " -r" } else { "" };
        format!("{}{deep}{}", p.path, waits(p.waits))
    });
    let finds = g.finds.iter().map(|f| {
        let not: String = f.not.iter().map(|n| format!(" not {n}")).collect();
        let asks = f.rule.as_ref().map(|(r, goal)| asks(r, *goal));
        let kind = f.kind.map(|k| format!(" {k}")).unwrap_or_default();
        let deep = if f.deep { " -r" } else { "" };
        let names = asks.unwrap_or_else(|| f.names.join(","));
        format!("find {}:{names}{kind}{not}{deep}{}", f.root, waits(f.waits))
    });
    let cleans = g
        .cleans
        .iter()
        .map(|c| format!("clean {}: {}{}", c.folder, c.args.join(" "), waits(c.waits)));
    let unread = g.unread.iter().map(|u| match &u.under {
        Some(u) => format!("? in {u}"),
        None => "?".into(),
    });
    let all = paths.chain(finds).chain(cleans).chain(unread);
    all.collect::<Vec<_>>().join("|")
}

fn check(rows: &[(Shell, &str, &str)]) {
    let wrong: Vec<String> = rows
        .iter()
        .filter_map(|(shell, command, is)| {
            let got = seen(*shell, command);
            (got != *is).then(|| format!("{shell:?}: {command}\n   is  {got}\n   not {is}"))
        })
        .collect();
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}

#[test]
fn what_a_command_clearly_deletes() {
    let written = if cfg!(windows) {
        "C:/films/a.mov"
    } else {
        "C:\\films\\a.mov"
    };
    let film = if cfg!(windows) {
        "c:/films/a.mov"
    } else {
        "/c/films/a.mov"
    };
    check(&[
        (B, "rm a.txt", "a.txt"),
        (B, "rm -rf old/ 'my film.mov'", "old/ -r|my film.mov -r"),
        (B, "cd web && rm -f a.txt; ls", "web/a.txt"),
        (B, "rm -- -x", "-x"),
        (B, "rm *.mov", "*.mov"),
        // A quoted star can be a literal filename on Unix, so it needs a question.
        (B, "rm \"*.mov\"", if cfg!(windows) { "" } else { "?" }),
        (B, "rm /c/films/a.mov", film),
        (B, "rm C:\\\\films\\\\a.mov", written),
        (B, "/usr/bin/rm a", "a"),
        (B, "rmdir empty", ""),
        (B, "echo rm a.txt", ""),
        (B, "grep -rn 'rm -rf' src", ""),
        (B, "git commit -m 'rm old files'", ""),
        (B, "git clean -xdf", "clean : -xdf"),
        (B, "cd web && git clean -fdx", "clean web: -fdx"),
        (B, "git clean -nxd", ""),
        (B, "git clean -fdi", ""),
        (P, "git clean -f -d -- old", "clean : -f -d -- old"),
        (B, "git -C web clean -xdf", "clean web: -xdf"),
        (B, "git rm -rf old", "old -r"),
        (B, "git rm --cached a", ""),
        // Without it Git says no to a folder with work in it.
        (B, "git worktree remove old", ""),
        (B, "git worktree remove --force old", "old -r"),
        (B, "git worktree remove -f old", "old -r"),
        (P, "git worktree remove old -ff", "old -r"),
        (B, "git -C web worktree remove --force raw", "web/raw -r"),
        (B, "cd web && git worktree remove -f -- raw", "web/raw -r"),
        (
            B,
            "git worktree remove --force ../a/../raw; git worktree prune",
            "../raw -r",
        ),
        // Git also takes the end of a path, and then nobody knows here which folder that is.
        (B, "git worktree remove --force blue", "?"),
        (B, "git worktree remove --force \"$X\"", "?"),
        (
            B,
            "git worktree add blue && git worktree remove -f blue",
            "blue -r!",
        ),
        (B, "git worktree list", ""),
        (B, "git worktree prune -f", ""),
        (B, "cmd /c \"del a.txt & rd /s /q old\"", "a.txt|old -r"),
        (B, "cmd //c \"del a.txt\"", "a.txt"),
        (B, "cmd /c \"del %X%\"", "?"),
        (B, "cmd /c \"rd old\"", ""),
        (P, "cmd /c rd /s /q old", "old -r"),
        (B, "cd //pc/films && rm a.mov", "//pc/films/a.mov"),
        (B, "[ -f //pc/a ] && rm //pc/a", "//pc/a!"),
        (P, "if (Test-Path \\\\pc\\a) { ri \\\\pc\\a }", "//pc/a!"),
        (
            P,
            "cd \\\\pc\\films; gci -Recurse *.mov | ri",
            "find //pc/films:*.mov",
        ),
        (P, "cmd /c del \\\\pc\\films", "//pc/films"),
        (
            B,
            "cd //pc/a && cd \"$(git rev-parse --show-toplevel)\" && rm x",
            "?",
        ),
        (P, "cmd /c \"del old\"", "old/*"),
        (P, "cmd /c \"if exist a del /q a\"", "a"),
        (P, "cmd /c \"npm test && del a\"", "a"),
        // The short name of `a.logs` ends with `.log`, and these find it by that too.
        (P, "cmd /c \"del /s /q *.log\"", "find :*.log,*.log?* f"),
        (P, "cmd /c \"del %TEMP%\\x.txt\"", "C:/Temp/x.txt"),
        (B, "bash -c 'rm a && rm b'", "a|b"),
        (B, "bash -c \"cd web; rm a.txt\"", "web/a.txt"),
        (B, "powershell -Command \"Remove-Item a, b\"", "a|b"),
        (P, "Remove-Item a.txt", "a.txt"),
        (P, "rm -rf node_modules", "node_modules -r"),
        (P, "rm -r -fo old", "old -r"),
        (P, "remove-item -Recurse -Force .\\old\\", "old/ -r"),
        (P, "Remove-Item -LiteralPath 'my film.mov'", "my film.mov"),
        (P, "ri a, \"b c\", d -Force", "a|b c|d"),
        (P, "del \"*.mov\"", "*.mov"),
        (P, "rd old -ErrorAction SilentlyContinue", "old"),
        (P, "Remove-Item old -WhatIf", ""),
        (P, "Remove-Item * -Include *.log", "*.log"),
        (P, "Get-ChildItem *.mov | Remove-Item", "*.mov"),
        (
            P,
            "Get-ChildItem old -Filter *.log | Remove-Item -Force",
            "old/*.log|old/*.log?*",
        ),
        (P, "npm test; Remove-Item a.txt; npm run build", "a.txt"),
        (P, "Set-Location web; Remove-Item a.txt", "web/a.txt"),
        (P, "Write-Output 'Remove-Item a'", ""),
        (P, "Get-ChildItem", ""),
        (P, "[IO.File]::Delete('a.txt')", "a.txt"),
        (P, "[IO.Directory]::Delete('old', $true)", "old -r"),
    ]);
    let one = gone("rm a.txt", P, "web\\src", &Pretend);
    assert_eq!(one.paths[0].path, "web/src/a.txt");
}

/// In a Unix shell on Mac and Linux a `\` is a letter in a name. Windows and PowerShell take it for a `/`.
#[test]
fn a_backslash_in_a_name() {
    let bash = if cfg!(windows) {
        "web/a.txt"
    } else {
        "web\\a.txt"
    };
    check(&[
        (B, "rm 'web\\a.txt'", bash),
        (B, "rm web\\\\a.txt", bash),
        (P, "Remove-Item web\\a.txt", "web/a.txt"),
    ]);
}

/// Each part is judged by itself, so what is around a delete doesn't hide it.
#[test]
fn a_delete_in_a_longer_command() {
    check(&[
        (B, "rm -f raw/a.mov; echo \"$?\"", "raw/a.mov"),
        (B, "rm raw/a.mov && echo \"done at $(date)\"", "raw/a.mov"),
        (B, "if [ -f raw/a.mov ]; then rm raw/a.mov; fi", "raw/a.mov"),
        (B, "[[ -f raw/a.mov ]] && rm raw/a.mov", "raw/a.mov"),
        (B, "test -d old && rm -rf old", "old -r"),
        (B, "for f in raw/a.mov b; do rm \"$f\"; done", "raw/a.mov|b"),
        (B, "for f in raw/*.mov; do rm \"$f\"; done", "raw/*.mov"),
        (
            B,
            "for i in 1 2; do rm raw/$i.mov; done",
            "raw/1.mov|raw/2.mov",
        ),
        (B, "for i in {1..3}; do rm c$i; done", "c1|c2|c3"),
        (B, "FOO=1 rm raw/a.mov", "raw/a.mov"),
        (B, "time rm raw/a.mov", "raw/a.mov"),
        (B, "(cd raw && rm a.mov); rm b", "raw/a.mov|b"),
        (B, "rm raw/a.mov & wait", "raw/a.mov"),
        (B, "rm raw/één.mov", "raw/één.mov"),
        (B, "rm raw/b\\ c.mov", "raw/b c.mov"),
        (B, "cd nowhere; rm raw/a.mov", "raw/a.mov"),
        (B, "cd nowhere && rm raw/a.mov", ""),
        (B, "cd raw || exit 1; rm a.mov", "raw/a.mov"),
        (B, "cd web/../raw; rm a.mov", "raw/a.mov"),
        (B, "mkdir -p new && cd new && rm -rf x", "new/x -r"),
        (
            B,
            "D=raw; rm -rf \"$D/a.mov\" $D/b",
            "raw/a.mov -r|raw/b -r",
        ),
        (B, "export D=raw\nrm ${D}/a.mov", "raw/a.mov"),
        (B, "RM='rm -rf'; $RM old", "old -r"),
        (B, "rm -rf {old,web/raw}", "old -r|web/raw -r"),
        (B, "rm [ab].txt", "[ab].txt|a.txt|b.txt"),
        (B, "rm ~/x", "~/x"),
        (B, "rm $HOME/x \"$PWD/a\"", "~/x|a"),
        (B, "cd web && rm \"$PWD/a.txt\"", "web/a.txt"),
        (
            B,
            "cd \"$(git rev-parse --show-toplevel)\" && rm -rf dist",
            "C:/work/dist -r",
        ),
        (B, "rm a 2>/dev/null || true", "a"),
        (B, "rm a > log.txt 2>&1", "a"),
        (B, "# clean up\nrm a # the old one\nls", "a"),
        (B, "rm \\\n  a \\\n  b", "a|b"),
        (
            B,
            "cat > x.py <<'EOF'\nprint(\"it's\")\nrm b\nEOF\nrm a",
            "a",
        ),
        (B, "bash <<EOF\nrm a\nEOF", "a"),
        (B, "f() { rm \"$1\"; }; f a; f b", "a|b"),
        (B, "echo \"$(rm a)\"", "a"),
        (B, "sudo env X=1 nice -n 5 rm a", "a"),
        (B, "npx rimraf dist", "dist -r"),
        (B, "{ rm a; } > log", "a"),
        (B, "trap 'rm -rf old' EXIT; npm test", "old -r"),
        (B, "echo a b | xargs rm", "a|b"),
        (B, "ls *.log | xargs -I {} rm {}", "*.log"),
        (B, "find . -name '*.log' -delete", "find .:*.log"),
        (B, "find . -name '*.log' -exec rm -f {} +", "find .:*.log"),
        (
            B,
            "find old -type f \\( -name a -o -name b \\) -exec rm {} \\;",
            "find old:(<f> & (a | b))",
        ),
        (
            B,
            "find . -name node_modules -type d -prune -exec rm -rf {} +",
            "find .:((node_modules & <d>) & prune) -r",
        ),
        (
            B,
            "find . -name '*.log' -not -path './web/*' -print0 | xargs -0 rm",
            "find .:(*.log & !./web/*)",
        ),
        (
            B,
            "find old -type f | while read -r f; do rm \"$f\"; done",
            "find old:<f>",
        ),
        (B, "find . -name '*.log'", ""),
        (B, "if npm test; then rm a; fi", "a!"),
        (B, "npm test && rm -r old && npm run build", "old -r"),
        (B, "npm test || rm a", "a!"),
        (B, "[ \"$CLEAN\" = 1 ] && rm -rf raw", "raw -r!"),
        (B, "grep -q x b && rm a", "a!"),
        (B, "npm run raw; rm -rf raw", "raw -r"),
        (B, "npm run x -- raw/a.mov; rm -rf raw", "raw -r!"),
        (B, "npm test; rm a", "a"),
        (B, "set -e\nnpm test\nrm a", "a"),
        (B, "set -e\nrm a\nrm b", "a|b"),
        (B, "npm test || exit 1\nrm a", "a"),
        (B, "if [ -f nothing ]; then rm a; else rm b; fi", "b"),
        (B, "if ! [ -f a ]; then rm a; fi", ""),
        (
            B,
            "for f in a b; do [ $f = a ] && continue; rm $f; done",
            "b",
        ),
        (
            B,
            "for f in a b; do rm $f; break; done; rm old/x",
            "a|old/x",
        ),
        (B, "for f in a b; do rm $f; exit; done; rm old/x", "a"),
        (B, "npm test && { rm a; exit; }; rm b", "a|b"),
        (
            B,
            "for f in a b; do grep -q x $f && continue; rm $f; done; rm old/x",
            "a!|b!|old/x",
        ),
        // Something before it still needs the file.
        (B, "ffmpeg -i raw/a.mov a.mp4; rm raw/a.mov", "raw/a.mov!"),
        (B, "zip -r raw.zip raw; rm -rf raw", "raw -r!"),
        (B, "tar czf all.tgz .; rm raw/a.mov", "raw/a.mov!"),
        (B, "ls raw; rm raw/a.mov", "raw/a.mov"),
        (B, "mv a c; rm c", "a -r!|c"),
        (
            P,
            "if (Test-Path old) { Remove-Item -Recurse old }",
            "old -r",
        ),
        (P, "if (-not (Test-Path nothing)) { ri a }", "a"),
        (P, "if (!(Test-Path a)) { ri a } else { ri b }", "b"),
        (P, "foreach ($f in 'a', 'b') { Remove-Item $f }", "a|b"),
        (
            P,
            "Get-ChildItem old -Recurse -File | ForEach-Object { Remove-Item $_.FullName }",
            "find old: f",
        ),
        (P, "$d = 'old'\nRemove-Item \"$d\\x\" -Force", "old/x"),
        (P, "$d = Join-Path $PWD 'old'; ri -r $d", "old -r"),
        (P, "ri $env:TEMP\\x.log", "C:/Temp/x.log"),
        (
            P,
            "try { ri a } catch { Write-Host $_ } finally { ri b }",
            "a|b",
        ),
        (
            P,
            "ri a; Write-Output \"$LASTEXITCODE at $(Get-Date)\"",
            "a",
        ),
        (
            P,
            "Get-ChildItem -Recurse *.log | Remove-Item",
            "find :*.log",
        ),
        (P, "@('a','b') | ForEach-Object { ri $_ }", "a|b"),
        (P, "& { ri a }", "a"),
        (P, "ri één.mov", "één.mov"),
        (P, "ri a ; if ($?) { ri b }", "a|b!"),
    ]);
    if cfg!(windows) {
        check(&[
            (B, "rm -rf /tmp/x", "C:/Temp/x -r"),
            (B, "rm $TEMP/x", "C:/Temp/x"),
        ]);
    }
}

/// These make a file for themselves, so nothing was there before.
#[test]
fn what_it_made_itself_is_no_loss() {
    check(&[
        (B, "T=$(mktemp -d); npm test > $T/log; rm -rf \"$T\"", ""),
        (B, "T=$(mktemp); trap 'rm -f \"$T\"' EXIT; npm test", ""),
        (B, "cp a /tmp/x.$$ && rm /tmp/x.$$", ""),
        (P, "$t = New-TemporaryFile; npm test; Remove-Item $t", ""),
    ]);
}

/// Work that only has to do with the word.
#[test]
fn what_deletes_nothing() {
    check(&[
        (B, "cat > clean.sh <<'END'\n#!/bin/sh\nrm -rf raw\nEND", ""),
        (
            B,
            "T=$(mktemp -d); npm pack --dest \"$T\"; rm -rf \"$T\"",
            "",
        ),
        (
            B,
            "trap 'rm -f \"$T\"' EXIT; T=$(mktemp); npm test > \"$T\"",
            "",
        ),
        (B, "find . -name '*.ts' | xargs grep -l 'rm '", ""),
        (B, "git ls-files | xargs sed -i 's/rm/del/'", ""),
        (B, "ollama rm mistral", ""),
        (B, "docker exec web rm a", ""),
        (B, "which rm a", ""),
        (P, "Get-Command rm", ""),
        (P, "powershell -NoProfile -File build.ps1", ""),
    ]);
}

/// What nobody knows can be anywhere, or surely in the folder where the command is. And what this second made is new.
#[test]
fn where_an_unknown_name_can_be() {
    check(&[
        (B, "O=\"${OUT:-dist}\"; rm -rf \"$O\"", "dist -r|? in ."),
        (
            B,
            "O=\"${OUT:-dist}\"; cd web; rm -rf \"$O\"",
            "web/dist -r|? in web",
        ),
        (
            B,
            "O=\"${OUT:-/x}\"; rm -rf \"$O/a\"",
            if cfg!(windows) {
                "x:/a -r|? in ."
            } else {
                "/x/a -r|? in ."
            },
        ),
        (B, "rm -rf \"${TEMP:-dist}/a\"", "C:/Temp/a -r"),
        (B, "f=$(ls | head -1); rm \"$f\"", "? in ."),
        (B, "f=$(ls | head -1); rm \"../$f\"", "? in ../"),
        (B, "f=$(ls ../x | head -1); rm \"$f\"", "?"),
        (B, "f=$(grep x list); rm \"$f\"", "?"),
        (B, "f=$(grep -l x *.txt); rm \"$f\"", "? in ."),
        (B, "F=(a b); rm \"${F[@]}\"", "a|b"),
        (B, "F=(); rm \"${F[@]}\"", ""),
        (B, "D=out-$(date +%s); mkdir $D; rm -rf $D", ""),
        (B, "D=out-$(date +%F); mkdir $D; rm -rf $D", "?"),
        (B, "D=$(date -r a +%s); rm -rf $D", "?"),
        (P, "gci raw *.mov | % { ri $_ }", "raw/*.mov|raw/*.mov?*"),
        (P, "gci raw, *.mov | ri", "raw/*|*.mov"),
        (P, "gci -Path raw *.mov | ri", "raw/*.mov|raw/*.mov?*"),
        (P, "gci *.mov -Path raw | ri", "raw/*.mov|raw/*.mov?*"),
        (
            P,
            "gci -Path raw, old -Filter *.mov | ri",
            "raw/*.mov|raw/*.mov?*|old/*.mov|old/*.mov?*",
        ),
        (P, "gci raw a* b* | ri", "? in raw"),
        (P, "gci raw *.mov -Recurse | ri", "find raw:*.mov,*.mov?*"),
    ]);
}

/// These say what they delete in a way that is easy to miss.
#[test]
fn a_delete_in_a_text_or_behind_another_program() {
    check(&[
        (B, "cmd //c rd //s //q raw", "raw -r"),
        (B, "cmd //c\"del a\"", "a"),
        (P, "cmd /q/c \"del a\"", "a"),
        (P, "cmd /d /e:on/cdel a", "a"),
        (P, "cmd /r del a", "a"),
        (P, "cmd /q/v:on /c del a", "a"),
        // A `^` in front of a letter says nothing, and between quotes it's a part of the name.
        (P, "cmd /c \"r^d /s /q raw\"", "raw -r"),
        (P, "cmd /c 'd^el a'", "a"),
        (P, "cmd /c 'del \"a^b\"'", "?"),
        (P, "cmd /c 'echo a ^& del b'", "b"),
        (P, "saps cmd '/c','del b.txt'", "? in ."),
        (P, "saps code", ""),
        (B, "cmd //c \"if exist a (del a) else (del b)\"", "a!|b!"),
        (B, "echo del a | cmd", "? in ."),
        (B, "echo 'rm a' | bash", "a"),
        (B, "bash -ce 'rm a'", "a"),
        (B, "bash -o pipefail -c 'rm a'", "a"),
        (B, "bash -c 'rm \"$2\"' _ x a", "a"),
        (B, "cd web; bash -c \"rm $PWD/a.txt\"", "web/a.txt"),
        (B, "curl -s x | sh", ""),
        (B, "sed s/x/rm/ a | sh", "? in ."),
        (B, "printf '%s\\n' a b | xargs -n1 rm", "a|b"),
        (B, "echo a | xargs -I{} rm old/{}", "old/a"),
        (B, "cat list | xargs -I{} rm old/{}", "? in old/"),
        (B, "ls | xargs -I{} sh -c 'rm {}'", "? in ."),
        (B, "git ls-files -o | xargs rm", "? in ."),
        (B, "cat list | xargs rm", "?"),
        (B, "timeout -s KILL 5 rm a", "a"),
        (B, "sudo -u x rm a", "a"),
        (B, "env -S 'rm a'", "? in ."),
        (B, "env -S 'rm /x/a'", "?"),
        (B, "npx shx rm -rf dist", "dist -r"),
        (B, "npx rimraf@5 dist", "dist -r"),
        (B, "npx -p rimraf rimraf dist", "dist -r"),
        (B, "strace rm a", "? in ."),
        (B, "wsl rm a", "? in ."),
        (B, "`which rm` a", "?"),
        (B, "x=$(npm test) || rm a", "a!"),
        (B, "(grep -q x b && exit 1; true) || rm a", "a!"),
        (B, "f() { grep -q x b && return 1; true; }; f || rm a", "a!"),
        (B, "shopt -q globstar || rm a", "a!"),
        (B, "set -e; cd nowhere; rm a", ""),
        (B, "set -e; cd nowhere || true; rm a", "a"),
        (B, "rm -rf \"$PWD\"", "* -r"),
        (B, "rm -rf . .. old/..", ""),
        (B, "rm -rf raw; cd raw; rm a", "raw -r|?"),
        (B, "rm a; [ -f a ] || rm b", "a|b!"),
        (B, "IFS=,; x=a,b; rm $x", "?"),
        (B, "shopt -s extglob\nrm raw/!(a)", "? in raw/"),
        (B, "find -L old -name a -delete", "?"),
        (B, "robocopy a raw //MIR", "? in raw"),
        (P, "robocopy a raw /MIR", "? in raw"),
        (P, "robocopy a raw /E", ""),
        (B, "rsync -a --delete a/ raw/", "? in raw/"),
        (B, "rsync -a --delete a/ host:raw/", ""),
        (P, "powershell \"Remove-Item a\"", "a"),
        (
            P,
            "powershell -NoP -ExecutionPolicy Bypass -Command \"ri a\"",
            "a",
        ),
        (P, "powershell -enc cgBtAA==", "? in ."),
        (P, "Get-Item a | % Delete", "?"),
        (P, "Start-Process cmd -ArgumentList '/c del a'", "? in ."),
    ]);
}

#[test]
fn a_delete_that_cant_be_read() {
    check(&[
        (B, "rm \"$DIR/a\"", "?"),
        (B, "rm raw/$NAME.mov", "? in raw/"),
        (B, "rm $(ls)", "? in ."),
        (B, "cd - && rm a", "?"),
        (B, "popd; rm a", "?"),
        (B, "cd \"$DIR\"; rm a", "?"),
        (B, "cd \"$DIR\"; rm /xx/a", "/xx/a"),
        (B, "npm test && cd web; rm a", "?"),
        (B, "ls | xargs rm", "? in ."),
        (B, "cat list.txt | while read -r f; do rm \"$f\"; done", "?"),
        (B, "find . -mtime +7 -delete", "find .:maybe!"),
        (B, "find old -mtime +7 -what -delete", "? in old"),
        (
            B,
            "find . -name a -exec sh -c 'rm \"$1\"' _ {} \\;",
            "find .:a",
        ),
        (B, "for f in $(cat list); do rm $f; done", "?"),
        (B, "for f in $(cat list); do rm b; done", "b!"),
        (B, "rm 'a", "? in ."),
        (B, "if true; then rm a", "? in ."),
        (P, "Remove-Item $x", "?"),
        (P, "Remove-Item * -Exclude keep.txt", "? in ."),
        (
            P,
            "Get-ChildItem | Where-Object { $_.Length -gt 1 } | Remove-Item",
            "? in .",
        ),
        (P, "(Get-Item a).Delete()", "?"),
        // They don't delete, so they aren't held either.
        (B, "echo \"$(cat a)\" | sort", ""),
        (B, "awk '{print $1}' a | head -n 3 && npm run build", ""),
        (B, "for (( i=0; i<3; i++ )); do echo $i; done", ""),
        (B, "npm run \"$X\" && node -e 'console.log(`${1}`)'", ""),
        (
            P,
            "$a = @{ x = 1 }; $a.x; Get-Content a | Select-String b",
            "",
        ),
    ]);
}

/// Anything an agent writes comes in here, so nothing may make it crash or go on forever.
#[test]
fn no_command_breaks_the_reader() {
    let bits = [
        "rm ",
        "a",
        "'",
        "\"",
        "$(",
        ")",
        "`",
        "{",
        "}",
        "if ",
        "; then ",
        "fi",
        "for x in ",
        "; do ",
        "done",
        "<<E\n",
        "\n",
        "|",
        "&",
        "&&",
        ";",
        "(",
        "$x",
        "\\",
        "é",
        "[",
        "]",
        "case x in ",
        "esac",
        "@(",
        "@'",
        "${",
        "#",
        ">",
        "<",
        "*",
        "..",
        "while ",
        "cd ",
        "!",
        "=",
        "cmd /c ",
        "bash -c ",
        "find . -exec ",
        "xargs ",
        "{1..9}",
        "-",
        "$",
    ];
    let mut n = 7_u64;
    for _ in 0..40_000 {
        let mut command = String::new();
        for _ in 0..(n >> 5) % 14 + 1 {
            n = n
                .wrapping_mul(6364136223846793005)
                .wrapping_add(1442695040888963407);
            command += bits[(n >> 33) as usize % bits.len()];
        }
        for shell in [B, P] {
            gone(&command, shell, "", &Pretend);
        }
    }
    let deep = format!("{}rm a{}", "(".repeat(5000), ")".repeat(5000));
    gone(&deep, B, "", &Pretend);
    gone(&"$(".repeat(5000), B, "", &Pretend);
    gone(&"if a; then ".repeat(5000), B, "", &Pretend);
    gone(&"{".repeat(5000), P, "", &Pretend);
    gone(&"{a,b}".repeat(50), B, "", &Pretend);
    let loops = "for a in 1 2 3 4 5 6 7 8 9; do ".repeat(9) + "rm x$a" + &"; done".repeat(9);
    gone(&loops, B, "", &Pretend);
}

/// Between quotes `~` is a letter to Bash. To PowerShell it's the home folder in both ways, but not
/// behind `./`.
#[test]
fn a_home_folder_or_only_a_name() {
    check(&[
        (B, "rm -rf ~/old", "~/old -r"),
        (B, "rm -rf ~", "~ -r"),
        (B, "rm -rf \"$HOME/old\"", "~/old -r"),
        (B, "D=~/old; rm -rf \"$D\"", "~/old -r"),
        (B, "rm -rf \"~/old\"", "./~/old -r"),
        (B, "rm -rf '~/old'", "./~/old -r"),
        (B, "rm -rf \\~/old", "./~/old -r"),
        (B, "rm -rf ./~/old", "./~/old -r"),
        (B, "rm -rf \"~\"", "./~ -r"),
        (B, "D=\"~/old\"; rm -rf \"$D\"", "./~/old -r"),
        (B, "cd web && rm -rf \"~/old\"", "web/~/old -r"),
        (B, "cd web && rm './~a.txt'", "web/~a.txt"),
        (B, "rm -rf \"~/../old\"", "./~/../old -r"),
        (
            B,
            "find '~/old' -name '*.log' -delete",
            "find ./~/old:*.log",
        ),
        (B, "rm -rf ~name/old", "?"),
        (P, "Remove-Item ~/old -Recurse", "~/old -r"),
        (P, "Remove-Item \"~/old\" -Recurse", "~/old -r"),
        (P, "Remove-Item -LiteralPath '~/old' -Recurse", "~/old -r"),
        (P, "Remove-Item ./~/old -Recurse", "./~/old -r"),
    ]);
    // Read again by another shell. The first one can have made the `~` of `$HOME`, so there it's always the home folder.
    check(&[
        (B, "bash -c \"rm -rf '$HOME/old'\"", "~/old -r"),
        (B, "bash -c \"rm -rf \\\"$HOME/old\\\"\"", "~/old -r"),
        (B, "trap \"rm -rf '$HOME/old'\" EXIT", "~/old -r"),
        (B, "D=~/old; eval \"rm -rf \\\"$D\\\"\"", "~/old -r"),
        (B, "D='~/old'; eval \"rm -rf $D\"", "~/old -r"),
        (B, "D='~/old'; bash -c \"rm -rf $D\"", "~/old -r"),
        (B, "eval rm -rf '~/old'", "~/old -r"),
        (
            B,
            "echo ~/old | xargs -I{} sh -c 'rm -rf \"{}\"'",
            "~/old -r",
        ),
        (
            B,
            "powershell -Command Remove-Item -Recurse '~/old'",
            "~/old -r",
        ),
        (P, "cmd /c \"rd /s /q $HOME\\old\"", "~/old -r"),
        (P, "bash -c \"rm -rf '$HOME/old'\"", "~/old -r"),
        (P, "iex \"Remove-Item -Recurse '$HOME/old'\"", "~/old -r"),
        (B, "eval 'true'; rm -rf '~/old'", "./~/old -r"),
        (B, "bash -c 'rm -rf ../~old'", "../~old -r"),
        (B, "bash -c 'rm ./~a.txt'", "./~a.txt"),
        (B, "bash -c 'rm -rf \"$1\"' _ '~/old'", "./~/old -r"),
    ]);
}
