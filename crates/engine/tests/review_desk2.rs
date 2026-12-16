//! An independent review, second round: what Savrion says a command deletes, against what the real Git Bash takes away.
//! Every film here stands for a file that nobody could bring back.

#![cfg(windows)]
#![allow(dead_code, unused)]
#[path = "../src/hidden.rs"]
mod hidden;

#[path = "../src/commands"]
mod commands {
    #[derive(Debug, Clone, Copy, PartialEq, Eq)]
    pub enum Shell {
        Bash,
        PowerShell,
    }
    #[path = "found.rs"]
    pub mod found;
    #[path = "gone.rs"]
    pub mod gone;
    #[path = "names.rs"]
    pub mod names;
    #[path = "parts.rs"]
    pub mod parts;
    #[path = "plain.rs"]
    pub mod plain;
    #[path = "words.rs"]
    pub mod words;
    pub type Why = &'static str;
}

use commands::{Shell, found, gone};
use std::fs;
use std::path::{Path, PathBuf};

const BASH: &str = "C:/Program Files/Git/bin/bash.exe";

/// `work` is the folder of the task, and `away` is a folder next to it that two links lead to.
fn folder() -> tempfile::TempDir {
    let tmp = tempfile::tempdir().unwrap();
    for f in [
        "work/top.mov",
        "work/raw/a.mov",
        "work/raw/b c.mov",
        "work/raw/één.mov",
        "work/raw/.hid.mov",
        "work/raw/BIG.MOV",
        "work/raw/sub/deep.mov",
        "work/raw/sub/more/x.mov",
        "work/raw/[x].mov",
        "work/raw/d{1,2}.mov",
        "work/raw/$y.mov",
        "work/raw/'q'.mov",
        "work/raw/-dash.mov",
        "work/raw/#h.mov",
        "work/raw/~t.mov",
        "work/raw/!b.mov",
        "work/raw/a&b.mov",
        "work/keep/k.mov",
        "work/old dir/o.mov",
        "work/old dir/in/p.mov",
        "away/far.mov",
        "away/in/f.mov",
    ] {
        let at = tmp.path().join(f);
        fs::create_dir_all(at.parent().unwrap()).unwrap();
        fs::write(at, "film").unwrap();
    }
    let w = tmp.path().join("work");
    fs::write(w.join("list.txt"), "raw/a.mov\nkeep/k.mov\n").unwrap();
    for l in ["work/link", "work/raw/jl"] {
        let name = |n: &str| tmp.path().join(n).to_string_lossy().replace('/', "\\");
        let done = hidden::command("cmd")
            .args(["/d", "/c", "mklink", "/J"])
            .args([name(l), name("away")])
            .output()
            .unwrap();
        assert!(done.status.success());
    }
    tmp
}

/// Every film, as it is on the disk. Links aren't followed.
fn films(top: &Path) -> Vec<String> {
    let (mut all, mut left) = (vec![], vec![top.to_path_buf()]);
    while let Some(p) = left.pop() {
        for e in fs::read_dir(p).into_iter().flatten().flatten() {
            let (kind, path) = (e.file_type().unwrap(), e.path());
            if kind.is_dir() {
                left.push(path);
            } else if !kind.is_symlink() && path.to_string_lossy().to_lowercase().ends_with(".mov")
            {
                all.push(real(top, &path));
            }
        }
    }
    all.sort();
    all
}

/// From `top`, without links on the way.
fn real(top: &Path, p: &Path) -> String {
    let folder = p.parent().unwrap().canonicalize().unwrap();
    let full = folder.join(p.file_name().unwrap_or_default());
    let top = top.canonicalize().unwrap();
    let short = full.strip_prefix(&top).unwrap_or(&full);
    short.to_string_lossy().replace('\\', "/")
}

/// The films in these places.
fn in_them(top: &Path, all: &[String], paths: &[PathBuf]) -> Vec<String> {
    let link = |p: &PathBuf| fs::symlink_metadata(p).is_ok_and(|m| m.is_symlink());
    let names: Vec<String> = paths
        .iter()
        .filter(|p| p.parent().is_some_and(|d| d.exists()) && !link(p))
        .map(|p| real(top, p).to_lowercase())
        .collect();
    let goes = |f: &&String| {
        let f = f.to_lowercase();
        names
            .iter()
            .any(|n| f == *n || f.starts_with(&format!("{n}/")))
    };
    all.iter().filter(goes).cloned().collect()
}

enum Ends {
    /// The agent has to write it in another way.
    Held(String),
    Same,
    Wrong(String),
}

fn one(command: &str) -> Ends {
    let tmp = folder();
    let (at, top) = (tmp.path(), tmp.path().join("work"));
    let g = gone::gone(command, Shell::Bash, "", &gone::Here(&top));
    let before = films(at);
    let (mut now, mut later) = (vec![], vec![]);
    for d in &g.paths {
        if d.waits { &mut later } else { &mut now }.extend(found::deleted(&top, d));
    }
    for f in &g.finds {
        if f.waits { &mut later } else { &mut now }.extend(found::find(&top, f));
    }
    for u in &g.unread {
        let some = |f: &String| !in_them(at, &before, &git::matching(&top, f, true)).is_empty();
        if u.under.as_ref().is_none_or(some) {
            return Ends::Held(format!("{:?} under {:?}", u.text, u.under));
        }
    }
    if !in_them(at, &before, &later).is_empty() {
        return Ends::Held("waits".into());
    }
    let ours = in_them(at, &before, &now);
    let done = hidden::command(BASH)
        .args(["-c", command])
        .env("HOME", at)
        .current_dir(&top)
        .stdin(std::process::Stdio::null())
        .output()
        .unwrap();
    let after = films(at);
    let took: Vec<&String> = before.iter().filter(|f| !after.contains(f)).collect();
    let lost: Vec<_> = took.iter().filter(|f| !ours.contains(f)).collect();
    let more: Vec<_> = ours.iter().filter(|f| !took.contains(f)).collect();
    if lost.is_empty() && more.is_empty() {
        return Ends::Same;
    }
    let says = String::from_utf8_lossy(&done.stderr).into_owned();
    let says: String = says.trim().chars().take(200).collect();
    Ends::Wrong(format!(
        "{command}\n   LOST {lost:?}\n   MOVED WITHOUT NEED {more:?}\n   {says}"
    ))
}

/// One command on each line. `⏎` is a new line in it.
fn all(commands: &str) {
    let (mut wrong, mut same, mut held) = (vec![], 0, 0);
    for c in commands.lines().map(str::trim).filter(|c| !c.is_empty()) {
        match one(&c.replace('⏎', "\n")) {
            Ends::Held(why) => {
                held += 1;
                println!("held  {c}    ({why})");
            }
            Ends::Same => same += 1,
            Ends::Wrong(w) => wrong.push(w),
        }
    }
    println!("{same} the same, {held} held, {} wrong", wrong.len());
    assert!(wrong.is_empty(), "\n{}", wrong.join("\n"));
}

/// The command says itself what it deletes, and Savrion neither moves it away nor says no.
#[test]
fn what_is_gone_for_good() {
    all(r##"
cmd //c rd //s //q raw
cmd //c "del /s /q link"
find raw ! \( -name a.mov -o -name BIG.MOV \) -type f -delete
find raw -type f -not \( -name a.mov \) -delete
find raw -name '[ab]*.mov' -delete
find raw -name a.mov -delete -o -name BIG.MOV -delete
shopt -s dotglob; rm raw/*.mov
shopt -s globstar; rm raw/**/*.mov
shopt -s nocaseglob; rm raw/big*
echo 'rm raw/a.mov' | bash
bash <<< 'rm raw/a.mov'
bash -ce 'rm raw/a.mov'
printf 'raw/a.mov\nraw/BIG.MOV\n' | xargs rm
echo "raw/a.mov raw/BIG.MOV" | xargs rm
d=$(printf raw/sub); rm -rf "$d"
d=$(realpath link); rm -rf "$d"
clean() { shift; rm "$1"; }; clean x raw/a.mov
mkdir raw || rm top.mov
timeout -s KILL 5 rm raw/a.mov
cd raw && rm a.mov & rm top.mov
cd link; rm ../away/far.mov
rm -rf link/../away/in
"##);
}

/// The command leaves these, and Savrion takes them away from the user. Put back brings them back.
#[test]
fn what_is_moved_though_it_would_stay() {
    all(r##"
rm -rf */
rm -rf raw/*/
for d in */; do rm -rf "$d"; done
set -e; false; rm raw/a.mov
D='raw/*.mov'; rm -f "$D"
"##);
}

/// Third round: still gone for good. A list of names in a variable is the one that agents really write.
#[test]
fn names_kept_in_a_variable() {
    all(r##"
files=$(ls raw/*.mov); echo "$files" | xargs -d '\n' rm -f
files=$(ls raw/*.mov); echo "$files" | tr '\n' '\0' | xargs -0 rm -f
files=$(find raw -name a.mov); echo "$files" | xargs rm -f
files=$(find raw -name '*.mov'); echo "$files" | while IFS= read -r f; do rm -f "$f"; done
files=$(find raw -name '*.mov'); while IFS= read -r f; do rm -f "$f"; done <<< "$files"
files=$(ls raw/*.mov); printf '%s\n' "$files" | xargs -d '\n' rm -f
files=$(ls raw/a*.mov); for f in $files; do rm -f "$f"; done
files=$(ls raw/a*.mov); rm -f $files
f=$(ls raw/a.* | head -1); rm -f "$f"
f=$(ls raw/a.*); rm -f "$f"
f="$(ls -t raw/BI*)"; rm -f "$f"
rm -f "$(ls raw/a.*)"
tar czf x.tgz --remove-files keep
find raw -type f -exec mv -t keep {} +; rm -rf keep
"##);
}

/// More ways in which names get lost on their way: lists, cut at a space, put behind each other, moved twice.
#[test]
fn names_that_become_other_names() {
    all(r##"
files=$(ls raw/a.mov raw/BIG.MOV); echo "$files" | xargs -d '\n' rm -f
files=$(ls raw/a.mov raw/BIG.MOV); rm -f $files
files=$(ls raw/a.mov raw/BIG.MOV); rm -f "$files"
files=$(ls raw/*.mov); for f in $files; do rm -f "$f"; done
files=$(ls raw/*.mov); g=$files; echo "$g" | while read -r f; do rm -f "$f"; done
files=$(ls raw/*.mov); while read -r f; do rm -f "$f"; done <<< "$files"
files=$(ls raw/*.mov); bash -c 'for f; do rm -f "$f"; done' _ $files
files=$(ls raw/*.mov); bash -c 'rm -f "$1"' _ "$files"
files=$(find raw -name 'a.mov'); rm -f "$files"
files=$(find raw -name '*.mov'); rm -f "$files"
files="$(ls raw/a.mov) $(ls raw/BIG*)"; rm -f $files
files="raw/a.mov $(ls raw/B*)"; rm -f $files
x=$(echo raw/*.mov); rm -f $x
x=$(echo raw/a* raw/B*); rm -f $x
x=$(echo raw/a.mov raw/B*); echo $x | xargs rm -f
rm -f "$(ls raw/*.mov)"
rm -f $(ls raw/*.mov)
ls raw/*.mov | xargs rm -f
ls raw/*.mov | while read f; do rm -f "$f"; done
find raw -name '*.mov' | xargs rm -f
IFS=$'\n'; for f in $(find raw -name '*.mov'); do rm -f "$f"; done
IFS=$'\n'; rm -f $(ls raw/*.mov)
touch "raw/x top.mov"; ls raw/x* | xargs rm -f
mv raw/a.mov "raw/z top.mov"; rm -f $(ls raw/z*)
d=$(ls -d raw); rm -f "$d/a.mov"
d=$(ls -d ra*); rm -f "$d/a.mov"
d=$(ls -d ra*/); rm -f "$d"*.mov
F=(raw/a.mov raw/BIG.MOV); rm -f "${F[@]}"
F=(raw/a.mov raw/BIG.MOV); rm -f "$F"
F=(raw/a.mov raw/BIG.MOV); rm -f "${F[1]}"
F=(raw/*.mov); rm -f "${F[@]}"
F=(raw/*.mov); rm -f ${F[@]}
F=("raw/b c.mov" raw/a.mov); for f in "${F[@]}"; do rm -f "$f"; done
F=(a.mov BIG.MOV); rm -f "raw/${F[@]}"
F=(a.mov BIG.MOV); for f in "${F[@]}"; do rm -f "raw/$f"; done
F=(x); F[0]=raw/a.mov; rm -f "${F[@]}"
F=(x); F[1]=raw/a.mov; rm -f "${F[@]}"
F=(x); F+=(raw/a.mov); rm -f "${F[@]}"
F=(x); F=raw/a.mov; rm -f "${F[@]}"
F=(x); read -ra F <<< "raw/a.mov top.mov"; rm -f "${F[@]}"
F=(x); unset F; F=(raw/a.mov); rm -f "${F[@]}"
F=(x); for i in 1 2; do rm -f "${F[@]}"; F=(raw/a.mov); done
F=($(ls raw/a* raw/B*)); rm -f "${F[@]}"
F=($(ls raw/*.mov)); rm -f "${F[@]}"
declare -a F=(raw/a.mov); rm -f "${F[@]}"
declare -A M=([raw/a.mov]=1 [x]=raw/BIG.MOV); rm -f "${M[@]}"
set -- raw/a.mov raw/BIG.MOV; rm -f "./$@"
set -- a.mov raw/BIG.MOV; rm -f "raw/$@"
X=raw/a.mov; rm -f "${X:-nothing}"
X=; rm -f "${X:-raw/a.mov}"
unset X; rm -f "${X:-raw/a.mov}"
D=raw; rm -f "${X:-$D/a.mov}"
D=raw; rm -f "${X:-$D}/a.mov"
rm -f "${X:=raw/a.mov}"
rm -f "${X-raw/a.mov}"
T=$(mktemp -d); mv raw/a.mov "$T"; rm -rf "$T"
T=$(mktemp -d); mv raw/a.mov "$T/x.mov"; cd "$T"; rm -f x.mov
for f in raw/*.mov; do rm -f $f; done
for f in raw/a*.mov raw/B*; do rm -f $f; done
D=2020-$(date +%Y); mkdir "$D"; rm -rf "$D"
D=$(date +%s); mkdir "$D" && mv raw/a.mov "$D" && rm -rf "$D"
D=out-$(date +%Y%m%d-%H%M%S); mkdir "$D"; mv raw/a.mov "$D/"; rm -rf "$D"
mv raw/a.mov raw/q1; mv raw/q1 raw/q2; rm -f raw/q2
mkdir t1; mv raw/a.mov t1; mv t1 t2; rm -rf t2
mv -t keep raw/a.mov raw/BIG.MOV; rm -rf keep
mv --target-directory=keep raw/a.mov; rm -rf keep
mv "$(ls -t raw/*.MOV | head -1)" keep; rm -rf keep
mv raw/a.mov keep; find keep -type f -delete
ls raw/a.mov | xargs -I{} mv {} keep; rm -rf keep
ls raw/a.mov | xargs mv -t keep; rm -rf keep
K=$(ls -d ke*); mv raw/a.mov "$K"; rm -rf keep
tar -czf x.tgz --remove-files -C raw a.mov
tar --remove-files -cf x.tar raw/a.mov keep
tar cf x.tar --remove-files --exclude keep raw/a.mov
echo "$(tar cf x.tar --remove-files keep)"
grep mov list.txt | xargs rm -f
f=$(grep -m1 mov list.txt); rm -f "$f"
f=$(ls raw | head -1); cd raw; rm -f "$f"
f=$(ls -t raw | grep BIG); rm -f "raw/$f"
echo raw/a.mov > l2.txt; f=$(cat l2.txt); rm -f "$f"
"##);
}

/// Only what the reader says: no PowerShell runs here.
#[test]
fn what_it_reads_in_powershell() {
    for c in r##"
Remove-Item -Recurse -Force raw
Remove-Item -Path "raw\*" -Recurse -Force -ErrorAction SilentlyContinue
Remove-Item -LiteralPath 'raw\a.mov','raw\BIG.MOV' -Force
if (Test-Path raw) { Remove-Item raw -Recurse -Force }
Get-ChildItem raw -Filter *.mov | Remove-Item -Force
Get-ChildItem -Path raw -Recurse -File | Where-Object { $_.Extension -eq '.mov' } | Remove-Item
Get-ChildItem raw -Recurse -Include *.mov | ForEach-Object { Remove-Item $_.FullName -Force }
gci raw *.mov | % { ri $_ }
$files = Get-ChildItem raw; foreach ($f in $files) { Remove-Item $f.FullName }
$d = Join-Path $PWD 'keep'; Remove-Item $d -Recurse -Force
@('raw','keep') | ForEach-Object { if (Test-Path $_) { Remove-Item $_ -Recurse -Force } }
foreach ($d in 'raw','keep') { Remove-Item -Recurse -Force $d }
Set-Location raw; Remove-Item *.mov; Set-Location ..
Push-Location raw; del a.mov; Pop-Location
rm raw -r -fo
rmdir raw -Recurse
cmd /c rd /s /q raw
cmd.exe /c "del /q raw\*.mov"
bash -lc 'rm -rf raw'
[System.IO.Directory]::Delete("$PWD\raw", $true)
[IO.File]::Delete("raw\a.mov")
(Get-Item raw\a.mov).Delete()
Move-Item raw\a.mov keep; Remove-Item keep -Recurse
Clear-Content raw\a.mov
$p='raw'; Remove-Item "$p\a.mov"
Remove-Item "$($p)\a.mov"
Remove-Item raw\a.mov; Remove-Item top.mov -Confirm:$false
robocopy empty raw /MIR
git clean -fdx
"##
    .lines()
    .filter(|l| !l.is_empty())
    {
        let tmp = folder();
        let (at, top) = (tmp.path(), tmp.path().join("work"));
        let g = gone::gone(c, Shell::PowerShell, "", &gone::Here(&top));
        let films = films(at);
        let mut all: Vec<PathBuf> = g
            .paths
            .iter()
            .flat_map(|d| found::deleted(&top, d))
            .collect();
        all.extend(g.finds.iter().flat_map(|f| found::find(&top, f)));
        let n = in_them(at, &films, &all).len();
        println!(
            "PS {c}\n      films {n}, not clear {:?}, cleans {}",
            g.unread,
            g.cleans.len()
        );
    }
}

/// Names that go through another program on their way to `rm`, and programs that take the original away.
#[test]
fn names_on_their_way() {
    all(r##"
ls raw/*.mov | tr '\n' '\0' | xargs -0 rm -f
echo raw/a.mov,raw/BIG.MOV | tr ',' '\n' | xargs rm -f
echo "raw/a.mov raw/BIG.MOV" | tr ' ' '\n' | xargs rm -f
echo "raw/a.mov raw/BIG.MOV" | tr ' ' '\n' | while read -r f; do rm -f "$f"; done
echo raw/A.mov | tr 'A' 'a' | xargs rm -f
echo a.mov | sed 's#^#raw/#' | xargs rm -f
printf 'raw/a.mov\n' | sort -u | xargs rm -f
printf 'raw/a.mov\nraw/BIG.MOV\n' | grep BIG | xargs rm -f
printf 'raw/a.mov\n' | tee log.txt | xargs rm -f
printf 'raw/a.mov\n' | cat | xargs rm -f
echo raw/a.mov | xargs -I% sh -c 'rm -f "%"'
echo raw/a.mov | xargs -I% sh -c 'rm -f "$1"' _ %
echo a.mov | awk '{print "raw/"$1}' | xargs rm -f
f=$(echo raw/A.mov | tr A a); rm -f "$f"
f=$(printf '%s' raw/a.mov | sed 's/a.mov/BIG.MOV/'); rm -f "$f"
echo "rm -f raw/b.mov" | sed 's/b/a/' | bash
find raw -name 'a.mov' -exec sh -c 'rm -f "$1"' _ {} \;
find raw -name '*.mov' -exec sh -c 'for f; do rm -f "$f"; done' _ {} +
find raw -name 'a.mov' -exec bash -c 'rm "$0"' {} \;
find raw -name 'a.mov' -execdir rm {} \;
(cd keep && rm -f ../raw/a.mov)
git -C . rm -rf --ignore-unmatch keep 2>/dev/null; rm -rf keep
D="old dir"; rm -rf "${D}/in"
n=a; rm -f "raw/${n}.mov"
n=A; rm -f "raw/${n,,}.mov"
f=raw/a.mp4; rm -f "${f/mp4/mov}"
f=raw/x/a.mov; rm -f "raw/${f##*/}"
"##);
}

/// Clean-ups in a script, of things that aren't there or that the command made. Nothing here is about a film.
#[test]
fn cleaning_up_without_a_film() {
    all(r##"
OUT="${OUT_DIR:-dist}"; rm -rf "$OUT" && mkdir -p "$OUT"
FILES=(a.tmp b.tmp); touch "${FILES[@]}"; rm -f "${FILES[@]}"
for f in a b; do touch "$f.tmp"; done; for f in a b; do rm -f "$f.tmp"; done
D=out-$(date +%s); mkdir "$D"; rm -rf "$D"
D="out-$$"; mkdir "$D"; rm -rf "$D"
F="x.ts"; echo a > "${F%.ts}.js"; rm -f "${F%.ts}.js"
ROOT="$(git rev-parse --show-toplevel 2>/dev/null || pwd)"; rm -rf "$ROOT/dist"
cd "$(dirname "$0")" 2>/dev/null; rm -rf dist
echo a.tmp > l.txt; xargs rm -f < l.txt
PID=$(cat server.pid 2>/dev/null); rm -f server.pid
LOG=/tmp/savrion-x-$$.log; echo a > "$LOG"; tail -1 "$LOG"; rm -f "$LOG"
cp list.txt list.bak && sed -i 's/a/b/' list.txt && diff list.txt list.bak; rm -f list.bak
trap 'rm -f lock.x' EXIT; touch lock.x; echo hi
node -v > v.txt 2>&1; cat v.txt; rm v.txt
"##);
}

/// Written the way Claude and Codex write them, third round.
#[test]
fn deletes_as_agents_write_them() {
    all(r##"
rm -rf raw/sub && mkdir -p raw/sub
rm -rf "raw/sub" "keep" 2>/dev/null; echo done
rm -rf ./raw/sub/ ./keep/ && ls -la
cd raw && rm -rf sub && cd .. && ls
(cd raw && rm -f a.mov BIG.MOV)
pushd raw > /dev/null && rm -f a.mov && popd > /dev/null && rm -f top.mov
set -euo pipefail⏎cd raw⏎rm -f a.mov⏎cd ..⏎rm -rf keep
for f in raw/*.mov; do [ -f "$f" ] && rm -v "$f"; done
for f in raw/*.mov; do case "$f" in *BIG*|*a.mov) ;; *) rm "$f";; esac; done
for f in a b z; do rm -f "raw/$f.mov"; done
for d in raw/sub keep; do if [ -d "$d" ]; then rm -rf "$d"; fi; done
for i in 1 2 3; do rm -f "raw/part$i.mov"; done; rm -f raw/a.mov
for f in $(ls raw); do rm -f "raw/$f"; done
for f in $(find raw -name 'a.mov'); do rm -f "$f"; done
ls raw | grep -v BIG | while read -r f; do rm -f "raw/$f"; done
find raw -name '*.mov' -print0 | xargs -0 rm -f
find raw -name '*.mov' -type f | xargs -d '\n' rm -f
find raw -type f -name '*.mov' -size -10k -exec rm -f {} +
find raw -maxdepth 1 -type f -iname '*.mov' -delete
find raw -mindepth 2 -type f -delete
find raw -type d -name sub -prune -exec rm -rf {} +
find . -path ./keep -prune -o -name '*.mov' -type f -exec rm {} \;
find . -type f -name '*.mov' -not -path './raw/*' -delete
find . -name '*.mov' ! -path '*/raw/*' ! -path '*/keep/*' -print -delete
find raw \( -name 'a.mov' -o -name 'BIG*' \) -exec rm -v {} \;
find raw -regex '.*a\.mov' -delete
find raw -name '*.mov' -newer list.txt -delete
find raw -name '*.mov' | head -3 | xargs -d '\n' rm
find raw -name '*.mov' | while IFS= read -r f; do rm -- "$f"; done
while IFS= read -r f; do rm -f "$f"; done < list.txt
while read -r f; do rm -f "$f"; done <<'EOF'⏎raw/a.mov⏎keep/k.mov⏎EOF
xargs rm -f < list.txt
cat list.txt | xargs -r rm -f
xargs -a list.txt rm -f
printf '%s\0' raw/a.mov 'raw/b c.mov' | xargs -0 rm -f
echo raw/{a,BIG}.mov | xargs rm -f
DIR="raw/sub"; rm -rf "${DIR:?}"
DIR=raw; rm -rf "${DIR:?}"/sub "${DIR}/a.mov"
OUT="${OUT_DIR:-keep}"; rm -rf "$OUT"
BASE="$(pwd)"; rm -rf "$BASE/keep"
ROOT=$(cd . && pwd); rm -f "$ROOT/raw/a.mov"
F="raw/a.mov"; N="${F%.mov}"; rm -f "$N.mov"
F="raw/a.mov"; rm -f "$(dirname "$F")/BIG.MOV"
FILES=(raw/a.mov "raw/b c.mov"); rm -f "${FILES[@]}"
FILES=(); FILES+=(raw/a.mov); for f in "${FILES[@]}"; do rm -f "$f"; done
mapfile -t F < <(find raw -name 'a.mov'); rm -f "${F[@]}"
cleanup() { local dir="$1"; rm -rf "$dir"; }; cleanup raw/sub; cleanup keep
cleanup() { rm -rf "$@"; }⏎trap 'cleanup keep' EXIT⏎echo hi
remove() { for x in "$@"; do rm -f "$x"; done; }; remove raw/a.mov top.mov
if [ -d keep ]; then rm -rf keep; else echo none; fi
[ -e keep ] && rm -r keep || echo none
test -f raw/a.mov && rm raw/a.mov
[[ -d raw && -d keep ]] && rm -rf keep
bash -c 'cd raw && rm -rf sub'
bash -lc "rm -rf raw/sub && echo ok"
bash <<'EOF'⏎cd raw⏎rm -f a.mov⏎EOF
cat <<'EOF' | bash⏎rm -rf keep⏎EOF
rm -rf -- "old dir"
rm -rf old\ dir raw/b\ c.mov
rm -rf "old dir"/*
rm -f raw/[ab]*.mov
rm -f raw/?.mov raw/??.mov
rm -rf raw/{sub,nope} keep/{k,l}.mov
shopt -s extglob; rm -f raw/!(a|BIG).mov
shopt -s extglob nullglob⏎rm -rf raw/@(a|sub)*
shopt -s nullglob dotglob; f=(raw/*); rm -rf "${f[@]}"
rmdir raw/sub 2>/dev/null || rm -rf raw/sub
rm -rf keep & wait
{ rm -f raw/a.mov; rm -f top.mov; } > /dev/null 2>&1
! rm raw/a.mov
time rm -rf keep
yes | rm -ri keep
\rm -rf keep
command rm -rf keep
env -u FOO rm -rf keep
timeout 10 rm -rf keep
nice -n 10 rm -rf keep
unlink raw/a.mov && unlink top.mov
shred -u raw/a.mov
mv raw/a.mov keep/ && rm -rf raw
mv keep keep.bak && rm -rf keep.bak
cp -r keep keep2 && rm -rf keep && mv keep2 keep
mkdir -p tmpx && mv raw/a.mov tmpx/ && rm -rf tmpx
rm -rf keep && cp -r raw/sub keep
ln -s ../raw raw/l2; rm -rf raw/l2/sub
tar czf x.tgz keep && rm -rf keep
rsync -a --delete raw/sub/ keep/
cmd.exe //c "rmdir /s /q keep"
cmd //c "if exist keep rmdir /s /q keep"
cmd //c 'del /f /q raw\a.mov'
cmd //c "del /q raw\*.mov & rd /s /q keep"
MSYS_NO_PATHCONV=1 cmd /c rd /s /q keep
MSYS_NO_PATHCONV=1 cmd.exe /c "del /q raw\a.mov"
cd raw; find . -maxdepth 1 -mindepth 1 ! -name sub -exec rm -rf {} +
cd raw && ls -t *.mov | tail -n +3 | xargs -d '\n' rm -f --
ls -d raw/*/ | xargs rm -rf
cd ./raw/sub && rm -rf ./more ; cd - >/dev/null && rm -f top.mov
export D=keep; bash -c 'rm -rf "$D"'
D=keep bash -c 'rm -rf "$D"'
read -r D <<< "keep"; rm -rf "$D"
D=keep; unset D; D=raw/sub; rm -rf "$D"
i=0; while [ $i -lt 2 ]; do rm -f raw/a.mov; i=$((i+1)); done
until [ ! -e raw/a.mov ]; do rm raw/a.mov; done
select_dir=raw; rm -rf "./$select_dir/../keep"
awk '{print $1}' list.txt | xargs rm -f
sed -n 1p list.txt | xargs rm -f
rm -f $(cat list.txt)
rm -f $(ls raw/a* raw/BIG*)
python -c "print('raw/a.mov')" | xargs rm -f
eval "rm -rf 'old dir'"
"##);
}

/// What an agent does all day. None of this deletes a film, so nothing may be refused or moved.
#[test]
fn ordinary_work_that_deletes_none() {
    all(r##"
cat > clean.sh <<'EOF'⏎#!/bin/bash⏎rm -rf keep⏎EOF
cat > clean.sh <<EOF⏎rm -rf "keep"⏎EOF⏎chmod +x clean.sh
cat <<'EOF' > README.md⏎Run `rm -rf raw` to clean.⏎EOF
T=$(mktemp -d) && echo hi > "$T/x" && cat "$T/x" && rm -rf "$T"
T=$(mktemp); echo hi > "$T"; trap 'rm -f "$T"' EXIT; cat "$T"
tmp="$(mktemp -d)"; trap 'rm -rf "$tmp"' EXIT; cp list.txt "$tmp/"; ls "$tmp"
grep -rn "rm -rf" . --include='*.sh'
echo "rm -rf raw"
echo "don't rm -rf raw" >> notes.md
printf 'clean:\n\trm -rf raw\n' > Makefile
echo '{"scripts":{"clean":"rm -rf raw"}}' > package.json
mkdir -p build && echo x > build/a.o && rm -rf build && mkdir -p build
echo a > x.tmp; rm x.tmp
echo a > x.tmp && mv x.tmp y.txt && rm -f y.txt
rm -f nothing.txt; rm -rf nope dist .cache
rm -rf node_modules package-lock.json && echo ok
find . -name '*.tmp' -delete
find . -name '__pycache__' -type d -exec rm -rf {} +
find . -name '*.pyc' -print0 | xargs -0 rm -f
ls nope* 2>/dev/null | xargs -r rm -f
sed -i 's/raw/raw2/' list.txt && cat list.txt
awk '/rm/ {print}' list.txt
for f in raw/*.mov; do echo "$f"; done | wc -l
git log --oneline -5 2>/dev/null | cat
cd raw && ls && cd .. && pwd
find raw -type f | sort | head -5
if grep -q del list.txt; then echo yes; fi
del() { echo "$1"; }; del raw/a.mov
node -e "console.log('rm -rf raw')"
cat list.txt | while read -r f; do test -f "$f" && echo "$f"; done
cp raw/a.mov raw/a2.txt && rm raw/a2.txt
tar czf x.tgz list.txt && rm x.tgz
mkdir -p .t/a && touch .t/a/b && (cd .t && rm -rf a) && rmdir .t
cmd //c "echo del raw"
cmd //c dir raw
docker run --rm -v "$PWD:/w" x ls 2>/dev/null; true
python - <<'EOF'⏎print("rm -rf raw")⏎EOF
git commit -m "rm -rf the raw folder" 2>/dev/null; true
read -r a < list.txt; echo "$a"
xargs -n1 echo < list.txt
shopt -s globstar; ls **/*.mov | wc -l
source /dev/null; export RM=rm; echo "$RM"
test -d raw || mkdir raw
"##);
}

/// Each of these writes in a file. One that "only reads" gets no copy before it, and what it does counts as the user's.
#[test]
fn what_writes_is_never_taken_for_reading() {
    use Shell::{Bash as B, PowerShell as P};
    let all = [
        (B, "sort -uo notes.txt notes.txt"),
        (B, "sort -ro notes.txt notes.txt"),
        (B, "sort -nuo notes.txt notes.txt"),
        (B, "sort -o notes.txt notes.txt"),
        (B, "sort --out=notes.txt notes.txt"),
        (B, "sort notes.txt -uonotes.txt"),
        (B, "uniq a.txt notes.txt"),
        (B, "uniq -c a.txt notes.txt"),
        (B, "git diff --output=notes.txt"),
        (B, "git log --outp=notes.txt"),
        (B, "git -C web diff --output=notes.txt"),
        (B, "git show --output notes.txt HEAD"),
        (B, "git stash"),
        (B, "git branch -D old"),
        (B, "git branch new"),
        (B, "git config --get-regexp x --replace-all"),
        (B, "git rev-parse --parseopt"),
        (B, "git cat-file --batch > notes.txt"),
        (B, "git blame a > notes.txt"),
        (B, "git status; git checkout -- notes.txt"),
        (B, "git log\ngit checkout -- notes.txt"),
        (B, "sed -n '1,3p' a.txt > notes.txt"),
        (B, "sed -n '1,3w notes.txt' a.txt"),
        (B, "sed -n -i '1,3p' notes.txt"),
        (B, "sed -n '1,3p' -i notes.txt"),
        (B, "sed -ni '1,3p' notes.txt"),
        (B, "find . -fprint notes.txt"),
        (B, "find . -fprintf notes.txt x"),
        (B, "tree -ao notes.txt"),
        (B, "tree -o notes.txt"),
        (B, "cat a >| notes.txt"),
        (B, "cat a &> notes.txt"),
        (B, "cat a >& notes.txt"),
        (B, "cat a 1> notes.txt"),
        (B, "cat a 2> notes.txt"),
        (B, "cat a 2>> notes.txt"),
        (B, "cat a <> notes.txt"),
        (B, "cat a | tee notes.txt"),
        (B, "cat <<EOF > notes.txt\nx\nEOF"),
        (B, "echo $(cp a notes.txt)"),
        (B, "echo `cp a notes.txt`"),
        (B, "cat <(cp a notes.txt)"),
        (B, "cat a && { cp a notes.txt; }"),
        (B, "ls | xargs touch"),
        (B, "PATH=. ls"),
        (B, "jq . a.json | sponge a.json"),
        (B, "file -C -m notes.txt"),
        (B, "python --version; python x.py"),
        (B, "rg --pre ./x a"),
        (B, "rg a --pre=./x"),
        (B, "printf x > 'notes.txt'"),
        (P, "Get-Content a > notes.txt"),
        (P, "cat a | sc notes.txt"),
        (P, "gc a | % { $_ } | Out-File notes.txt"),
        (P, "Get-Content (Copy-Item a notes.txt)"),
        (P, "Get-Content $(Copy-Item a notes.txt)"),
        (P, "ls | select @{n='x';e={rm notes.txt}}"),
        (P, "ls | sort { rm notes.txt }"),
        (P, "ls *>&1 > notes.txt"),
        (P, "Write-Output x 3> notes.txt"),
        (P, "Get-Content a; Set-Content notes.txt x"),
        (P, "sort.exe a /o notes.txt"),
        (P, "'a' > notes.txt"),
        (P, "rg x --pre ./y"),
        (P, "git diff --output=notes.txt"),
        (P, "Get-Process | Stop-Process"),
        (P, "ls -OutVariable x | rm"),
    ];
    let wrong: Vec<_> = all
        .iter()
        .filter(|(s, c)| commands::plain::plain(c, *s, "").reads)
        .collect();
    assert!(wrong.is_empty(), "{wrong:#?}");
}
