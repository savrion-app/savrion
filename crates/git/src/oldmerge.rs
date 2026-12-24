//! Two sides in one tree with a Git before 2.43. `git merge-tree` can't do that there: it came in 2.38, a given beginning in
//! 2.40, the rules of another commit in 2.41 and `-X` in 2.43. `git merge` has had the same way of merging ("ort") since
//! 2.33, but wants a folder. So it gets an empty one of ours, where nothing of the user or an agent can be: only the
//! files with rules are written there. The names it puts at the marks become those that a newer Git puts there.

use crate::run::{self, Run};
use crate::solve::{Place, Places, Words, also, place_at, with_these};
use crate::tree::{Tree, new_dir};
use crate::{delete, other, text_file};
use protocol::Problem;
use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};

pub struct Three<'a> {
    /// None: where the history of both comes together.
    pub base: Option<&'a str>,
    pub ours: &'a str,
    pub theirs: &'a str,
}

/// Which rules for merging count.
pub struct Rules {
    /// The Git folder with those that aren't in the project itself.
    pub outside: PathBuf,
    /// Also those in the files of our side.
    pub ours: bool,
}

pub struct Mixed {
    pub tree: String,
    /// False: something clashes. Mostly that is in `places`, but Git can also stop without the name of a file.
    pub clean: bool,
    pub places: Places,
    pub words: Vec<Words>,
}

/// `solve`: with both versions and what it was before in the file, and other line ends alone are no clash.
pub fn merge(tree: &Tree, three: &Three, rules: &Rules, solve: bool, more: Option<&Path>) -> Result<Mixed, Problem> {
    let at = tree.dir.join("mix");
    delete(&at)?;
    let done = merge_in(&at, tree, three, rules, solve, more);
    let _ = delete(&at);
    done
}

fn merge_in(
    at: &Path,
    tree: &Tree,
    three: &Three,
    rules: &Rules,
    solve: bool,
    more: Option<&Path>,
) -> Result<Mixed, Problem> {
    let (dot, top) = (at.join("git"), at.join("files"));
    let failed = |e: std::io::Error| other("Savrion can't write in its own folder.", format!("{}: {e}", at.display()));
    new_dir(&dot, if three.ours.len() == 64 { "sha256" } else { "sha1" }, None)?;
    for d in [&top, &dot.join("info")] {
        fs::create_dir_all(d).map_err(failed)?;
    }
    for (from, to) in [(&rules.outside, "info/attributes"), (&tree.dir, "shallow")] {
        if from.join(to).is_file() {
            fs::copy(from.join(to), dot.join(to)).map_err(failed)?;
        }
    }
    text_file(&dot.join("info/sparse-checkout"), if rules.ours { ".gitattributes\n" } else { "" })?;
    let git = || {
        let git = tree.git.own(&top).env("GIT_DIR", &dot).env("GIT_WORK_TREE", &top).hold(tree.hold);
        let git = also(git.env("GIT_OBJECT_DIRECTORY", tree.dir.join("objects")), more);
        let git = git.set("core.sparseCheckout", "true").set("core.sparseCheckoutCone", "false");
        // The whole number of the beginning at the marks, so that no line of the user can look like it.
        let git = git.set("core.symlinks", "false").set("core.abbrev", "no");
        if solve { git.set("merge.conflictStyle", "diff3") } else { git }
    };
    // With a beginning of our own choice, that has to be the only thing that both sides share.
    let (ours, theirs, base) = match three.base {
        None => (three.ours.to_string(), three.theirs.to_string(), String::new()),
        Some(base) => {
            let make = |of: &str, parent: Option<&str>, name: &str| {
                let parent = parent.into_iter().flat_map(|p| ["-p", p]);
                let make = git().args(["commit-tree", &format!("{of}^{{tree}}")]).args(parent);
                make.args(["-F", "-"]).input(name).text()
            };
            let base = make(base, None, "before")?;
            (make(three.ours, Some(&base), "ours")?, make(three.theirs, Some(&base), "theirs")?, base)
        }
    };
    text_file(&dot.join("HEAD"), &format!("{ours}\n"))?;
    // Only a file with exactly that name has rules, also where `.GitAttributes` would be the same file.
    git().set("core.ignorecase", "false").args(["read-tree", "-m", "-u", "HEAD"]).ok()?;
    let how: &[&str] = if solve { &["-X", "ignore-cr-at-eol"] } else { &[] };
    let out =
        git().args(["merge", "-s", "ort", "--no-commit", "--no-ff", "--no-stat"]).args(how).args([&theirs]).run()?;
    let made = fs::read_to_string(dot.join("AUTO_MERGE")).unwrap_or_default().trim().to_string();
    if (out.code != 0 && out.code != 1) || made.is_empty() {
        return Err(run::failed(" merge", &out));
    }

    // From here on: as `merge-tree` of a newer Git says it.
    let mut found = Places::new();
    for line in git().args(["ls-files", "-u", "-z"]).list()? {
        let Some((info, path)) = line.split_once('\t') else { continue };
        let mut info = info.split(' ');
        if let (Some(mode), Some(id), Some(n)) = (info.next(), info.next(), info.next().and_then(|n| n.chars().next()))
        {
            found.entry(path.into()).or_default().insert(n, (mode.into(), id.into()));
        }
    }
    let there = |path: &str| {
        [&ours, &theirs].iter().any(|of| {
            let ask = git().env("GIT_LITERAL_PATHSPECS", "1").args(["ls-tree", "-z", of, "--", path]);
            ask.list().is_ok_and(|l| !l.is_empty())
        })
    };
    let said = String::from_utf8_lossy(&out.out).into_owned() + "\n" + &out.err;
    let words = words(&said, &theirs, found.keys());
    let labels = Labels { made: [&base, &theirs], real: [three.ours, three.base.unwrap_or_default(), three.theirs] };
    let (mut places, mut put) = (Places::new(), BTreeMap::<String, Option<Place>>::new());
    for (path, sides) in found {
        // A file in the place of a folder got a name with its side behind it.
        let name = match (made_up(&path, "HEAD"), made_up(&path, &theirs)) {
            (Some(real), _) if !there(&path) => format!("{real}~{}", three.ours),
            (_, Some(real)) => format!("{real}~{}", three.theirs),
            _ => path.clone(),
        };
        if solve && let Some((mode, id)) = place_at(&git, &made, &path) {
            let text = if mode.starts_with("100") { git().args(["cat-file", "blob", &id]).ok()? } else { vec![] };
            let new = labels.put_in(&text);
            if new.is_some() || name != path {
                let id = match new {
                    Some(new) => git().args(["hash-object", "-w", "--stdin", "--no-filters"]).input(new).text()?,
                    None => id,
                };
                if name != path {
                    put.insert(path, None);
                }
                put.insert(name.clone(), Some((mode, id)));
            }
        }
        places.insert(name, sides);
    }
    let tree = if put.is_empty() { made } else { with_these(&dot.join("names.index"), &git, &made, &put)? };
    Ok(Mixed { tree, clean: out.code == 0, places, words })
}

/// The real name, when Git put this side behind it. It adds a number when that name was there already.
fn made_up<'a>(path: &'a str, side: &str) -> Option<&'a str> {
    let (real, end) = path.rsplit_once('~')?;
    let more = end.strip_prefix(side)?;
    let number = |n: &str| !n.is_empty() && n.bytes().all(|b| b.is_ascii_digit());
    (more.is_empty() || more.strip_prefix('_').is_some_and(number)).then_some(real)
}

/// What a newer Git says apart, out of the text of an older one: only the kinds that `files_of` looks for.
fn words<'a>(said: &str, theirs: &str, paths: impl Iterator<Item = &'a String>) -> Vec<Words> {
    let mut all = vec![];
    for one in said.split("CONFLICT (rename/").skip(1) {
        if let Some((old, rest)) = one.strip_prefix("delete): ").and_then(|o| o.split_once(" renamed to ")) {
            let ends = [format!(" in HEAD, but deleted in {theirs}."), format!(" in {theirs}, but deleted in HEAD.")];
            if let Some((new, _)) = ends.iter().find_map(|e| rest.split_once(e.as_str())) {
                all.push((vec![new.into(), old.into()], "CONFLICT (rename/delete)".into()));
            }
        } else if let Some((old, rest)) = one.strip_prefix("rename): ").and_then(|o| o.split_once(" renamed to "))
            && let Some((ours, rest)) = rest.split_once(" in HEAD and to ")
            && let Some((new, _)) = rest.split_once(&format!(" in {theirs}."))
        {
            all.push((vec![old.into(), ours.into(), new.into()], "CONFLICT (rename/rename)".into()));
        }
    }
    for path in paths {
        if said.contains(&format!("Cannot merge binary files: {path} (HEAD")) {
            all.push((vec![path.clone()], "CONFLICT (binary)".into()));
        }
    }
    all
}

struct Labels<'a> {
    /// As Git wrote them: what it was before, and their side. Ours is `HEAD`.
    made: [&'a str; 2],
    /// Ours, before, theirs.
    real: [&'a str; 3],
}

impl Labels<'_> {
    /// None: nothing to change. A line of the user can begin with `<<<<<<< HEAD` too, such as in a text about Git. So that one
    /// only changes where the next mark has a number of ours.
    fn put_in(&self, text: &[u8]) -> Option<Vec<u8>> {
        let mut lines: Vec<Vec<u8>> = text.split_inclusive(|b| *b == b'\n').map(<[u8]>::to_vec).collect();
        let mut changed = false;
        let mut from = 0;
        for i in 0..lines.len() {
            if let Some((n, new)) = relabel(&lines[i], b'|', self.made[0], self.real[1]) {
                lines[i] = new;
                changed = true;
                let begin = (from..i).rev().find_map(|b| {
                    let (size, new) = relabel(&lines[b], b'<', "HEAD", self.real[0])?;
                    (size == n).then_some((b, new))
                });
                if let Some((b, new)) = begin {
                    lines[b] = new;
                }
            } else if let Some((_, new)) = relabel(&lines[i], b'>', self.made[1], self.real[2]) {
                lines[i] = new;
                (changed, from) = (true, i + 1);
            }
        }
        changed.then(|| lines.concat())
    }
}

/// The line with the other name behind the mark, and how long the mark is.
fn relabel(line: &[u8], mark: u8, old: &str, new: &str) -> Option<(usize, Vec<u8>)> {
    let n = line.iter().take_while(|b| **b == mark).count();
    let rest = line[n..].strip_prefix(b" ")?.strip_prefix(old.as_bytes())?;
    // With other names on both sides, the name of the file comes behind it.
    if n == 0 || !matches!(rest.first(), None | Some(b'\r' | b'\n' | b':')) {
        return None;
    }
    Some((n, [&line[..n], b" ", new.as_bytes(), rest].concat()))
}

/// If this Git needs it.
pub fn wanted(tree: &Tree) -> bool {
    !tree.git.at_least(2, 43)
}

/// `check-attr` with the rules of this commit or tree, instead of those in the folder.
pub fn rules_of<'a, S: AsRef<str>>(
    git: impl Fn() -> Run<'a>,
    new: bool,
    of: &str,
    list: &Path,
    names: impl IntoIterator<Item = S>,
) -> Result<Vec<String>, Problem> {
    let ask = ["-z", "--stdin", "filter"];
    if new {
        return git().env("GIT_ATTR_SOURCE", of).args(["check-attr"]).args(ask).names(names).list();
    }
    let _ = fs::remove_file(list);
    let git = || git().env("GIT_INDEX_FILE", list);
    let said = git().args(["read-tree", of]).ok();
    let said = said.and_then(|_| git().args(["check-attr", "--cached"]).args(ask).names(names).list());
    let _ = fs::remove_file(list);
    said
}

#[cfg(test)]
mod tests {
    use super::*;

    const LABELS: Labels = Labels { made: ["bbb", "ttt"], real: ["OURS", "BEFORE", "THEIRS"] };

    fn put(text: &str) -> Option<String> {
        LABELS.put_in(text.as_bytes()).map(|t| String::from_utf8(t).unwrap())
    }

    #[test]
    fn the_marks_get_the_names_of_a_newer_git() {
        let one = |a, b, c| format!("x\n<<<<<<< {a}\nours\n||||||| {b}\nold\n=======\nnew\n>>>>>>> {c}\ny\n");
        assert_eq!(put(&one("HEAD", "bbb", "ttt")).unwrap(), one("OURS", "BEFORE", "THEIRS"));
        let ends = one("HEAD:a.ts", "bbb:b.ts", "ttt:c.ts").replace('\n', "\r\n");
        assert_eq!(put(&ends).unwrap(), one("OURS:a.ts", "BEFORE:b.ts", "THEIRS:c.ts").replace('\n', "\r\n"));
        // Longer marks, twice, and without a line end behind the last one.
        let two = one("HEAD", "bbb", "ttt").replace("<<<<<<<", "<<<<<<<<<").replace("|||||||", "|||||||||").repeat(2);
        assert!(!put(two.trim_end()).unwrap().contains("HEAD"));
    }

    #[test]
    fn a_text_about_git_stays_as_it_is() {
        for text in
            ["<<<<<<< HEAD\na\n=======\nb\n>>>>>>> topic\n", "||||||| bbbb\n", ">>>>>>> tttt\n", "bbb ttt HEAD\n"]
        {
            assert_eq!(put(text), None);
        }
        let both = "<<<<<<< HEAD\nin a text\n>>>>>>> topic\n<<<<<<< HEAD\nours\n||||||| bbb\n=======\n>>>>>>> ttt\n";
        let new =
            "<<<<<<< HEAD\nin a text\n>>>>>>> topic\n<<<<<<< OURS\nours\n||||||| BEFORE\n=======\n>>>>>>> THEIRS\n";
        assert_eq!(put(both).unwrap(), new);
    }

    #[test]
    fn names_that_git_makes_up() {
        for (path, real) in [("a/b~HEAD", Some("a/b")), ("a~HEAD_12", Some("a")), ("a~HEADER", None), ("HEAD", None)] {
            assert_eq!(made_up(path, "HEAD"), real, "{path}");
        }
    }

    #[test]
    fn what_an_older_git_says() {
        let said = "Auto-merging a.ts\nCONFLICT (rename/delete): old name renamed to new name in ttt, but deleted in HEAD.\n\
            CONFLICT (rename/rename): a renamed to b in HEAD and to c in ttt.\n\
            warning: Cannot merge binary files: x (1).png (HEAD vs. ttt)\n";
        let paths = ["x (1).png".to_string(), "x".to_string()];
        let all = words(said, "ttt", paths.iter());
        let is =
            |paths: &[&str], kind: &str| (paths.iter().map(|p| p.to_string()).collect::<Vec<_>>(), kind.to_string());
        let want = [
            is(&["new name", "old name"], "CONFLICT (rename/delete)"),
            is(&["a", "b", "c"], "CONFLICT (rename/rename)"),
            is(&["x (1).png"], "CONFLICT (binary)"),
        ];
        assert_eq!(all, want);
    }
}
