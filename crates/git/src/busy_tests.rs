//! Our own small files, while another program has them open for a moment: a virus scanner, a backup, OneDrive.

use crate::desk::book::Book;
use std::fs;
use std::path::Path;
#[cfg(windows)]
use std::time::Duration;

/// Opens it as such a program does: others may read and write, but not rename or replace it.
#[cfg(windows)]
pub fn held(file: &Path, ms: u64) -> std::thread::JoinHandle<()> {
    use std::os::windows::fs::OpenOptionsExt;
    let open = fs::OpenOptions::new().read(true).share_mode(1 | 2).open(file).unwrap();
    std::thread::spawn(move || {
        std::thread::sleep(Duration::from_millis(ms));
        drop(open);
    })
}

#[cfg(not(windows))]
pub fn held(_: &Path, _: u64) -> std::thread::JoinHandle<()> {
    std::thread::spawn(|| {})
}

#[test]
fn a_small_file_is_written_although_a_scanner_has_it() {
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("tasks/a.json");
    crate::text_file(&file, "one").unwrap();
    let scan = held(&file, 400);
    crate::text_file(&file, "two").unwrap();
    assert_eq!(fs::read_to_string(&file).unwrap(), "two");
    scan.join().unwrap();
}

#[test]
fn a_snapshot_is_named_although_a_scanner_has_the_name() {
    let dir = tempfile::tempdir().unwrap();
    crate::tree::point(dir.path(), "refs/heads/a", "11").unwrap();
    let scan = held(&dir.path().join("refs/heads/a"), 400);
    crate::tree::point(dir.path(), "refs/heads/a", "22").unwrap();
    assert_eq!(fs::read_to_string(dir.path().join("refs/heads/a")).unwrap(), "22\n");
    scan.join().unwrap();
}

#[test]
fn the_book_of_a_folder_opens_although_a_scanner_has_its_table() {
    let dir = tempfile::tempdir().unwrap();
    fs::write(dir.path().join("table"), "0\0\0").unwrap();
    fs::write(dir.path().join("table.new"), "0\0\0").unwrap();
    let scan = held(&dir.path().join("table"), 400);
    Book::open(dir.path()).map(drop).unwrap();
    assert!(!dir.path().join("table.new").exists());
    scan.join().unwrap();
}
