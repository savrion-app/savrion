//! Which files on the disk a delete in a command is about, as the command itself will find them. For `task/rescue.rs`.

use super::gone::finds::{Came, File, Rule};
use super::gone::{Del, Find};
use super::names::like;
use std::fs;
use std::path::{Path, PathBuf};

fn is_folder(path: &Path) -> bool {
    fs::symlink_metadata(path).is_ok_and(|m| m.is_dir())
}

fn name(path: &Path) -> String {
    let name = path.file_name().unwrap_or_default();
    name.to_string_lossy().into_owned()
}

/// A link with a `/` behind it, for PowerShell. Whether that means the link or what is in the folder behind it differs per
/// version.
pub fn unclear(top: &Path, d: &Del) -> bool {
    let link = |p: &PathBuf| fs::symlink_metadata(p).is_ok_and(|m| m.is_symlink());
    d.loose
        && d.path.ends_with('/')
        && git::matching(top, d.path.trim_end_matches('/'), true)
            .iter()
            .any(link)
}

pub fn deleted(top: &Path, d: &Del) -> Vec<PathBuf> {
    let last = d.path.trim_end_matches('/').rsplit('/').next();
    let last = last.unwrap_or_default();
    // A folder without `-r` stays, and `rm` never takes these two.
    if !d.deep && d.path.ends_with('/') || !d.loose && [".", ".."].contains(&last) {
        return vec![];
    }
    let mut all = match !d.loose && d.path.contains(['*', '?']) {
        true => filled(top, d),
        false => git::matching(top, &d.path, d.loose),
    };
    if !d.deep {
        all.retain(|p| !is_folder(p));
    }
    all
}

/// The names that Bash puts in the place of a pattern. It knows the difference between `*.mov` and a file `A.MOV`.
fn filled(top: &Path, d: &Del) -> Vec<PathBuf> {
    let parts: Vec<&str> = d.path.trim_end_matches('/').split('/').collect();
    let star = |p: &&str| p.contains(['*', '?']);
    let n = parts.iter().position(star).unwrap_or(0);
    let begin = match parts[..n].join("/") {
        b if b.is_empty() && n > 0 => "/".into(),
        b if b.is_empty() => ".".into(),
        b if b.ends_with(':') => b + "/",
        b => b,
    };
    let mut all = git::matching(top, &begin, true);
    let folders = d.path.ends_with('/');
    for (i, part) in parts.iter().enumerate().skip(n) {
        let more = folders || i + 1 < parts.len();
        let mut next = vec![];
        for dir in &all {
            if *part == "**" && d.globs.deep {
                next.push(dir.clone());
                under(dir, d, more, &mut next);
            } else if star(part) {
                let dots = d.globs.dots || part.starts_with('.');
                let fits =
                    |p: &PathBuf| (!more || p.is_dir()) && like(part, &name(p), !d.globs.any_case);
                next.extend(names_in(dir, dots).filter(fits));
            } else if fs::symlink_metadata(dir.join(part)).is_ok() {
                next.push(dir.join(part));
            }
        }
        all = next;
    }
    all.sort();
    all.dedup();
    if !folders {
        return all;
    }
    // `rm -rf link/` empties what is behind the link.
    let link = |p: &PathBuf| fs::symlink_metadata(p).is_ok_and(|m| m.is_symlink());
    let (links, mut all): (Vec<_>, Vec<_>) = all.into_iter().partition(link);
    all.extend(links.iter().flat_map(|l| names_in(l, true)));
    all
}

fn names_in(dir: &Path, dots: bool) -> impl Iterator<Item = PathBuf> {
    let all = fs::read_dir(dir).into_iter().flatten().flatten();
    all.map(|e| e.path())
        .filter(move |p| dots || !name(p).starts_with('.'))
}

/// `**`: all that is in there, but not what is behind a link. `folders`: only those.
fn under(dir: &Path, d: &Del, folders: bool, all: &mut Vec<PathBuf>) {
    for p in names_in(dir, d.globs.dots) {
        if !folders || p.is_dir() {
            all.push(p.clone());
        }
        if is_folder(&p) {
            under(&p, d, folders, all);
        }
    }
}

/// Links aren't followed, as `find` has it. Only its root can be one, and PowerShell does follow them with `-Include`.
pub fn find(top: &Path, f: &Find) -> Vec<PathBuf> {
    let root = if f.root.is_empty() { "." } else { &f.root };
    let shown = if f.shown.is_empty() { root } else { &f.shown };
    let begin = git::matching(top, root, true);
    // All of it.
    let every = match &f.rule {
        Some((rule, goal)) => matches!(rule, Rule::Does(n, _) if n == goal),
        None => f.names.is_empty() && f.not.is_empty() && f.kind.is_none(),
    };
    let links = || begin.iter().any(|p| !is_folder(p));
    if every && f.min == 0 && f.max == usize::MAX && !(f.through && links()) {
        return begin;
    }
    let (mut all, mut seen) = (vec![], vec![]);
    let first = begin.into_iter().map(|p| (p, String::new(), 0));
    let mut left: Vec<(PathBuf, String, usize)> = first.collect();
    while let Some((path, rel, deep)) = left.pop() {
        let Ok(is) = fs::symlink_metadata(&path) else {
            continue;
        };
        let folder = is.is_dir() || (deep == 0 && f.through || f.follows) && path.is_dir();
        let (mut hit, mut prune) = (deep >= f.min, false);
        if let Some((rule, goal)) = f.rule.as_ref().filter(|_| hit) {
            let short = shown.trim_end_matches('/');
            let (own, full) = match rel.is_empty() {
                true => (short.rsplit('/').next().unwrap_or("/").into(), shown.into()),
                false => (name(&path), format!("{short}/{rel}")),
            };
            let empty = || match folder {
                true => fs::read_dir(&path).is_ok_and(|mut d| d.next().is_none()),
                false => is.len() == 0,
            };
            let file = File {
                name: &own,
                path: &full,
                kind: match (folder, is.is_symlink()) {
                    (true, _) => 'd',
                    (_, true) => 'l',
                    _ => 'f',
                },
                empty: &empty,
            };
            let mut came = Came::default();
            rule.ask(&file, *goal, &mut came);
            (hit, prune) = (came.hit, came.prune);
        } else if hit && f.rule.is_none() {
            let own = name(&path);
            let out = f.not.iter().any(|n| {
                like(n, &format!("./{rel}"), f.exact) || like(n, &format!("{root}/{rel}"), f.exact)
            });
            hit = !out
                && f.kind.is_none_or(|k| (k == 'd') == folder)
                && (f.names.is_empty() || f.names.iter().any(|n| like(n, &own, f.exact)));
        }
        // The folder behind a link isn't taken itself, only what is in it.
        let behind = folder && !is.is_dir();
        if hit && (f.deep || !folder) && !behind {
            all.push(path);
            continue;
        }
        // A link can lead back to a folder that it's in.
        if behind && let Ok(real) = path.canonicalize() {
            if seen.contains(&real) {
                continue;
            }
            seen.push(real);
        }
        if folder && deep < f.max && !prune {
            for e in fs::read_dir(&path).into_iter().flatten().flatten() {
                let name = e.file_name().to_string_lossy().into_owned();
                let rel = match rel.is_empty() {
                    true => name,
                    false => format!("{rel}/{name}"),
                };
                left.push((e.path(), rel, deep + 1));
            }
        }
    }
    all
}

#[cfg(test)]
mod tests {
    use super::*;

    fn folder() -> tempfile::TempDir {
        let tmp = tempfile::tempdir().unwrap();
        for f in [
            "a.mov",
            "B.MOV",
            ".c.mov",
            "raw/d.mov",
            "raw/in/e.mov",
            "raw/in/f.txt",
        ] {
            let at = tmp.path().join(f);
            fs::create_dir_all(at.parent().unwrap()).unwrap();
            fs::write(at, "x").unwrap();
        }
        tmp
    }

    fn short(top: &Path, all: Vec<PathBuf>) -> String {
        let rel = |p: PathBuf| {
            p.strip_prefix(top)
                .unwrap()
                .to_string_lossy()
                .replace('\\', "/")
        };
        let mut all: Vec<String> = all.into_iter().map(rel).collect();
        all.sort();
        all.join(" ")
    }

    #[test]
    fn the_files_that_a_delete_is_about() {
        let tmp = folder();
        let top = tmp.path();
        let is = |path: &str, deep, loose| {
            let d = Del {
                path: path.into(),
                deep,
                loose,
                waits: false,
                ..Del::default()
            };
            short(top, deleted(top, &d))
        };
        assert_eq!(is("a.mov", false, false), "a.mov");
        // Without -r the command refuses a folder, so it stays.
        assert_eq!(is("raw", false, false), "");
        assert_eq!(is("raw/", false, false), "");
        assert_eq!(is("*", false, true), ".c.mov B.MOV a.mov");
        assert_eq!(is("raw", true, false), "raw");
        assert_eq!(is("raw/", true, false), "raw");
        assert_eq!(is("*", true, false), "B.MOV a.mov raw");
        assert_eq!(is("*.mov", false, false), "a.mov");
        assert_eq!(
            is("*.mov", false, true),
            if cfg!(windows) {
                ".c.mov B.MOV a.mov"
            } else {
                ".c.mov a.mov"
            }
        );
        assert_eq!(is(".", true, false), "");
        assert_eq!(is("nothing", true, false), "");
    }

    #[test]
    fn the_files_that_find_finds() {
        let tmp = folder();
        let top = tmp.path();
        let one = Find {
            root: ".".into(),
            exact: true,
            max: usize::MAX,
            ..Find::default()
        };
        let is = |f: Find| short(top, find(top, &f));
        let names = vec!["*.mov".to_string()];
        assert_eq!(
            is(Find {
                names: names.clone(),
                ..one.clone()
            }),
            ".c.mov a.mov raw/d.mov raw/in/e.mov"
        );
        assert_eq!(
            is(Find {
                names: names.clone(),
                not: vec!["./raw/in/*".into()],
                max: 5,
                ..one.clone()
            }),
            ".c.mov a.mov raw/d.mov"
        );
        assert_eq!(
            is(Find {
                names,
                max: 1,
                exact: false,
                ..one.clone()
            }),
            ".c.mov B.MOV a.mov"
        );
        assert_eq!(
            is(Find {
                names: vec!["in".into()],
                kind: Some('d'),
                deep: true,
                ..one.clone()
            }),
            "raw/in"
        );
        // It can't delete a folder with something in it.
        assert_eq!(
            is(Find {
                names: vec!["in".into()],
                ..one.clone()
            }),
            ""
        );
        assert_eq!(
            is(Find {
                root: "raw".into(),
                kind: Some('f'),
                ..one.clone()
            }),
            "raw/d.mov raw/in/e.mov raw/in/f.txt"
        );
        assert_eq!(
            is(Find {
                root: "raw".into(),
                ..one
            }),
            "raw"
        );
    }

    #[cfg(windows)]
    fn names(top: &Path) -> Vec<String> {
        let (mut all, mut left) = (vec![], vec![top.to_path_buf()]);
        while let Some(p) = left.pop() {
            match p.is_dir() {
                true => left.extend(fs::read_dir(p).unwrap().map(|e| e.unwrap().path())),
                false => all.push(short(top, vec![p])),
            }
        }
        all.sort();
        all
    }

    /// What we say that goes against what the real Git Bash takes away.
    #[cfg(windows)]
    #[test]
    fn the_same_files_as_git_bash() {
        use crate::commands::{Shell, gone};
        let bash = Path::new("C:/Program Files/Git/bin/bash.exe");
        if !bash.exists() {
            return;
        }
        let mut wrong = vec![];
        for command in [
            "rm -f raw/d.mov; echo \"$?\"",
            "bash -ce 'rm raw/d.mov'",
            "bash -c 'rm \"$2\"' _ a.mov raw/d.mov",
            "echo 'rm raw/d.mov' | bash",
            "printf '%s\\0' raw/*.mov | xargs -0 rm",
            "echo d.mov | xargs -I{} rm raw/{}",
            "timeout -s KILL 5 rm raw/d.mov",
            "find raw ! -name d.mov -type f -delete",
            "find . -name d.mov -delete -o -name a.mov -delete",
            "find . -path ./raw -prune -o -name '*.mov' -exec rm {} +",
            "find raw -name d.mov -print -quit",
            "set -e; cd nowhere; rm a.mov",
            "set -e; cd nowhere || true; rm a.mov",
            "mkdir raw && rm a.mov",
            "trap 'rm a.mov' EXIT; exit 1",
            "f() { for f in \"$@\"; do rm \"$f\"; done; }; f raw/d.mov a.mov",
            "shopt -s globstar; rm raw/**/*.mov",
            "cmd //c \"if exist a.mov del a.mov\"",
            "rm raw/d.mov && echo \"at $(date)\"",
            "if [ -f raw/d.mov ]; then rm raw/d.mov; else rm a.mov; fi",
            "if [ -f nothing ]; then rm raw/d.mov; else rm a.mov; fi",
            "for f in raw/*.mov a.mov; do rm \"$f\"; done",
            "for f in a b; do rm $f.mov; done",
            "for f in a.mov B.MOV; do [ $f = a.mov ] && continue; rm $f; done",
            "for f in a.mov B.MOV; do rm $f; break; done",
            "X=1 rm a.mov & wait",
            "(cd raw && rm d.mov); rm a.mov",
            "cd nowhere; rm a.mov",
            "cd nowhere && rm a.mov",
            "cd raw/in || exit 1; rm *.mov; cd ../..; rm a.mov",
            "cd raw && cd - > /dev/null && rm a.mov",
            "time rm a.mov",
            "rm *.mov",
            "rm *",
            "rm -rf *",
            "rm raw",
            "rm -r raw/",
            "rm -rf .",
            "rm {a,B}.*",
            "rm [aB].*",
            "rm 'a.mov' \"raw/d.mov\" raw/in/f\\.txt",
            "D=raw; rm \"$D\"/d.mov ${D}/in/*.txt",
            "rm -- a.mov 2>/dev/null || rm B.MOV",
            "find . -name '*.mov' -delete",
            "find raw -type f -exec rm {} +",
            "find . -iname '*.mov' -not -path './raw/*' -print0 | xargs -0 rm",
            "find raw -name in -type d -prune -exec rm -rf {} +",
            "find . -maxdepth 1 -type f | while read -r f; do rm \"$f\"; done",
            "find raw/in -delete",
            "ls *.mov | xargs rm",
            "bash -c 'cd raw; rm d.mov'",
            "bash <<'EOF'\nrm a.mov\nEOF",
            "cat > x.sh <<'EOF'\nrm a.mov\nEOF\nrm B.MOV",
            "clean() { rm \"$1\"; }; clean a.mov",
            "trap 'rm a.mov' EXIT; echo hi",
            "case x in y) rm a.mov;; esac; rm B.MOV",
            "echo rm a.mov # rm B.MOV",
            "rm \\\n a.mov",
            "cmd //c \"del a.mov & rd /s /q raw\"",
            "cmd //c \"del /s /q *.txt\"",
            "cmd //c \"del /q raw\"",
            "cmd //c \"if exist a.mov del a.mov\"",
        ] {
            let tmp = folder();
            let top = tmp.path();
            let g = gone::gone(command, Shell::Bash, "", &gone::Here(top));
            let before = names(top);
            // With `waits` it's only maybe. The last one: every file that goes with a folder.
            let ours = |maybe: bool| -> Vec<&String> {
                let paths = g.paths.iter().filter(|d| maybe || !d.waits);
                let finds = g.finds.iter().filter(|f| maybe || !f.waits);
                let all = paths.flat_map(|d| deleted(top, d));
                let all = all.chain(finds.flat_map(|f| find(top, f)));
                let all: Vec<String> = all.map(|p| short(top, vec![p]).to_lowercase()).collect();
                let goes = |n: &&String| {
                    let n = n.to_lowercase();
                    all.iter()
                        .any(|o| n == *o || n.starts_with(&format!("{o}/")))
                };
                before.iter().filter(goes).collect()
            };
            let (sure, all) = (ours(false), ours(true));
            let done = crate::hidden::command(bash)
                .args(["-c", command])
                .current_dir(top)
                .output()
                .unwrap();
            let after = names(top);
            let real: Vec<&String> = before.iter().filter(|n| !after.contains(n)).collect();
            let more = sure.iter().any(|n| !real.contains(n));
            let less = real.iter().any(|n| !all.contains(n));
            if more || less || !g.unread.is_empty() {
                let says = String::from_utf8_lossy(&done.stderr).into_owned();
                wrong.push(format!(
                    "{command}\n  ours {sure:?} {all:?} {:?}\n  real {real:?} {says}",
                    g.unread
                ));
            }
        }
        assert!(wrong.is_empty(), "{}", wrong.join("\n"));
    }
}
