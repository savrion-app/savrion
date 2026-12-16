//! `savrion-engine --held` and `--held-delete`, for the uninstaller: what Savrion moved away before a command deleted it. An
//! engine can run meanwhile, so this touches nothing but those files.

use std::path::Path;

/// How much there is, as one line that the uninstaller shows. Nothing when there is nothing.
pub fn held(data: &Path) -> String {
    let all = git::held_in(data);
    let bytes = all.iter().map(|h| h.bytes).sum();
    match all.len() {
        0 => String::new(),
        1 => format!("1 thing, {}", size(bytes)),
        n => format!("{n} things, {}", size(bytes)),
    }
}

/// All of it for good, also what is on another drive. The user agreed. Err: what is still there.
pub fn delete(data: &Path) -> Result<(), String> {
    let left: Vec<String> = git::held_in(data)
        .into_iter()
        .filter(|h| git::held_delete_in(data, &h.id).is_err())
        .map(|h| h.to.display().to_string())
        .collect();
    if left.is_empty() {
        Ok(())
    } else {
        Err(left.join("\n"))
    }
}

/// As Windows counts, and as the interface shows it.
fn size(bytes: u64) -> String {
    let mb = bytes as f64 / f64::from(1 << 20);
    if mb < 1.0 {
        format!("{} KB", bytes.div_ceil(1024))
    } else if mb < 1000.0 {
        format!("{mb:.0} MB")
    } else {
        format!("{:.1} GB", mb / 1024.0)
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn a_folder_that_does_not_exist_holds_nothing_and_stays_away() {
        let dir = tempfile::tempdir().unwrap();
        let data = dir.path().join("data");
        assert_eq!(super::held(&data), "");
        assert!(super::delete(&data).is_ok() && !data.exists());
    }

    #[test]
    fn sizes_read_like_windows() {
        let all = [0, 1, 1 << 20, 3_200_000_000].map(super::size);
        assert_eq!(all, ["0 KB", "1 KB", "1 MB", "3.0 GB"]);
    }
}
