//! A second copy beside the one of a task, as the files were at some moment.

mod common;
use common::*;

#[test]
fn a_twin_has_the_files_of_that_moment_also_after_the_project_went_on() {
    for plain in [false, true] {
        let w = if plain { World::empty() } else { World::new() };
        write(&w.user, "a.txt", "one\n");
        write(&w.user, "b.txt", "two\n");
        if !plain {
            commit_all(&w.user, "files");
        }
        let c = w.copy("t");
        write(&c.folder, "a.txt", "one by the agent\n");
        write(&c.folder, "new.bin", [0u8, 13, 10, 255]);
        let then = w.git.snapshot(&"t".to_string()).unwrap();
        if !plain {
            // The agent made a commit in its own copy, which nobody else has.
            commit_all(&c.folder, "by the agent");
        }
        std::fs::remove_file(c.folder.join("b.txt")).unwrap();
        write(&c.folder, "a.txt", "later\n");
        write(&w.user, "c.txt", "the user went on\n");
        if !plain {
            commit_all(&w.user, "more");
        }
        let before = visible(&c.folder);

        let then = w.git.twin(&w.project, &"t".to_string(), Some(&then), &"then".to_string()).unwrap();
        assert_eq!(read_text(&then.folder, "a.txt"), "one by the agent\n", "plain: {plain}");
        assert_eq!(read_text(&then.folder, "b.txt"), "two\n");
        assert_eq!(read(&then.folder, "new.bin"), [0u8, 13, 10, 255]);
        assert!(!then.folder.join("c.txt").exists(), "the twin began where the other one did");
        assert!(then.notes.is_empty(), "{:?}", then.notes);
        let mut changed: Vec<String> = w.files("then", &then).into_iter().map(|f| f.path).collect();
        changed.sort();
        assert_eq!(changed, ["a.txt", "new.bin"], "the work until then counts as its own");

        let now = w.git.twin(&w.project, &"t".to_string(), None, &"now".to_string()).unwrap();
        assert_eq!(read_text(&now.folder, "a.txt"), "later\n");
        assert!(!now.folder.join("b.txt").exists());
        assert_same_bytes(&visible(&c.folder), &before);

        // They don't touch each other, and it merges like any other.
        write(&then.folder, "a.txt", "by the twin\n");
        w.merge("then", &then).unwrap();
        assert_eq!(read_text(&w.user, "a.txt"), "by the twin\n");
        assert_eq!(read_text(&w.user, "c.txt"), "the user went on\n");
        assert_same_bytes(&visible(&c.folder), &before);

        let wrong = w.git.twin(&w.project, &"t".to_string(), Some(&"0".repeat(40)), &"wrong".to_string());
        assert!(wrong.is_err());
        assert!(!w.dir.path().join("data").join("copies").join("wrong").exists(), "nothing is left of it");
    }
}
