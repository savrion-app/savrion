//! Savrion's own small files, while another program has them open for a moment (a virus scanner, a backup, OneDrive), and
//! after a power cut left one of them without its text.
#![cfg(windows)]

use protocol::*;
use std::path::Path;
use std::time::Duration;

/// Opens it as such a program does: others may read and write, but not rename or replace it.
fn held(file: &Path) -> std::thread::JoinHandle<()> {
    use std::os::windows::fs::OpenOptionsExt;
    let open = std::fs::OpenOptions::new()
        .read(true)
        .share_mode(1 | 2)
        .open(file)
        .unwrap();
    std::thread::spawn(move || {
        std::thread::sleep(Duration::from_millis(400));
        drop(open);
    })
}

/// Does `write` twice, the second time while the file is open in another program. `file` has to be new after both.
fn twice(file: &Path, write: impl Fn(u32)) {
    write(1);
    let one = std::fs::read(file).unwrap();
    let scan = held(file);
    write(2);
    assert_ne!(one, std::fs::read(file).unwrap(), "{}", file.display());
    scan.join().unwrap();
}

fn rule(text: &str) -> HouseRule {
    serde_json::from_value(
        serde_json::json!({ "id": "r", "text": text, "on": true, "projects": [] }),
    )
    .unwrap()
}

#[test]
fn rules_are_saved_although_a_scanner_has_the_file() {
    let dir = tempfile::tempdir().unwrap();
    let house = crate::house::House::open(dir.path());
    twice(&dir.path().join("rules.json"), |n| {
        house.set(vec![rule(&n.to_string())]).unwrap();
    });
}

#[test]
fn checks_and_setup_are_saved_although_a_scanner_has_the_file() {
    let dir = tempfile::tempdir().unwrap();
    let project = "P".to_string();
    twice(&dir.path().join("checks/P.json"), |seconds| {
        let list = CheckList {
            checks: vec![],
            seconds,
        };
        crate::checks::save(dir.path(), &project, &list).unwrap();
    });
    twice(&dir.path().join("setup/P.json"), |n| {
        let mut saved = crate::setup::Saved::default();
        saved.list.files = vec![n.to_string()];
        crate::setup::save(dir.path(), &project, &saved).unwrap();
    });
}

#[test]
fn turns_are_saved_although_a_scanner_has_the_file() {
    let dir = tempfile::tempdir().unwrap();
    let turns = crate::turns::Turns::open(dir.path());
    twice(&dir.path().join("turns.json"), |n| {
        turns.add(AgentKind::Claude, None, n.into());
    });
}

#[test]
fn the_engine_starts_although_a_scanner_has_its_address() {
    let dir = tempfile::tempdir().unwrap();
    twice(&crate::place::address(dir.path()), |n| {
        crate::write_address(dir.path(), &n.to_string()).unwrap();
    });
}

/// What was in a file that can't be read is never written over: it may still be of use.
#[test]
fn a_broken_file_is_put_aside() {
    let dir = tempfile::tempdir().unwrap();
    for (name, change) in [
        ("rules.json", 0),
        ("allowed.json", 1),
        ("checks/P.json", 2),
        ("setup/P.json", 3),
    ] {
        let file = dir.path().join(name);
        std::fs::create_dir_all(file.parent().unwrap()).unwrap();
        std::fs::write(&file, "{\"rules\": [cut off").unwrap();
        let project = "P".to_string();
        match change {
            0 => {
                let house = crate::house::House::open(dir.path());
                house.set(vec![rule("new")]).unwrap();
            }
            1 => drop(crate::allow::Allowed::open(dir.path())),
            2 => {
                assert!(crate::checks::saved(dir.path(), &project).is_none());
                let list = CheckList {
                    checks: vec![],
                    seconds: 9,
                };
                crate::checks::save(dir.path(), &project, &list).unwrap();
            }
            _ => {
                assert!(crate::setup::saved(dir.path(), &project).is_none());
                crate::setup::save(dir.path(), &project, &Default::default()).unwrap();
            }
        }
        let kept = std::fs::read_dir(file.parent().unwrap())
            .unwrap()
            .flatten()
            .any(|f| {
                f.file_name().to_string_lossy().contains("broken")
                    && std::fs::read_to_string(f.path()).is_ok_and(|t| t.contains("cut off"))
            });
        assert!(kept, "{name}");
        for f in std::fs::read_dir(file.parent().unwrap()).unwrap().flatten() {
            let _ = std::fs::remove_file(f.path());
        }
    }
}
