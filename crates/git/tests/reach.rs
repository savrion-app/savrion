//! Git that goes to another computer: one that never answers, one whose answer is lost, and an address with a key in it.
//! The other computer is a folder or a port of this one, so nothing here can reach the internet.

mod common;
use common::*;
use git::{Net, Push, Pushed};
use protocol::{Problem, ProblemKind};
use std::io::Read;
use std::net::TcpListener;
use std::path::{Path, PathBuf};
use std::sync::mpsc::{Receiver, channel};
use std::time::{Duration, Instant};

const KEY: &str = concat!("ghp_", "Ab3dEf6hIj9kLm2nOp5qRs8tUv1wXy4zAb7d");

struct Hub {
    w: World,
    bare: PathBuf,
    trace: PathBuf,
}

/// Every test has a host of its own in the settings, so they can all run at the same time.
impl Hub {
    fn new() -> Hub {
        own_settings();
        static ONCE: std::sync::Once = std::sync::Once::new();
        ONCE.call_once(|| {
            let file = std::env::var("GIT_CONFIG_GLOBAL").unwrap();
            let temp = std::env::temp_dir().to_string_lossy().replace('\\', "/");
            let temp = temp.trim_end_matches('/');
            // Git writes down each program that it starts, with its whole command line.
            let trace = trace();
            for old in std::fs::read_dir(std::env::temp_dir()).unwrap().flatten() {
                let long_ago = |t: std::time::SystemTime| t.elapsed().is_ok_and(|e| e.as_secs() > 3600);
                let ours = old.file_name().to_string_lossy().starts_with("savrion-trace-");
                if ours && old.metadata().and_then(|m| m.modified()).is_ok_and(long_ago) {
                    let _ = std::fs::remove_dir_all(old.path());
                }
            }
            std::fs::create_dir_all(&trace).unwrap();
            let ssh = trace.join("loses.sh");
            std::fs::write(&ssh, LOSES).unwrap();
            let ssh = ssh.to_string_lossy().replace('\\', "/");
            let trace = trace.to_string_lossy().replace('\\', "/");
            let rule = format!(
                "[url \"{temp}/\"]\n\tinsteadOf = https://pool.invalid/\n\tinsteadOf = https://sam:{KEY}@pool.invalid/\n\
                 [trace2]\n\teventTarget = {trace}\n[core]\n\tsshCommand = sh '{ssh}'\n"
            );
            let before = std::fs::read_to_string(&file).unwrap();
            std::fs::write(&file, before + &rule).unwrap();
            // SAFETY: no test started a Git yet, and the others wait for this.
            unsafe { std::env::set_var("SAVRION_SILENT", "4000") };
        });
        let w = World::new();
        let bare = w.dir.path().join("pool.git");
        sh(&w.user, &["init", "-q", "--bare", "-b", "main", bare.to_str().unwrap()]);
        sh(&w.user, &["push", "-q", bare.to_str().unwrap(), "main"]);
        Hub { w, bare, trace: trace() }
    }

    fn url(&self, who: &str) -> String {
        let name = self.w.dir.path().file_name().unwrap().to_string_lossy().into_owned();
        format!("https://{who}pool.invalid/{name}/pool.git")
    }

    fn push_to(&self, c: &git::Copy, url: &str, after: Option<&str>, first: bool) -> Result<Pushed, Problem> {
        let seen = self.w.seen("t", c);
        let how = Push {
            net: &Net { gh: None, files: true },
            from: &c.start,
            seen: &seen,
            url,
            into_url: url,
            into: "main",
            branch: "fix",
            message: "Charge once",
            leave: &[],
            after,
            first,
        };
        self.w.git.push(&self.w.project, &"t".to_string(), &how)
    }

    fn push(&self, c: &git::Copy, after: Option<&str>) -> Result<Pushed, Problem> {
        self.push_to(c, &self.url(""), after, false)
    }

    /// A program on the other side that outlasts the timeout and shows that it lives.
    fn hang(&self, hook: &str) -> PathBuf {
        let beat = self.w.dir.path().join("beat");
        let to = beat.to_string_lossy().replace('\\', "/");
        write(
            &self.bare,
            &format!("hooks/{hook}"),
            format!(
                "#!/bin/sh\ni=0\nwhile [ \"$i\" -lt 600 ]; do echo x >> '{to}' || exit 1; sleep 0.1; i=$((i+1)); done\n"
            ),
        );
        beat
    }

    fn on_hub(&self, args: &[&str]) -> String {
        sh(&self.bare, args)
    }
}

fn trace() -> PathBuf {
    std::env::temp_dir().join(format!("savrion-trace-{}", std::process::id()))
}

/// It lived, and it's dead now.
fn ended(beat: &Path) {
    let size = || std::fs::metadata(beat).map_or(0, |m| m.len());
    let was = size();
    assert!(was > 0, "it never began");
    std::thread::sleep(Duration::from_millis(1500));
    assert_eq!(size(), was, "it still runs");
}

/// The commit is new on the hub. If not, the test says what came instead.
#[track_caller]
fn arrived(said: Result<Pushed, Problem>) {
    match said {
        Ok(Pushed::Done { new: true, .. }) => {}
        Ok(Pushed::Done { commit, .. }) => panic!("{commit} was there already"),
        Ok(Pushed::Theirs(t)) => panic!("{t:?}"),
        Err(p) => panic!("{p:?}"),
    }
}

/// Says when each one that came to this port is gone again. It never says a word itself.
fn silent_port() -> (u16, Receiver<()>) {
    let port = TcpListener::bind("127.0.0.1:0").unwrap();
    let (n, (tx, rx)) = (port.local_addr().unwrap().port(), channel());
    std::thread::spawn(move || {
        for mut s in port.incoming().flatten() {
            let tx = tx.clone();
            std::thread::spawn(move || {
                let mut all = [0; 4096];
                while matches!(s.read(&mut all), Ok(n) if n > 0) {}
                let _ = tx.send(());
            });
        }
    });
    (n, rx)
}

fn everything(dir: &Path, found: &mut Vec<PathBuf>) {
    for f in std::fs::read_dir(dir).into_iter().flatten().flatten() {
        match f.path().is_dir() {
            true => everything(&f.path(), found),
            false => found.push(f.path()),
        }
    }
}

/// Which files have this in them.
fn with(dir: &Path, word: &str) -> Vec<PathBuf> {
    let mut all = vec![];
    everything(dir, &mut all);
    all.retain(|f| std::fs::read(f).is_ok_and(|b| b.windows(word.len()).any(|w| w == word.as_bytes())));
    all
}

#[test]
fn a_git_that_never_gets_an_answer_ends_with_all_that_it_started() {
    let h = Hub::new();
    let c = h.w.copy("t");
    write(&c.folder, "src/a.ts", lines(&[(3, "three")]));
    let (port, gone) = silent_port();
    let began = Instant::now();
    let p = h.push_to(&c, &format!("https://127.0.0.1:{port}/tide/pool"), None, false).err().unwrap();
    assert_eq!(p.kind, ProblemKind::Offline, "{p:?}");
    assert!(p.text.contains("no answer for 4 seconds") && p.text.contains("try again"), "{}", p.text);
    assert!(began.elapsed() < Duration::from_secs(40), "{:?}", began.elapsed());
    // Windows closes the connection once the last program that has it is gone.
    gone.recv_timeout(Duration::from_secs(2)).expect("a program of Git still runs");
    // The next one gets its turn, and it works again.
    arrived(h.push(&c, None));
}

#[test]
fn a_clone_that_never_gets_an_answer_ends_too() {
    let h = Hub::new();
    let (port, gone) = silent_port();
    let into = h.w.dir.path().join("Projects");
    std::fs::create_dir(&into).unwrap();
    let go = std::sync::atomic::AtomicBool::new(false);
    let url = format!("https://sam:{KEY}@127.0.0.1:{port}/tide/pool");
    let began = Instant::now();
    let p = h.w.git.clone_into(&url, &into, &go, |_, _| {}).unwrap_err();
    assert!(p.text.contains("no answer"), "{p:?}");
    assert!(began.elapsed() < Duration::from_secs(40), "{:?}", began.elapsed());
    gone.recv_timeout(Duration::from_secs(2)).expect("a program of Git still runs");
    assert!(std::fs::read_dir(&into).unwrap().next().is_none(), "nothing stays behind");
    assert_eq!(with(&h.trace, KEY), Vec::<PathBuf>::new());
}

#[test]
fn a_push_that_hangs_ends_and_isnt_there_twice() {
    // Before the commit is on the branch, and after that. Git says nothing in both.
    for (hook, there) in [("pre-receive", false), ("post-receive", true)] {
        let h = Hub::new();
        let c = h.w.copy("t");
        write(&c.folder, "src/a.ts", lines(&[(3, "three")]));
        let beat = h.hang(hook);
        let began = Instant::now();
        let p = h.push(&c, None).err().unwrap();
        assert!(began.elapsed() < Duration::from_secs(40), "{:?}", began.elapsed());
        assert_eq!(p.kind, ProblemKind::Offline, "{p:?}");
        assert!(p.text.contains("isn't sure if your commit arrived"), "{}", p.text);
        ended(&beat);
        std::fs::remove_file(h.bare.join("hooks").join(hook)).unwrap();
        assert_eq!(h.on_hub(&["branch", "--list", "fix"]).is_empty(), !there, "{hook}");
        // Not a problem, and not a second commit.
        match h.push(&c, None) {
            Ok(Pushed::Done { commit, new }) => {
                assert_eq!((commit, new), (h.on_hub(&["rev-parse", "fix"]), !there), "{hook}")
            }
            Ok(Pushed::Theirs(t)) => panic!("{t:?}"),
            Err(p) => panic!("{hook}: {p:?}"),
        }
        assert_eq!(h.on_hub(&["rev-list", "--count", "main..fix"]), "1");
        assert!(h.push(&c, None).is_err_and(|p| p.text.contains("nothing new")));
        write(&c.folder, "src/a.ts", lines(&[(3, "three!")]));
        arrived(h.push(&c, None));
        assert_eq!(h.on_hub(&["diff", "--name-only", "main", "fix"]), "src/a.ts");
    }
}

/// The connection is gone after the commit arrived. The branch knows it, so the user never hears of a problem.
#[test]
fn a_push_whose_answer_is_lost_counts_at_once() {
    let h = Hub::new();
    let c = h.w.copy("t");
    write(&c.folder, "src/a.ts", lines(&[(3, "three")]));
    let at = h.bare.to_string_lossy().replace('\\', "/");
    match h.push_to(&c, &format!("ssh://lost.invalid/{}", at.trim_start_matches('/')), None, false) {
        Ok(Pushed::Done { commit, new: true }) => assert_eq!(commit, h.on_hub(&["rev-parse", "fix"])),
        Ok(_) => panic!(),
        Err(p) => panic!("{p:?}"),
    }
    let said = std::fs::read_to_string(h.bare.join("lost")).unwrap();
    assert_eq!(said.trim(), "lost", "the answer came after all");
    assert_eq!(h.on_hub(&["rev-list", "--count", "main..fix"]), "1");
}

/// In the place of ssh. The commit of a push arrives, but all that comes back after the first greeting is lost.
const LOSES: &str = r#"#!/bin/sh
[ "$1" = -G ] && exit 1
for last; do :; done
at=$(printf '%s' "$last" | sed "s/^[^']*'\/*\([^']*\)'.*/\1/")
case "$at" in [A-Za-z]:*) ;; *) at="/$at" ;; esac
case "$last" in
  git-receive-pack*)
    size=$(git receive-pack --advertise-refs "$at" | wc -c)
    git receive-pack "$at" | head -c "$size"
    echo lost > "$at/lost" ;;
  *) exec git upload-pack "$at" ;;
esac
"#;

/// A colleague goes on with the branch before the user presses it again. Ours is below hers, and nobody sees it as theirs.
#[test]
fn a_push_whose_answer_is_lost_and_then_someone_else_pushes() {
    for more in [false, true] {
        let h = Hub::new();
        let c = h.w.copy("t");
        write(&c.folder, "src/a.ts", lines(&[(3, "three")]));
        h.hang("post-receive");
        assert!(h.push(&c, None).is_err());
        std::fs::remove_file(h.bare.join("hooks/post-receive")).unwrap();
        let ours = h.on_hub(&["rev-parse", "fix"]);
        let hers = h.w.dir.path().join("hers");
        sh(&h.bare, &["clone", "-q", "-b", "fix", h.bare.to_str().unwrap(), hers.to_str().unwrap()]);
        write(&hers, "src/b.ts", lines(&[(1, "hers")]));
        commit_all(&hers, "Hers");
        sh(&hers, &["push", "-q", "origin", "fix"]);
        if !more {
            assert!(matches!(h.push(&c, None), Ok(Pushed::Done { commit, new: false }) if commit == ours));
            continue;
        }
        write(&c.folder, "src/a.ts", lines(&[(3, "three"), (10, "ten")]));
        let Ok(Pushed::Theirs(t)) = h.push(&c, None) else { panic!() };
        let titles: Vec<_> = t.commits.iter().map(|c| c.title.as_str()).collect();
        assert_eq!((titles, t.clash.len()), (vec!["Hers"], 0));
        arrived(h.push(&c, Some(&t.head)));
        assert_eq!(h.on_hub(&["rev-list", "--count", "main..fix"]), "3");
    }
}

/// The same for a task in the user's own folder.
#[test]
fn a_push_from_the_users_folder_whose_answer_is_lost() {
    let h = Hub::new();
    let (desk, t) = (git::Desk { key: "p".into(), top: h.w.user.clone() }, "t".to_string());
    h.w.git.sit(&desk, &t).unwrap();
    h.w.git.desk_look(&desk, Some(&t)).unwrap();
    h.w.git.desk_begin(&desk, &t, "e", &["src/a.ts".to_string()]).unwrap();
    write(&h.w.user, "src/a.ts", lines(&[(3, "three")]));
    h.w.git.desk_end(&desk, &t, "e", &["src/a.ts".to_string()]).unwrap();
    h.hang("post-receive");
    let push = || {
        h.w.git.desk_look(&desk, None).unwrap();
        let (seen, url) = (h.w.git.desk_did(&desk, &t, None).unwrap().state, h.url(""));
        let net = Net { gh: None, files: true };
        let (into, branch, message) = ("main", "fix", "Charge once");
        let (url, into_url) = (url.as_str(), url.as_str());
        let how = Push {
            net: &net,
            from: "",
            seen: &seen,
            url,
            into_url,
            into,
            branch,
            message,
            leave: &[],
            after: None,
            first: false,
        };
        h.w.git.desk_push(&desk, &h.w.project, &t, &how)
    };
    assert!(push().is_err_and(|p| p.text.contains("isn't sure")));
    std::fs::remove_file(h.bare.join("hooks/post-receive")).unwrap();
    assert!(matches!(push(), Ok(Pushed::Done { new: false, .. })));
    assert_eq!(h.on_hub(&["rev-list", "--count", "main..fix"]), "1");
    assert!(push().is_err_and(|p| p.text.contains("nothing new")));
}

#[test]
fn a_key_in_an_address_is_on_no_command_line_and_in_no_file() {
    let h = Hub::new();
    let c = h.w.copy("t");
    write(&c.folder, "src/a.ts", lines(&[(3, "three")]));
    // A whole push, to see what is kept of it.
    let url = h.url(&format!("sam:{KEY}@"));
    arrived(h.push_to(&c, &url, None, true));
    assert_eq!(with(&h.w.dir.path().join("data"), KEY), Vec::<PathBuf>::new());

    // Over https Git starts a program for it, with the address. Both ways to write a token.
    let (port, _gone) = silent_port();
    for who in [format!("sam:{KEY}"), KEY.to_string()] {
        let p = h.push_to(&c, &format!("https://{who}@127.0.0.1:{port}/tide/pool"), None, true).err().unwrap();
        assert!(!format!("{p:?}").contains(KEY), "{p:?}");
    }
    let here = format!("127.0.0.1:{port}");
    let lines = with(&h.trace, &here);
    assert!(!lines.is_empty(), "Git wrote nothing down");
    for f in &lines {
        let text = std::fs::read_to_string(f).unwrap();
        assert!(!text.contains(KEY) && !text.contains("REDACTED"), "{text}");
    }
    assert_eq!(with(&h.w.dir.path().join("data"), KEY), Vec::<PathBuf>::new());
}
