//! Files that the user adds: what comes of them, and that a bad one takes nothing along.

use super::*;
use std::io::Write;
use std::path::{Path, PathBuf};

const FILES: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../documents/tests/files");

async fn look(w: &mut Window, file: &Path, password: Option<&str>) -> FileLook {
    let call = Call::FileLook {
        file: file.to_string_lossy().into_owned(),
        password: password.map(|p| Password(p.into())),
    };
    match w.ask(call).await {
        Ok(Reply::Look { look }) => look,
        other => panic!("{other:?}"),
    }
}

fn every_file(top: &Path) -> Vec<PathBuf> {
    let mut all = vec![];
    for f in std::fs::read_dir(top).into_iter().flatten().flatten() {
        match f.path() {
            p if p.is_dir() => all.extend(every_file(&p)),
            p => all.push(p),
        }
    }
    all
}

#[tokio::test]
async fn a_file_becomes_what_an_agent_can_use_and_stays_with_its_task() {
    let p = Place::new();
    let _engine = p.start("50");
    let mut w = p.window().await;
    let project = w.add_project(&p.project()).await;
    let ours = p.data().join("files");

    let sheet = Path::new(FILES).join("budget_new.xlsx");
    let got = look(&mut w, &sheet, None).await;
    assert_eq!(
        (got.kind, got.state, &got.name[..]),
        (FileKind::Sheets, LookState::Ready, "budget_new.xlsx")
    );
    assert_eq!((got.size, Path::new(&got.from)), (Some(5997), &*sheet));
    assert!(got.count.is_some() && got.line.is_none(), "{got:?}");
    let text = std::fs::read_to_string(&got.give).unwrap();
    assert!(
        Path::new(&got.give).starts_with(&ours)
            && text.contains("## Sheet: ")
            && text.contains("budget_new.xlsx")
    );
    // What was made is known again by its own name, also in a window that opens later.
    assert_eq!(look(&mut w, Path::new(&got.give), None).await, got);

    let photo = look(&mut w, &Path::new(FILES).join("lying.heic"), None).await;
    if documents::HEIC {
        assert!(
            photo.kind == FileKind::Photo && photo.give.ends_with("lying.jpg"),
            "{photo:?}"
        );
    } else {
        assert_eq!(photo.state, LookState::Unread, "{photo:?}");
        assert!(photo.line.as_deref().is_some_and(|s| s.contains("JPEG")));
        assert_eq!(photo.give, photo.from);
    }

    // Others stay as they are, and what isn't there says so.
    let zip = p.project().join("a.zip");
    std::fs::write(&zip, "PK").unwrap();
    let other = look(&mut w, &zip, None).await;
    assert_eq!(
        (other.kind, other.state, Path::new(&other.give), other.size),
        (FileKind::Other, LookState::Ready, &*zip, Some(2))
    );
    std::fs::remove_file(&zip).unwrap();
    assert_eq!(look(&mut w, &zip, None).await.state, LookState::Unread);
    let old = p.project().join("a.doc");
    std::fs::write(&old, "x").unwrap();
    assert!(
        look(&mut w, &old, None)
            .await
            .line
            .unwrap()
            .contains("old version of Word")
    );

    // What was made goes with its task: it's in the folder that the task keeps.
    let mut call = start_call(&project, "fix it", Setting::AskMe);
    if let Call::TaskStart { files, .. } = &mut call {
        files.push(got.give.clone());
    }
    let Ok(Reply::Task { task }) = w.ask(call).await else {
        panic!()
    };
    let dir = Path::new(&got.give).parent().unwrap();
    assert_eq!(
        std::fs::read_to_string(dir.with_extension("task"))
            .unwrap()
            .trim(),
        task.id
    );
}

#[tokio::test]
async fn a_password_is_used_once_and_kept_nowhere() {
    let p = Place::new();
    let _engine = p.start("50");
    let mut w = p.window().await;
    let file = Path::new(FILES).join("locked.pdf");
    let locked = look(&mut w, &file, None).await;
    assert_eq!(
        (locked.state, Path::new(&locked.give)),
        (LookState::Locked, &*file)
    );
    assert_eq!(
        look(&mut w, &file, Some("no, not this 99")).await.state,
        LookState::WrongPassword
    );
    let open = look(&mut w, &file, Some("geheim 12")).await;
    assert_eq!((open.state, open.count), (LookState::Ready, Some(2)));
    let all = every_file(&p.data());
    assert!(all.iter().any(|f| f.ends_with("locked.pdf.md")), "{all:?}");
    for f in all {
        // Some are locked by the engine, and those hold no text.
        let bytes = std::fs::read(&f).unwrap_or_default();
        for word in ["geheim 12", "not this 99"] {
            assert!(
                !bytes.windows(word.len()).any(|x| x == word.as_bytes()),
                "{}",
                f.display()
            );
        }
    }
    let printed = format!(
        "{:?}",
        Call::FileLook {
            file: "a".into(),
            password: Some(Password("geheim".into()))
        }
    );
    assert!(!printed.contains("geheim"));
    assert_eq!(
        look(&mut w, &file, None).await.state,
        LookState::Locked,
        "it isn't remembered either"
    );
}

/// A page that is a few MB in the file and gigabytes when it's unpacked.
fn pdf_bomb() -> Vec<u8> {
    let mut e = flate2::write::ZlibEncoder::new(Vec::new(), flate2::Compression::fast());
    let block = vec![b' '; 1 << 20];
    for _ in 0..3000 {
        e.write_all(&block).unwrap();
    }
    let page = e.finish().unwrap();
    let mut out = b"%PDF-1.4\n1 0 obj<</Type/Catalog/Pages 2 0 R>>endobj\n2 0 obj<</Type/Pages/Count 1/Kids[3 0 R]>>endobj\n3 0 obj<</Type/Page/Parent 2 0 R/MediaBox[0 0 9 9]/Contents 4 0 R>>endobj\n".to_vec();
    let at: Vec<usize> = (1..4)
        .map(|n| {
            out.windows(7)
                .position(|x| x == format!("{n} 0 obj").as_bytes())
                .unwrap()
        })
        .collect();
    let four = out.len();
    out.extend(
        format!(
            "4 0 obj<</Filter/FlateDecode/Length {}>>stream\n",
            page.len()
        )
        .bytes(),
    );
    out.extend(page);
    out.extend(b"\nendstream endobj\n");
    let list = out.len();
    out.extend(b"xref\n0 5\n0000000000 65535 f \n");
    for a in at.into_iter().chain([four]) {
        out.extend(format!("{a:010} 00000 n \n").bytes());
    }
    out.extend(format!("trailer<</Size 5/Root 1 0 R>>\nstartxref\n{list}\n%%EOF").bytes());
    out
}

#[tokio::test]
async fn a_bomb_ends_only_its_own_reader() {
    let p = Place::new();
    let _engine = p.start("50");
    let mut w = p.window().await;
    let bomb = p.project().join("bomb.pdf");
    std::fs::write(&bomb, pdf_bomb()).unwrap();
    let begin = Instant::now();
    let got = look(&mut w, &bomb, None).await;
    assert_eq!(got.state, LookState::Unread, "{got:?}");
    assert!(
        begin.elapsed() < Duration::from_secs(60),
        "{:?}",
        begin.elapsed()
    );
    // Nothing of it is left, and the next one is read as if nothing happened.
    assert!(every_file(&p.data().join("files")).is_empty());
    assert_eq!(
        look(&mut w, &Path::new(FILES).join("offer.pdf"), None)
            .await
            .count,
        Some(2)
    );
}
