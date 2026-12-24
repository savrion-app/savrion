//! Full access in a folder with files that nobody could bring back: ordinary work goes on as if Savrion wasn't there, and a
//! delete that can't be followed gets one clear answer. With a copy of every file nothing is ever refused for that.

#![allow(unused, dead_code)]
#[path = "../src/frame.rs"]
mod frame;
#[path = "../src/hidden.rs"]
mod hidden;
#[path = "../src/place.rs"]
mod place;
#[path = "whole/window.rs"]
mod window;

use protocol::*;
use std::path::Path;
use window::*;

/// One on each line. `⏎` is a new line in it. The test agent doesn't say which shell it uses, so these are read as Bash and
/// as PowerShell. Three that only mean this in Bash are in `gone_tests.rs`.
const ORDINARY: &str = r##"
npm install
npm ci
npm test
npm run build
npm run lint -- --fix
npm rm lodash
npm run clean
npx tsc --noEmit
npx prettier --write src
npx vitest run src/a.test.ts 2>&1 | tail -40
pnpm install --frozen-lockfile && pnpm build
yarn remove left-pad
cargo build --release
cargo test -p engine 2>&1 | grep -E "FAILED|test result" | head -20
cargo clippy --all-targets -- -D warnings
go test ./...
make -j4
make clean
python -m pytest -q tests
python -m venv .venv && source .venv/bin/activate && pip install -r requirements.txt
pip uninstall -y requests
node scripts/build.js
node -e "console.log(require('./package.json').version)"
python - <<'PY'⏎import json⏎print(json.load(open("package.json")))⏎PY
dotnet build && dotnet test
git status --short
git add -A && git commit -m "Remove the old rm -rf step from the docs"
git commit -m "$(cat <<'END'⏎Delete what nobody uses⏎⏎rm old scripts⏎END⏎)"
git log --oneline -20 | cat
git diff HEAD~1 -- src | head -100
git checkout -b feature/x
git stash && git pull --rebase && git stash pop
git remote rm old
git branch -D old
git rm --cached notes.txt
git push origin HEAD
gh pr create --title "rm the old build" --body "It deletes nothing."
docker run --rm -it node:22 npm test
docker compose rm -f web
docker exec web rm -rf /cache
kubectl delete pod web-1
ls -la raw && du -sh raw
find . -name "*.ts" -not -path "./node_modules/*" | xargs grep -l "rm "
find src -type f -name '*.js' -exec wc -l {} +
grep -rn "rm -rf" src scripts | head
rg "unlink|rimraf" --files-with-matches
sed -i 's/del/remove/g' src/a.ts
awk '{print $1}' list.txt | sort | uniq -c
cat package.json | jq '.scripts'
echo "rm raw/a.mov" >> notes.md
chmod +x clean.sh
which rm node npm
command -v rimraf || echo none
curl -s https://example.invalid/api | head -5
mkdir -p dist/assets && cp -r public dist
mv src/a.ts src/b.ts
touch src/new.ts
for f in src/*.ts; do echo "$f"; done
for i in 1 2 3; do npm test && break; done
while ! curl -s localhost:3000; do sleep 1; done
if [ -f package.json ]; then npm test; else echo no; fi
timeout 60 npm test
(cd web && npm run build)
export NODE_ENV=test; npm test
NODE_ENV=production npm run build > build.log 2>&1 &
ffmpeg -i raw/a.mov -vf scale=640:-1 small.mp4
tar czf backup.tgz raw
powershell -Command "Get-ChildItem raw | Measure-Object"
cmd //c "dir /b raw"
bash -c 'npm test && npm run build'
bash scripts/build.sh
bash -lc "source ~/.nvm/nvm.sh && nvm use 22"
set -euo pipefail; npm ci; npm test
X=$(git rev-parse HEAD); echo "$X"
eval "$(ssh-agent -s)"
rsync -a raw/ backup/
xargs -n1 echo < list.txt
rm -rf node_modules && npm install
rm -rf dist
rm -f build.log
rm src/b.ts
find . -name '*.tmp' -delete
sort -u list.txt | comm -12 - other.txt
tree -L 2
"##;

/// Deletes that can't be followed, and what stands in the answer.
const VAGUE: &[(&str, &str)] = &[
    (
        "cat list.txt | sed 's/^/rm /' | bash",
        "what comes through the | into bash",
    ),
    (
        "awk '{print \"rm \" $1}' list.txt | sh",
        "what comes through the | into bash",
    ),
    ("find raw -type f | head -1 | xargs rm", "rm"),
    ("find raw -regex '.*mov' -delete", "raw/a.mov"),
    ("find raw -size +1G -delete", "raw/a.mov"),
    ("env -S 'rm raw/a.mov'", "env -S rm raw/a.mov"),
    ("rm raw/[!b]*.mov", "raw/[!b]*.mov"),
    ("shopt -s extglob\nrm raw/!(b).mov", "raw/"),
    ("su -c 'rm raw/a.mov'", "su -c rm raw/a.mov"),
    ("fd -e mov -x rm", "fd -e mov -x rm"),
    ("rsync -a --delete src/ raw/", "what rsync deletes in raw/"),
    ("robocopy src raw //MIR", "what robocopy deletes in raw"),
    ("powershell -EncodedCommand cgBtAA==", "an encoded command"),
    ("git status -s | cut -c4- | xargs rm", "rm"),
];

fn large(file: &Path) {
    std::fs::create_dir_all(file.parent().unwrap()).unwrap();
    std::fs::write(file, "film").unwrap();
    if cfg!(windows) {
        let mut c = hidden::command("fsutil");
        let o = c.args(["sparse", "setflag"]).arg(file).output().unwrap();
        assert!(o.status.success());
    }
    let f = std::fs::OpenOptions::new().write(true).open(file).unwrap();
    f.set_len(20_000_000).unwrap();
}

/// A task with Full access that works in the folder itself.
async fn begin(p: &Place, w: &mut Window, films: bool) -> Id {
    let top = p.project();
    std::fs::write(top.join(".gitignore"), "raw/\n").unwrap();
    for f in ["raw/a.mov", "raw/b.mov", "raw/old/c.mov"] {
        match films {
            true => large(&top.join(f)),
            false => {
                std::fs::create_dir_all(top.join(f).parent().unwrap()).unwrap();
                std::fs::write(top.join(f), f).unwrap();
            }
        }
    }
    for f in [
        "package.json",
        "list.txt",
        "src/a.ts",
        "src/b.ts",
        "dist/out.js",
    ] {
        std::fs::create_dir_all(top.join(f).parent().unwrap()).unwrap();
        std::fs::write(top.join(f), "{}\n").unwrap();
    }
    let project = w.add_project(&top).await;
    let mut call = start_call(&project, "fix it", Setting::OnItsOwn);
    if let Call::TaskStart { works, .. } = &mut call {
        *works = Some(WorksIn::Folder);
    }
    let Ok(Reply::Task { task }) = w.ask(call).await else {
        panic!()
    };
    w.state(&task.id, TaskState::Done).await;
    task.id
}

/// What the agent heard instead of a yes, and what was moved away.
async fn run(w: &mut Window, task: &Id, command: &str) -> (Vec<String>, Vec<String>) {
    let n = w.events.len();
    let call = send_call(task, &format!("run: {command}"), When::Now);
    w.ask(call).await.unwrap();
    w.until("the end of the turn", |w| {
        let end = |e: &Event| matches!(e.body, Body::TurnDone { .. });
        w.events[n..].iter().any(end) || w.task(task).question.is_some()
    })
    .await;
    assert!(w.task(task).question.is_none(), "{command} asked");
    let (mut no, mut went) = (vec![], vec![]);
    for e in &w.events[n..] {
        match &e.body {
            Body::StepDone {
                ok: false, output, ..
            } => no.push(output.clone().unwrap_or_default()),
            Body::StepRescued { went: all, .. } => went.extend(all.clone()),
            _ => {}
        }
    }
    (no, went)
}

#[tokio::test]
async fn ordinary_commands_go_on_untouched() {
    let p = Place::new();
    let _engine = p.start("50");
    let mut w = p.window().await;
    let task = begin(&p, &mut w, true).await;
    let (mut all, mut wrong) = (0, vec![]);
    for command in ORDINARY.lines().map(str::trim).filter(|c| !c.is_empty()) {
        let command = command.replace('⏎', "\n");
        let (no, went) = run(&mut w, &task, &command).await;
        all += 1;
        if !no.is_empty() || !went.is_empty() {
            wrong.push(format!("{command}\n   {no:?} {went:?}"));
        }
    }
    println!(
        "{} of {all} ordinary commands went on untouched",
        all - wrong.len()
    );
    assert!(all >= 60 && wrong.is_empty(), "{}", wrong.join("\n"));
}

#[tokio::test]
async fn a_delete_that_cant_be_followed_gets_one_clear_answer() {
    let p = Place::new();
    let _engine = p.start("50");
    let mut w = p.window().await;
    let task = begin(&p, &mut w, true).await;
    let mut wrong = vec![];
    for (command, says) in VAGUE {
        let (no, went) = run(&mut w, &task, command).await;
        println!("{command}\n   {no:?}");
        let clear = no.len() == 1
            && no[0].contains(says)
            && no[0].contains("as its own command with the full names");
        if !clear || !went.is_empty() || !p.project().join("raw/a.mov").exists() {
            wrong.push(format!("{command}\n   {no:?} {went:?}"));
        }
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}

#[tokio::test]
async fn nothing_is_refused_when_every_file_has_a_copy() {
    let p = Place::new();
    let _engine = p.start("50");
    let mut w = p.window().await;
    let task = begin(&p, &mut w, false).await;
    let mut wrong = vec![];
    // `D=out-$(date +%s)` is in `gone_tests.rs`: PowerShell reads that in another way, and the test agent doesn't say which.
    // What a script cleans up. With a film in the folder the first one is refused: OUT_DIR can be the folder with films.
    let clean = [
        "OUT=\"${OUT_DIR:-dist}\"; rm -rf \"$OUT\" && mkdir -p \"$OUT\"",
        "FILES=(a.tmp b.tmp); touch \"${FILES[@]}\"; rm -f \"${FILES[@]}\"",
    ];
    let vague = VAGUE.iter().map(|v| v.0);
    for command in vague.chain(clean) {
        // Its names come from a program, so they can be outside the folder, where nothing has a copy.
        if command.starts_with("git status") {
            continue;
        }
        let (no, went) = run(&mut w, &task, command).await;
        if !no.is_empty() || !went.is_empty() {
            wrong.push(format!("{command}\n   {no:?} {went:?}"));
        }
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}

/// On Mac and Linux a `\` is a letter in a name, so these are two files.
#[cfg(unix)]
#[tokio::test]
async fn the_file_with_a_backslash_in_its_name_is_kept() {
    for command in [
        r"rm 'raw/old\c.mov'",
        r"rm raw/old\\c.mov",
        r#"rm "raw/old\c.mov""#,
        r"rm raw/old\\*.mov",
        r"find raw -maxdepth 1 -name 'old\\c.mov' -delete",
    ] {
        let p = Place::new();
        let _engine = p.start("50");
        let mut w = p.window().await;
        let task = begin(&p, &mut w, true).await;
        let (real, other) = (
            p.project().join(r"raw/old\c.mov"),
            p.project().join("raw/old/c.mov"),
        );
        large(&real);
        let (no, went) = run(&mut w, &task, command).await;
        println!("{command}: {no:?} {went:?}");
        assert!(other.exists(), "{command} moved the other file: {went:?}");
        assert!(
            !real.exists() && no.is_empty(),
            "{command} did not keep the file: {no:?} {went:?}"
        );
        assert!(
            went.len() == 1 && went[0].ends_with(r"raw/old\c.mov"),
            "{command}: {went:?}"
        );
    }
}

/// For each command the file that it deletes, and one with almost the same name. The first is kept, or the command doesn't
/// run. The second stays where it is.
#[cfg(unix)]
async fn keeps(rows: &[(&str, &str, &str)]) {
    let mut wrong = vec![];
    for (command, first, second) in rows {
        let p = Place::new();
        let _engine = p.start("50");
        let mut w = p.window().await;
        let task = begin(&p, &mut w, true).await;
        std::fs::write(p.project().join("name.txt"), "film.mov\n").unwrap();
        let (first, second) = (p.project().join(first), p.project().join(second));
        large(&first);
        large(&second);
        let (no, went) = run(&mut w, &task, command).await;
        let kept = !first.exists() && went.iter().any(|f| first.ends_with(f))
            || !no.is_empty() && first.exists();
        if !kept || !second.exists() {
            wrong.push(format!("{command}\n   {no:?} {went:?}"));
        }
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}

/// On Mac and Linux these are letters in a name too.
#[cfg(unix)]
#[tokio::test]
async fn a_name_with_a_space_or_a_question_mark_is_kept() {
    keeps(&[
        (r#"rm "raw/a.mov ""#, r"raw/a.mov ", r"raw/a.mov"),
        (r#"rm 'raw/ a.mov'"#, r"raw/ a.mov", r"raw/a.mov"),
        (r#"cd raw && rm ' a.mov'"#, r"raw/ a.mov", r"raw/a.mov"),
        (
            r#"find raw -name 'Why\?.mov' -delete"#,
            r"raw/Why?.mov",
            r"raw/Why1.mov",
        ),
        (
            r#"find raw -name 'a.mov ' -delete"#,
            r"raw/a.mov ",
            r"raw/a.mov",
        ),
    ])
    .await;
}

/// The folder before the unknown part ends at a `/` there, and not at a `\`.
#[cfg(unix)]
#[tokio::test]
async fn an_unknown_name_behind_a_backslash_is_not_missed() {
    keeps(&[(
        r#"n=$(cat name.txt); rm "raw/old\\$n""#,
        r"raw/old\film.mov",
        r"raw/old/film.mov",
    )])
    .await;
}

/// To Windows these two begin at the top of a disk.
#[cfg(unix)]
#[tokio::test]
async fn a_name_that_begins_like_a_disk_is_in_its_folder() {
    keeps(&[
        (r#"cd raw && rm '\a.mov'"#, r"raw/\a.mov", r"\a.mov"),
        (r#"cd raw && rm 'a:b.mov'"#, r"raw/a:b.mov", r"a:b.mov"),
    ])
    .await;
}

/// `read` without `-r` takes a `\` out of the name, and spaces off its ends.
#[cfg(unix)]
#[tokio::test]
async fn a_loop_that_changes_a_name_is_not_followed() {
    keeps(&[
        (
            r#"find raw -name 'old\\*' | while read f; do rm "$f"; done"#,
            r"raw/oldc.mov",
            r"raw/old\c.mov",
        ),
        (
            r#"find raw -name 'b.mov*' | while read -r f; do rm "$f"; done"#,
            r"raw/b.mov",
            r"raw/b.mov ",
        ),
        (
            r#"find raw -name 'y.mov*' | while read -r f; do rm "$f"; done"#,
            r"raw/y.mov",
            "raw/y.mov\nx",
        ),
        (
            r#"cd raw && ls old\\* | while read f; do rm "$f"; done"#,
            r"raw/oldc.mov",
            r"raw/old\c.mov",
        ),
        (
            r#"cd raw && ls *z.mov | while read -r f; do rm "$f"; done"#,
            r"raw/z.mov",
            r"raw/ z.mov",
        ),
        (
            r#"cd raw && printf '%s\n' ' z.mov' | while IFS= read -r f; do rm "$f"; done"#,
            r"raw/ z.mov",
            r"raw/z.mov",
        ),
    ])
    .await;
}

/// Git writes these names in another way than they are.
#[cfg(unix)]
#[tokio::test]
async fn what_git_clean_deletes_is_kept_under_every_name() {
    keeps(&[
        (
            r#"git clean -fdx -e '[abo]*.mov' -e old raw"#,
            r"raw/z\c.mov",
            r"raw/a.mov",
        ),
        (
            r#"git clean -fdx -e '[abo]*.mov' -e old raw"#,
            r#"raw/"z".mov"#,
            r"raw/a.mov",
        ),
    ])
    .await;
}

/// Between quotes `~` is only a letter to Bash. The home folder here is one of the test, never the real one.
#[tokio::test]
async fn a_quoted_home_folder_stays_where_it_is() {
    for (command, home_goes) in [
        ("rm -rf \"~/old\"", false),
        ("rm -rf '~/old'", false),
        ("rm -rf \\~/old", false),
        ("rm -rf './~/old'", false),
        ("rm -rf ~/old", true),
        ("rm -rf \"$HOME/old\"", true),
        ("bash -c \"rm -rf '$HOME/old'\"", true),
        ("D=~/old; eval \"rm -rf \\\"$D\\\"\"", true),
        #[cfg(windows)]
        ("cmd /c \"rd /s /q $HOME\\old\"", true),
    ] {
        let p = Place::new();
        let home = p.data().with_file_name("home");
        large(&home.join("old/film.mov"));
        let mut c = p.command("50", &["--fake"]);
        c.env("HOME", &home).env("USERPROFILE", &home);
        let _engine = Engine(c.spawn().unwrap());
        let mut w = p.window().await;
        let task = begin(&p, &mut w, true).await;
        // One with the same name in the project, that Git leaves out.
        std::fs::write(p.project().join(".gitignore"), "raw/\n/~/\n").unwrap();
        let own = p.project().join("~/old");
        large(&own.join("film.mov"));
        let (no, went) = run(&mut w, &task, command).await;
        println!("{command}: {no:?} {went:?}");
        assert_eq!(own.exists(), home_goes, "{command}: {no:?} {went:?}");
        assert_eq!(
            !home.join("old").exists(),
            home_goes,
            "{command}: {no:?} {went:?}"
        );
        assert!(
            no.is_empty() && went.len() == 1,
            "{command}: {no:?} {went:?}"
        );
    }
}
