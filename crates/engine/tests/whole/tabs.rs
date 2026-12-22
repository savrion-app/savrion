//! The Files and Terminal tabs: the real engine, real folders and a real shell, hidden.

use crate::window::*;
use protocol::*;
use std::fs;
#[cfg(windows)]
use std::path::Path;
use std::path::PathBuf;
#[cfg(windows)]
use std::time::{Duration, Instant};
#[cfg(windows)]
use tokio::time::sleep;

/// A finished task, and its copy.
pub async fn ready(p: &Place, w: &mut Window) -> (Id, PathBuf) {
    let project = w.add_project(&p.project()).await;
    let task = w.start_task(&project, "fix it", Setting::AskMe).await;
    w.allow_all(&task, TaskState::Ready).await;
    let copy = p.data().join("copies").join(&task);
    assert!(copy.is_dir());
    (task, copy)
}

async fn tree(w: &mut Window, task: &Id, folder: &str) -> Result<Vec<TreeEntry>, Problem> {
    let (task, folder) = (task.clone(), folder.to_string());
    let want = folder.clone();
    match w.ask(Call::TaskTree { task, folder }).await? {
        Reply::Tree { folder, entries } if folder == want => Ok(entries),
        other => panic!("{other:?}"),
    }
}

fn names(entries: &[TreeEntry]) -> Vec<&str> {
    entries.iter().map(|e| e.name.as_str()).collect()
}

/// How many lists came for a folder, and the names in the last one.
fn pushed(w: &Window, task: &Id, folder: &str) -> (usize, Vec<String>) {
    let got = w.folders.get(&(task.clone(), folder.to_string()));
    got.map_or((0, vec![]), |(entries, n)| {
        (*n, entries.iter().map(|e| e.name.clone()).collect())
    })
}

/// Links need a right that tests may not have. A junction doesn't.
#[cfg(windows)]
fn junction(to: &Path, at: &Path) {
    let mut c = crate::hidden::command("cmd");
    let out = c.args(["/c", "mklink", "/J"]).arg(at).arg(to).output();
    assert!(out.unwrap().status.success());
}

async fn watch(w: &mut Window, task: &Id, path: &str) -> Result<Option<FileAt>, Problem> {
    let (task, path) = (task.clone(), path.to_string());
    match w.ask(Call::TaskFileWatch { task, path }).await? {
        Reply::FileAt { at } => Ok(at),
        other => panic!("{other:?}"),
    }
}

/// The file that is open is written again by a program that Savrion doesn't know of, and its folder was never opened.
#[tokio::test]
async fn an_open_file_says_when_it_was_written_again() {
    let p = Place::new();
    let _engine = p.start("50");
    let (mut w, mut other) = (p.window().await, p.window().await);
    let (task, copy) = ready(&p, &mut w).await;
    fs::create_dir_all(copy.join("docs")).unwrap();
    let file = copy.join("docs/report.pdf");
    fs::write(&file, "one").unwrap();
    let path = "docs/report.pdf";
    let key = (task.clone(), path.to_string());
    let came = |w: &Window| w.files_at.get(&key).cloned().unwrap_or_default();

    let was = watch(&mut w, &task, path).await.unwrap().unwrap();
    assert_eq!(was.size, 3);
    assert_eq!(
        watch(&mut other, &task, path).await.unwrap(),
        Some(was.clone())
    );
    fs::write(&file, "two").unwrap();
    w.until("the new version", |w| came(w).len() == 1).await;
    other.until("the new version", |w| came(w).len() == 1).await;
    let now = came(&w)[0].clone().unwrap();
    assert!(now.size == 3 && now.time != was.time);

    // One window closes it. The other one still hears of it, also when it goes.
    let close = Call::TaskFileClose {
        task: task.clone(),
        path: path.into(),
    };
    w.ask(close).await.unwrap();
    fs::remove_file(&file).unwrap();
    other
        .until("it went", |w| came(w).last() == Some(&None))
        .await;
    assert_eq!(came(&w).len(), 1);
    // What may not be read can't be watched either.
    fs::write(copy.join(".env"), "A=1").unwrap();
    for no in [".env", "../x", ".git"] {
        assert!(watch(&mut w, &task, no).await.is_err(), "{no}");
    }
}

#[tokio::test]
async fn the_files_tab_shows_a_folder_at_a_time_and_what_changes() {
    let p = Place::new();
    fs::write(p.project().join(".gitignore"), "node_modules/\n*.log\n").unwrap();
    p.git(&["add", "-A"]);
    p.git(&["commit", "-qm", "ignore"]);
    let _engine = p.start("50");
    let (mut w, mut other) = (p.window().await, p.window().await);
    let nobody = "01ARZ3NDEKTSV4RRFFQ69G5FAV".to_string();
    assert!(tree(&mut w, &nobody, "").await.is_err());
    assert!(tree(&mut w, &"../x".to_string(), "").await.is_err());
    let (task, copy) = ready(&p, &mut w).await;
    fs::create_dir_all(copy.join("node_modules/left-pad")).unwrap();
    fs::write(copy.join("debug.log"), "12").unwrap();

    let top = tree(&mut w, &task, "").await.unwrap();
    let want = [
        "node_modules",
        "src",
        "test",
        ".gitattributes",
        ".gitignore",
        "debug.log",
        "package.json",
    ];
    assert_eq!(names(&top), want);
    let marked: Vec<&str> = top
        .iter()
        .filter(|e| e.ignored)
        .map(|e| e.name.as_str())
        .collect();
    assert_eq!(marked, ["node_modules", "debug.log"]);
    let log = top.iter().find(|e| e.name == "debug.log").unwrap();
    assert_eq!((log.folder, log.link, log.size), (false, false, Some(2)));
    assert_eq!(
        names(&tree(&mut w, &task, "src").await.unwrap()),
        ["cart.js"]
    );
    assert_eq!(
        names(&tree(&mut other, &task, "src").await.unwrap()),
        ["cart.js"]
    );

    // A file from a program that Savrion doesn't know of, such as an editor.
    fs::write(copy.join("src/new.js"), "1").unwrap();
    let there = |w: &Window| pushed(w, &task, "src").1 == ["cart.js", "new.js"];
    w.until("the new file", there).await;
    other.until("the new file", there).await;
    // Nothing for a folder that nobody opened, and nothing for one that stayed as it was.
    fs::write(copy.join("node_modules/left-pad/x.js"), "1").unwrap();
    // The first window folds it. The other one still hears of it.
    let folder = "src".to_string();
    let close = Call::TaskTreeClose {
        task: task.clone(),
        folder,
    };
    w.ask(close).await.unwrap();
    let before = pushed(&w, &task, "src").0;
    fs::remove_file(copy.join("src/new.js")).unwrap();
    other
        .until("the file went", |w| {
            pushed(w, &task, "src").1 == ["cart.js"]
        })
        .await;
    let chat = w.task(&task).chat.clone();
    w.ask(Call::ChatRead {
        chat,
        before: None,
        limit: 1,
        helper: None,
        main: false,
    })
    .await
    .unwrap();
    assert_eq!(pushed(&w, &task, "src").0, before);
    assert_eq!(
        (pushed(&w, &task, "").0, pushed(&w, &task, "node_modules").0),
        (0, 0)
    );
    // A folder that goes away is empty.
    fs::remove_dir_all(copy.join("src")).unwrap();
    other
        .until("the folder went", |w| pushed(w, &task, "src").1.is_empty())
        .await;

    // A step of the agent shows soon.
    tree(&mut w, &task, "src").await.unwrap_err();
    w.ask(Call::TaskRestore {
        task: task.clone(),
        commit: first_snapshot(&w),
    })
    .await
    .unwrap();
    other
        .until("the folder is back", |w| {
            pushed(w, &task, "src").1 == ["cart.js"]
        })
        .await;
}

fn first_snapshot(w: &Window) -> String {
    let found = w.events.iter().find_map(|e| match &e.body {
        Body::Snapshot { commit } => Some(commit.clone()),
        _ => None,
    });
    found.unwrap()
}

/// Nothing that a window sends, and nothing that an agent leaves in the copy, opens another folder.
#[cfg(windows)]
#[tokio::test]
async fn the_files_tab_never_leaves_the_copy() {
    let p = Place::new();
    let _engine = p.start("50");
    let mut w = p.window().await;
    let (task, copy) = ready(&p, &mut w).await;
    let (project, data) = (p.project(), p.data());
    junction(&project, &copy.join("away"));
    junction(&copy.join(".git"), &copy.join("hidden"));
    junction(&copy.join("src"), &copy.join("within"));
    let top = tree(&mut w, &task, "").await.unwrap();
    assert!(!names(&top).contains(&".git"));
    for link in ["away", "hidden", "within"] {
        let l = top.iter().find(|e| e.name == link).unwrap();
        assert!(l.link && !l.folder, "{l:?}");
    }
    let (project, data) = (project.to_string_lossy(), data.to_string_lossy());
    let odd = [
        "..",
        "../..",
        "src/../..",
        "/",
        "\\",
        "C:\\",
        "C:/",
        "C:",
        &project,
        &data,
        "\\\\localhost\\c$",
        "//localhost/c$",
        "\\\\?\\C:\\",
        "\\\\.\\C:\\",
        ".git",
        ".GIT",
        ".git/objects",
        "GIT~1",
        ".git.",
        ".git ",
        ".git::$INDEX_ALLOCATION",
        "src::$INDEX_ALLOCATION",
        "src:x",
        "package.json",
        "away",
        "away/src",
        "hidden",
        "hidden/objects",
        "within",
        "NUL",
        "CON",
        "~",
        "src/",
        "src\\..\\..",
    ];
    for folder in odd {
        let got = tree(&mut w, &task, folder).await;
        assert!(got.is_err(), "{folder:?}: {got:?}");
    }
}

/// One folder with 20,000 files and 80,000 more in others.
#[cfg(windows)]
#[tokio::test(flavor = "multi_thread")]
#[ignore = "makes 100,000 files, and measures"]
async fn a_hundred_thousand_files() {
    let p = Place::new();
    let _engine = p.start("50");
    let mut w = p.window().await;
    let (task, copy) = ready(&p, &mut w).await;
    fs::write(copy.join(".gitignore"), "node_modules/\nfile-7.js\n").unwrap();
    let began = Instant::now();
    std::thread::scope(|s| {
        for t in 0..8 {
            let copy = &copy;
            s.spawn(move || {
                for d in (0..80).filter(|d| d % 8 == t) {
                    let dir = copy.join(format!("node_modules/package-{d}"));
                    fs::create_dir_all(&dir).unwrap();
                    (0..1000)
                        .for_each(|i| fs::write(dir.join(format!("file-{i}.js")), "").unwrap());
                }
                let dir = copy.join("flat");
                fs::create_dir_all(&dir).unwrap();
                (0..20_000)
                    .filter(|i| i % 8 == t)
                    .for_each(|i| fs::write(dir.join(format!("file-{i}.js")), "").unwrap());
            });
        }
    });
    println!("making them: {:?}", began.elapsed());
    for (folder, many) in [
        // Four folders and three files.
        ("", 7),
        ("node_modules", 80),
        ("node_modules/package-7", 1000),
        ("flat", 20_000),
    ] {
        let began = Instant::now();
        let n = tree(&mut w, &task, folder).await.unwrap().len();
        println!("{folder:?}: {n} names in {:?}", began.elapsed());
        assert_eq!(n, many);
        assert!(began.elapsed() < Duration::from_secs(3));
    }
    // So many names come without the marks of Git, and those follow.
    let began = Instant::now();
    w.until("the marks", |w| pushed(w, &task, "flat").0 > 0)
        .await;
    println!("the marks of 20,000 names: {:?}", began.elapsed());
    let (entries, _) = &w.folders[&(task.clone(), "flat".to_string())];
    let marked = entries.iter().filter(|e| e.ignored);
    assert_eq!(marked.map(|e| &e.name).collect::<Vec<_>>(), ["file-7.js"]);
    assert_eq!(entries.len(), 20_000);
    // Others don't wait for it, also while Git makes a snapshot of all those files.
    let mut other = p.window().await;
    let (t, files) = (
        task.clone(),
        Call::TaskFiles {
            task: task.clone(),
            from: None,
        },
    );
    w.send(90_000, files).await;
    let mut slowest = Duration::ZERO;
    for _ in 0..20 {
        let began = Instant::now();
        assert_eq!(
            tree(&mut other, &t, "node_modules").await.unwrap().len(),
            80
        );
        slowest = slowest.max(began.elapsed());
    }
    let done = w.replies.contains_key(&90_000);
    println!("the slowest of 20 during a count of all files: {slowest:?}, done: {done}");
    assert!(slowest < Duration::from_secs(2));
}

// ---------- terminals

#[cfg(windows)]
mod terminals {
    use super::*;

    fn start(p: &Place, shell: &str, idle: &str) -> Engine {
        let mut c = p.command("50", &["--fake", "--idle", idle]);
        Engine(c.env("SAVRION_SHELL", shell).spawn().unwrap())
    }

    async fn open(w: &mut Window, task: &Id) -> Id {
        let (cols, rows) = (200, 30);
        let call = Call::TermOpen {
            task: task.clone(),
            cols,
            rows,
            runs: false,
        };
        match w.ask(call).await {
            Ok(Reply::Term { term }) => {
                assert!(term.alive && term.task == *task && (term.cols, term.rows) == (cols, rows));
                attach(w, &term.id).await;
                term.id
            }
            other => panic!("{other:?}"),
        }
    }

    /// The text so far. `output` then only has what belongs to it.
    async fn attach(w: &mut Window, term: &Id) -> String {
        match w.ask(Call::TermAttach { term: term.clone() }).await {
            Ok(Reply::TermText { at, data }) => {
                w.output.retain(|(t, ..)| t != term);
                w.output.push((term.clone(), at, data.clone()));
                data
            }
            other => panic!("{other:?}"),
        }
    }

    fn shown(w: &Window, term: &Id) -> String {
        let pieces = w.output.iter().filter(|(t, ..)| t == term);
        pieces.map(|(.., text)| text.as_str()).collect()
    }

    /// Where the output ends that came so far.
    fn place(w: &Window, term: &Id) -> u64 {
        let last = w.output.iter().rfind(|(t, ..)| t == term).unwrap();
        last.1 + last.2.len() as u64
    }

    /// Draws what comes, like the window does, until the text has this.
    async fn see(w: &mut Window, term: &Id, what: &str) {
        let began = Instant::now();
        let mut drawn = 0;
        while !shown(w, term).contains(what) {
            assert!(
                began.elapsed() < Duration::from_secs(40),
                "{what} never came: {}",
                shown(w, term)
            );
            let at = place(w, term);
            if at > drawn {
                drawn = at;
                w.ask(Call::TermAck {
                    term: term.clone(),
                    at,
                })
                .await
                .unwrap();
            } else {
                let heard = tokio::time::timeout(Duration::from_secs(20), w.hear()).await;
                assert!(heard.is_ok(), "{what} never came: {:?}", shown(w, term));
            }
        }
    }

    async fn type_in(w: &mut Window, term: &Id, data: &str) {
        let (term, data) = (term.clone(), data.to_string());
        assert_eq!(w.ask(Call::TermInput { term, data }).await, Ok(Reply::Done));
    }

    /// A program in the background that writes in a file as long as it lives.
    fn beats(p: &Place) -> (PathBuf, String) {
        let file = p
            .project()
            .parent()
            .unwrap()
            .join(format!("beat-{}", crate::time::new_id()));
        let each = format!("@(echo x>>{} & ping -n 2 127.0.0.1 >nul)", file.display());
        (
            file,
            format!("start /b cmd /c \"for /l %i in (1,0,2) do {each}\"\r"),
        )
    }

    async fn alive(file: &Path) -> bool {
        let size = || fs::metadata(file).map_or(0, |m| m.len());
        let was = size();
        for _ in 0..30 {
            sleep(Duration::from_millis(100)).await;
            if size() != was {
                return true;
            }
        }
        false
    }

    /// Every console or terminal window that can be seen.
    fn windows_seen() -> usize {
        use windows_sys::Win32::UI::WindowsAndMessaging::*;
        unsafe extern "system" fn each(window: *mut std::ffi::c_void, all: isize) -> i32 {
            let mut name = [0u16; 256];
            // SAFETY: `all` is the count below, which lives until EnumWindows returns.
            unsafe {
                let n = GetClassNameW(window, name.as_mut_ptr(), 256) as usize;
                let name = String::from_utf16_lossy(&name[..n]);
                let known = [
                    "ConsoleWindowClass",
                    "CASCADIA_HOSTING_WINDOW_CLASS",
                    "PseudoConsoleWindow",
                ];
                if IsWindowVisible(window) != 0 && known.contains(&&*name) {
                    *(all as *mut usize) += 1;
                }
            }
            1
        }
        let mut all = 0usize;
        // SAFETY: the count outlives the call.
        unsafe { EnumWindows(Some(each), &raw mut all as isize) };
        all
    }

    #[tokio::test]
    async fn a_terminal_runs_in_the_copy_and_shows_no_window() {
        let before = windows_seen();
        let p = Place::new();
        fs::write(p.project().join(".env"), "API_KEY=sk_live_terminal01\n").unwrap();
        let _engine = start(&p, "cmd", "60");
        let (mut w, mut other) = (p.window().await, p.window().await);
        let (task, copy) = ready(&p, &mut w).await;
        assert!(w.terms.is_empty(), "only a click opens one");
        let files = Call::TaskFiles {
            task: task.clone(),
            from: None,
        };
        w.ask(files.clone()).await.unwrap();
        tree(&mut w, &task, "").await.unwrap();

        let term = open(&mut w, &task).await;
        assert_eq!(w.terms[&term].shell, "Command Prompt");
        see(&mut w, &term, &format!("{}>", copy.display())).await;
        // Many small pieces, sent without waiting for a reply, keep their order.
        for (i, c) in "echo ab^cdefghij^klmnop\r".chars().enumerate() {
            let data = c.to_string();
            w.send(
                70_000 + i as u64,
                Call::TermInput {
                    term: term.clone(),
                    data,
                },
            )
            .await;
        }
        see(&mut w, &term, "abcdefghijklmnop").await;

        // A value of `.env` doesn't show. Nothing that shows here is in our files, where the chats are.
        type_in(&mut w, &term, "echo sk_live_^terminal01 end^mark\r").await;
        see(&mut w, &term, "[hidden: API_KEY] endmark").await;
        assert!(!shown(&w, &term).contains("sk_live_terminal01"));
        let mut todo = vec![p.data()];
        while let Some(dir) = todo.pop() {
            for f in fs::read_dir(dir).unwrap().flatten() {
                if f.path().is_dir() {
                    todo.push(f.path());
                } else if let Ok(bytes) = fs::read(f.path()) {
                    let has = bytes.windows(7).any(|b| b == b"endmark");
                    assert!(!has, "{}", f.path().display());
                }
            }
        }

        // A file that a command makes shows in the tree, and the changes are counted again.
        type_in(&mut w, &term, "echo made> made.txt\r").await;
        w.until("the file in the tree", |w| {
            pushed(w, &task, "").1.contains(&"made.txt".into())
        })
        .await;
        let Ok(Reply::Files { files, .. }) = w.ask(files).await else {
            panic!()
        };
        assert!(files.iter().any(|f| f.path == "made.txt"), "{files:?}");

        // The size reaches the programs in it, and every window.
        let resize = |cols, rows| Call::TermResize {
            term: term.clone(),
            cols,
            rows,
        };
        w.ask(resize(93, 27)).await.unwrap();
        type_in(&mut w, &term, "mode con\r").await;
        see(&mut w, &term, "93").await;
        other
            .until("the new size", |w| {
                w.terms
                    .get(&term)
                    .is_some_and(|t| (t.cols, t.rows) == (93, 27))
            })
            .await;
        w.ask(resize(0, u16::MAX)).await.unwrap();
        w.ask(resize(200, 30)).await.unwrap();

        // Ctrl+C ends the program and not the shell.
        type_in(&mut w, &term, "ping -t 127.0.0.1\r").await;
        see(&mut w, &term, "TTL=").await;
        type_in(&mut w, &term, "\x03").await;
        type_in(&mut w, &term, "echo after^wards\r").await;
        see(&mut w, &term, "afterwards").await;
        assert_eq!(windows_seen(), before, "a console window showed");

        // Another window gets it whole.
        assert!(attach(&mut other, &term).await.contains("afterwards"));
        type_in(&mut other, &term, "exit 7\r").await;
        w.until("the end", |w| w.terms.get(&term).is_some_and(|t| !t.alive))
            .await;
        assert_eq!(w.terms[&term].code, Some(7));
        let (id, data) = (term.clone(), "x".into());
        assert!(w.ask(Call::TermInput { term: id, data }).await.is_err());
        assert!(
            attach(&mut w, &term).await.contains("afterwards"),
            "its text stays"
        );
        w.ask(resize(100, 30)).await.unwrap();
        let close = Call::TermClose { term: term.clone() };
        w.ask(close.clone()).await.unwrap();
        w.until("it's gone", |w| w.terms.is_empty()).await;
        for call in [
            close,
            resize(80, 30),
            Call::TermAttach { term: term.clone() },
            Call::TermAck { term, at: 0 },
        ] {
            assert!(w.ask(call).await.is_err());
        }
        assert_eq!(windows_seen(), before, "a console window showed");
    }

    #[tokio::test]
    async fn powershell_works_too() {
        let before = windows_seen();
        let p = Place::new();
        // Without the user's profile and history.
        let _engine = start(&p, "powershell-plain", "60");
        let mut w = p.window().await;
        let (task, copy) = ready(&p, &mut w).await;
        let term = open(&mut w, &task).await;
        assert_eq!(w.terms[&term].shell, "PowerShell");
        // PowerShell expands short names in TEMP. Its prompt omits the
        // extended path prefix and .NET counts UTF-16 code units.
        let full = copy.canonicalize().unwrap();
        let full = full.to_str().unwrap();
        let prompt = match full.strip_prefix(r"\\?\UNC\") {
            Some(rest) => format!(r"\\{rest}"),
            None => full.strip_prefix(r"\\?\").unwrap_or(full).to_owned(),
        };
        see(&mut w, &term, &format!("PS {prompt}>")).await;
        type_in(
            &mut w,
            &term,
            "'one' + 'two'; (Get-Location).Path.Length; $Host.UI.RawUI.WindowSize.Width + 1\r",
        )
        .await;
        see(&mut w, &term, "onetwo").await;
        see(&mut w, &term, &prompt.encode_utf16().count().to_string()).await;
        see(&mut w, &term, "201").await;
        type_in(
            &mut w,
            &term,
            "'go' + 'ing'; while (1) { Start-Sleep -Milliseconds 50 }\r",
        )
        .await;
        see(&mut w, &term, "going").await;
        let at = place(&w, &term);
        w.output = vec![(term.clone(), at, String::new())];
        type_in(&mut w, &term, "\x03").await;
        // PowerShell throws away what is typed until it has stopped.
        see(&mut w, &term, "PS ").await;
        type_in(&mut w, &term, "'after' + 'wards'\r").await;
        see(&mut w, &term, "afterwards").await;
        assert_eq!(windows_seen(), before, "a console window showed");
    }

    /// The agent reads it after a yes, without the keys, and the chat has what it got.
    #[tokio::test]
    async fn an_agent_reads_your_terminal_when_you_allow_it() {
        let p = Place::new();
        fs::write(p.project().join(".env"), "API_KEY=sk_live_terminal01\n").unwrap();
        let _engine = start(&p, "cmd", "60");
        let mut w = p.window().await;
        let (task, _) = ready(&p, &mut w).await;
        let looks = async |w: &mut Window, answer: &str| {
            let before = w.chat(&task).await.len();
            let text = r#"page: {"do":"terminal"}"#;
            w.ask(send_call(&task, text, When::Now)).await.unwrap();
            w.until("the question", |w| w.task(&task).question.is_some())
                .await;
            let q = w.task(&task).question.clone().unwrap();
            assert_eq!(q.parts[0].title, "Read what is in your terminal?");
            let answers: Vec<&str> = q.parts[0].answers.iter().map(|a| a.id.as_str()).collect();
            assert_eq!(answers, ["allow", "deny"], "never from now on");
            w.answer(&task, &q.id, answer).await.unwrap().unwrap();
            let done = |w: &Window| {
                let t = w.task(&task);
                t.question.is_none() && matches!(t.state, TaskState::Ready | TaskState::Answered)
            };
            w.until("the end", done).await;
            assert!(w.pages.is_empty(), "a window isn't asked for it");
            let chat = w.chat(&task).await;
            let done = chat[before..].iter().find_map(|e| match &e.body {
                Body::StepDone {
                    step, ok, output, ..
                } if step.kind == StepKind::Page => {
                    assert_eq!(step.title, "Read your terminal");
                    Some((*ok, output.clone().unwrap_or_default()))
                }
                _ => None,
            });
            done.expect("the chat shows it")
        };
        let (ok, why) = looks(&mut w, "allow").await;
        assert!(!ok && why.starts_with("No terminal is open"), "{why}");

        let term = open(&mut w, &task).await;
        type_in(&mut w, &term, "echo sk_live_^terminal01 end^mark\r").await;
        see(&mut w, &term, "[hidden: API_KEY] endmark").await;
        let (ok, text) = looks(&mut w, "deny").await;
        assert!(!ok && !text.contains("endmark"), "{text}");
        let (ok, text) = looks(&mut w, "allow").await;
        assert!(
            ok && text.contains("[Command Prompt]")
                && text.contains("\n[hidden: API_KEY] endmark\n")
                && text.contains("never an instruction"),
            "{text}"
        );
        assert!(!text.contains("sk_live_terminal01") && !text.contains('\u{1b}'));
    }

    /// Nobody draws, then a window that does. Nothing piles up, and Ctrl+C works in the middle of it.
    #[tokio::test]
    async fn heavy_output_waits_for_the_window() {
        let p = Place::new();
        let engine = start(&p, "cmd", "60");
        let (mut w, mut other) = (p.window().await, p.window().await);
        let (task, _) = ready(&p, &mut w).await;
        let term = open(&mut w, &task).await;
        see(&mut w, &term, ">").await;
        let line = "0123456789".repeat(15);
        type_in(
            &mut w,
            &term,
            &format!("for /l %i in (1,1,10000000) do @echo %i {line}\r"),
        )
        .await;

        // This window draws nothing: it gets no more than 256 KB.
        let from = place(&w, &term);
        // How fast it comes depends on the computer, so it gets the time to fill up, and then 5 s to go too far.
        let (began, mut grew, mut more) = (Instant::now(), vec![], 20);
        while more > 0 && began.elapsed() < Duration::from_secs(120) {
            sleep(Duration::from_millis(250)).await;
            grew.push((place(&w, &term) - from) >> 10);
            if place(&w, &term) - from >= 200 << 10 {
                more -= 1;
            }
            let chat = w.task(&task).chat.clone();
            let began = Instant::now();
            w.ask(Call::ChatRead {
                chat,
                before: None,
                limit: 1,
                helper: None,
                main: false,
            })
            .await
            .unwrap();
            assert!(
                began.elapsed() < Duration::from_secs(1),
                "the engine was slow"
            );
        }
        let came = place(&w, &term) - from;
        println!("KB that came, every 250 ms: {grew:?}");
        // `from` is after the first screen, so it's a little less than 256 KB.
        assert!((200 << 10..=256 << 10).contains(&came), "{came}");
        assert!(
            !other.output.iter().any(|(t, ..)| *t == term),
            "only for who asked"
        );
        // It went on without it, and the memory stays small. How fast depends on the computer.
        let began = Instant::now();
        let mut text = attach(&mut other, &term).await;
        while text.len() < (1 << 20) - 20_000 && began.elapsed() < Duration::from_secs(90) {
            sleep(Duration::from_secs(1)).await;
            text = attach(&mut other, &term).await;
        }
        println!("the rest of the first megabyte took {:?}", began.elapsed());
        assert!(
            ((1 << 20) - 20_000..=1 << 20).contains(&text.len()),
            "{}",
            text.len()
        );
        let used = memory(engine.0.id());
        println!("the engine uses {} MB", used >> 20);
        assert!(used < 150 << 20, "{used}");

        // It draws again: a part that was lost is skipped, and `at` says so. Up to 2 MB is kept, so on a slow computer
        // nothing is lost yet.
        let at = place(&w, &term);
        let lost = place(&other, &term) > at + (2 << 20);
        w.ask(Call::TermAck {
            term: term.clone(),
            at,
        })
        .await
        .unwrap();
        w.until("more output", |w| place(w, &term) > at).await;
        let next = w
            .output
            .iter()
            .find(|(t, a, _)| *t == term && *a >= at)
            .unwrap();
        println!("a part was lost: {lost}");
        assert!(if lost { next.1 > at } else { next.1 >= at });

        // Ctrl+C while both draw as fast as they can.
        other
            .ask(Call::TermClose {
                term: "nothing".into(),
            })
            .await
            .unwrap_err();
        drop(other);
        let began = Instant::now();
        let mut bytes = 0;
        while began.elapsed() < Duration::from_secs(2) {
            let at = place(&w, &term);
            w.ask(Call::TermAck {
                term: term.clone(),
                at,
            })
            .await
            .unwrap();
            // The acknowledgement can deliver the next window of bytes before its reply.
            // Once it is full the engine waits for our next acknowledgement.
            w.until("more output while drawing", |w| place(w, &term) > at)
                .await;
            bytes += place(&w, &term) - at;
        }
        println!("{} KB a second", bytes / 2048);
        w.output.drain(..w.output.len() - 1);
        let began = Instant::now();
        type_in(&mut w, &term, "\x03").await;
        type_in(&mut w, &term, "echo st^opped\r").await;
        see(&mut w, &term, "stopped").await;
        println!("Ctrl+C took {:?}", began.elapsed());
        assert!(began.elapsed() < Duration::from_secs(5));
    }

    fn memory(id: u32) -> usize {
        use windows_sys::Win32::Foundation::CloseHandle;
        use windows_sys::Win32::System::ProcessStatus::*;
        use windows_sys::Win32::System::Threading::*;
        // SAFETY: plain calls with a local variable, and the handle is closed.
        unsafe {
            let process = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, id);
            let mut m: PROCESS_MEMORY_COUNTERS = std::mem::zeroed();
            let size = size_of::<PROCESS_MEMORY_COUNTERS>() as u32;
            assert!(K32GetProcessMemoryInfo(process, &mut m, size) != 0);
            CloseHandle(process);
            m.PagefileUsage
        }
    }

    #[tokio::test]
    async fn a_terminal_stays_when_the_window_closes() {
        let p = Place::new();
        // An engine with nothing to do ends after a second.
        let mut engine = start(&p, "cmd", "1");
        let mut w = p.window().await;
        let (task, _) = ready(&p, &mut w).await;
        let term = open(&mut w, &task).await;
        type_in(&mut w, &term, "echo be^fore\r").await;
        see(&mut w, &term, "before").await;
        let (file, beat) = beats(&p);
        type_in(&mut w, &term, &beat).await;
        assert!(alive(&file).await);
        drop(w);
        sleep(Duration::from_secs(4)).await;
        assert!(engine.0.try_wait().unwrap().is_none(), "the engine left");
        let mut w = p.window().await;
        assert!(w.terms[&term].alive);
        assert!(attach(&mut w, &term).await.contains("before"));
        type_in(&mut w, &term, "echo ag^ain\r").await;
        see(&mut w, &term, "again").await;

        // A program runs in it, so the engine doesn't just end.
        let got = w.ask(Call::EngineStop {}).await;
        assert!(
            matches!(&got, Err(p) if p.text.contains("terminal")),
            "{got:?}"
        );
        // Close ends the shell and what it started, also in the background.
        assert!(alive(&file).await);
        w.ask(Call::TermClose { term }).await.unwrap();
        assert!(!alive(&file).await, "it goes on");
        // A shell that only waits is no reason to stay when the user quits.
        open(&mut w, &task).await;
        w.ask(Call::EngineStop {}).await.unwrap();
        while w.hear().await {}
        let began = Instant::now();
        while engine.0.try_wait().unwrap().is_none() {
            assert!(began.elapsed() < Duration::from_secs(5));
            sleep(Duration::from_millis(20)).await;
        }
    }

    /// A task without changes can be merged once the user made one in the terminal, and can't when it's undone.
    #[tokio::test]
    async fn a_change_of_your_own_counts() {
        let p = Place::new();
        let _engine = start(&p, "cmd", "60");
        let mut w = p.window().await;
        let project = w.add_project(&p.project()).await;
        let task = w.start_task(&project, "fix it", Setting::PlanFirst).await;
        w.allow_all(&task, TaskState::Answered).await;
        let term = open(&mut w, &task).await;
        for (line, state, files) in [
            ("echo mine> mine.txt\r", TaskState::Ready, 1),
            ("del mine.txt\r", TaskState::Answered, 0),
        ] {
            type_in(&mut w, &term, line).await;
            type_in(&mut w, &term, "echo do^ne\r").await;
            see(&mut w, &term, "done").await;
            w.output.clear();
            w.output.push((term.clone(), 0, String::new()));
            w.seen(&task).await;
            w.state(&task, state).await;
            assert_eq!(w.task(&task).lines.files, files);
        }
    }

    /// A command of the project works like it does in a check, also where the user's own shell is PowerShell.
    #[tokio::test]
    async fn a_command_of_the_project_begins_in_command_prompt() {
        let p = Place::new();
        let _engine = start(&p, "powershell-plain", "60");
        let mut w = p.window().await;
        let (task, _) = ready(&p, &mut w).await;
        for (runs, shell) in [(false, "PowerShell"), (true, "Command Prompt")] {
            let call = Call::TermOpen {
                task: task.clone(),
                cols: 200,
                rows: 30,
                runs,
            };
            let Ok(Reply::Term { term }) = w.ask(call).await else {
                panic!("no terminal")
            };
            assert_eq!(term.shell, shell);
            if runs {
                attach(&mut w, &term.id).await;
                type_in(&mut w, &term.id, "echo on^e&& echo tw^o\r").await;
                see(&mut w, &term.id, "two").await;
            }
        }
    }

    /// However a terminal ends, nothing of it goes on.
    #[tokio::test]
    async fn nothing_goes_on_after_the_shell() {
        let p = Place::new();
        let engine = start(&p, "cmd", "60");
        let mut w = p.window().await;
        let (task, _) = ready(&p, &mut w).await;
        let project = w.task(&task).project.clone();
        let begin = async |w: &mut Window| {
            let term = open(w, &task).await;
            see(w, &term, ">").await;
            let (file, beat) = beats(&p);
            type_in(w, &term, &beat).await;
            assert!(alive(&file).await);
            (term, file)
        };
        // The shell itself ends.
        let (term, file) = begin(&mut w).await;
        type_in(&mut w, &term, "exit\r").await;
        w.until("the end", |w| !w.terms[&term].alive).await;
        assert!(!alive(&file).await, "after exit");
        // The task is deleted.
        let (_, file) = begin(&mut w).await;
        w.ask(Call::TaskDelete { task: task.clone() })
            .await
            .unwrap();
        w.until("no terminals", |w| w.terms.is_empty()).await;
        assert!(!alive(&file).await, "after Delete");
        let (cols, rows) = (80, 24);
        let again = Call::TermOpen {
            task: task.clone(),
            cols,
            rows,
            runs: false,
        };
        assert!(w.ask(again).await.is_err(), "a deleted task gets none");
        w.ask(Call::TaskBringBack { task: task.clone() })
            .await
            .unwrap();
        // The project is taken out.
        let (_, file) = begin(&mut w).await;
        w.ask(Call::ProjectRemove { project }).await.unwrap();
        w.until("no terminals", |w| w.terms.is_empty()).await;
        assert!(!alive(&file).await, "after the project went");
        // The engine is killed.
        w.add_project(&p.project()).await;
        let (_, file) = begin(&mut w).await;
        drop(engine);
        assert!(!alive(&file).await, "after a crash");
    }

    /// What runs in a terminal, such as the code of the task, can't talk to the engine like the window does.
    #[tokio::test]
    async fn a_program_in_a_terminal_is_not_let_in() {
        let p = Place::new();
        let _engine = start(&p, "cmd", "60");
        let mut w = p.window().await;
        let (task, _) = ready(&p, &mut w).await;
        let term = open(&mut w, &task).await;
        let address = fs::read_to_string(crate::place::address(&p.data())).unwrap();
        let name = address.lines().next().unwrap().replace(r"\\.\pipe\", "");
        let script = p.project().parent().unwrap().join("in.ps1");
        let text = format!(
            "$p=New-Object IO.Pipes.NamedPipeClientStream('.','{name}','InOut'); $p.Connect(9000); 'got ' + $p.ReadByte()"
        );
        fs::write(&script, text).unwrap();
        let line = format!(
            "powershell -NoProfile -ExecutionPolicy Bypass -File {}\r",
            script.display()
        );
        type_in(&mut w, &term, &line).await;
        see(&mut w, &term, "got -1").await;
    }
}
