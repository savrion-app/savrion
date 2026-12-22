//! Whether an agent runs on this computer, also one that the user started without Savrion: then it isn't updated by itself.
//! Not knowing something about a program counts as running.

use protocol::AgentKind;

/// A program that runs, in small letters and with `/` between folders.
struct Seen {
    name: String,
    /// "": the system doesn't say.
    path: String,
    /// What it was started with. Only on Linux, and only for a program of another name: an agent can run in Node.
    line: String,
}

pub fn runs(agent: AgentKind, fake: bool) -> bool {
    let name = match (agent, fake) {
        // A test starts a harmless program with such a name. The real ones on the computer of the test say nothing.
        (_, true) => format!("savrion-pretend-{}", agents::name(agent).to_lowercase()),
        (AgentKind::Claude, _) => "claude".into(),
        (AgentKind::Codex, _) => "codex".into(),
        _ => return false,
    };
    list(&name).iter().any(|s| is(&name, s))
}

fn is(name: &str, s: &Seen) -> bool {
    // The desktop apps have the same name, often stay open all day, and use a copy of their own that an update doesn't touch.
    let apps = ["/windowsapps/", "/anthropicclaude/", ".app/contents/"];
    if apps.iter().any(|a| s.path.contains(a)) {
        return false;
    }
    let file = |p: &str| {
        let file = p.rsplit('/').next().unwrap_or_default();
        file.strip_suffix(".exe").unwrap_or(file).to_owned()
    };
    let named = |n: &str| {
        let rest = n.strip_prefix(name);
        rest.is_some_and(|r| r.is_empty() || r.starts_with('-'))
    };
    named(&file(&s.name))
        || named(&file(&s.path))
        // Claude's own installer names each program after its version.
        || s.path.contains(&format!("/{name}/versions/"))
        || s.line.split('\0').take(3).any(|word| {
            word.ends_with(&format!("/bin/{name}"))
                || word.contains("node_modules/") && word.contains(name) && word.ends_with(".js")
        })
}

#[cfg(windows)]
fn list(name: &str) -> Vec<Seen> {
    let all = crate::load::names().into_iter();
    let all = all.map(|(id, n)| (id, n.to_lowercase()));
    all.filter(|(_, n)| n.starts_with(name))
        .map(|(id, name)| Seen {
            name,
            path: path(id).to_lowercase().replace('\\', "/"),
            line: String::new(),
        })
        .collect()
}

#[cfg(windows)]
fn path(id: u32) -> String {
    use windows_sys::Win32::Foundation::CloseHandle;
    use windows_sys::Win32::System::Threading::{
        OpenProcess, PROCESS_QUERY_LIMITED_INFORMATION, QueryFullProcessImageNameW,
    };
    let mut text = vec![0u16; 4096];
    let mut size = text.len() as u32;
    // SAFETY: `size` is how much fits in `text`, and the handle is closed once.
    let told = unsafe {
        let p = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, id);
        if p.is_null() {
            return String::new();
        }
        let told = QueryFullProcessImageNameW(p, 0, text.as_mut_ptr(), &mut size);
        CloseHandle(p);
        told
    };
    match told {
        0 => String::new(),
        _ => String::from_utf16_lossy(&text[..size as usize]),
    }
}

#[cfg(target_os = "linux")]
fn list(_: &str) -> Vec<Seen> {
    use std::os::unix::fs::MetadataExt;
    // SAFETY: a plain call.
    let me = unsafe { libc::geteuid() };
    let all = std::fs::read_dir("/proc").into_iter().flatten().flatten();
    all.filter(|f| f.file_name().to_string_lossy().parse::<u32>().is_ok())
        .filter(|f| f.metadata().is_ok_and(|m| m.uid() == me))
        .map(|f| {
            let read = |what: &str| std::fs::read(f.path().join(what)).unwrap_or_default();
            let text = |b: Vec<u8>| String::from_utf8_lossy(&b).trim().to_lowercase();
            let path = std::fs::read_link(f.path().join("exe")).unwrap_or_default();
            let path = path.to_string_lossy().to_lowercase();
            Seen {
                name: text(read("comm")),
                // As Linux writes it after the file was replaced.
                path: path.trim_end_matches(" (deleted)").to_owned(),
                line: match path.contains("/node") || path.contains("/bun") {
                    true => text(read("cmdline")),
                    false => String::new(),
                },
            }
        })
        .collect()
}

#[cfg(target_os = "macos")]
fn list(_: &str) -> Vec<Seen> {
    // Room for the ones that start between the two calls.
    // SAFETY: without a place to write to it only counts.
    let most = unsafe { libc::proc_listallpids(std::ptr::null_mut(), 0) }.max(0) as usize + 64;
    let mut ids = vec![0i32; most];
    let bytes = (ids.len() * size_of::<i32>()) as i32;
    // SAFETY: `bytes` is how much fits in `ids`.
    let n = unsafe { libc::proc_listallpids(ids.as_mut_ptr().cast(), bytes) }.max(0) as usize;
    ids.truncate(n);
    let path = |id: i32| {
        let mut text = vec![0u8; libc::PROC_PIDPATHINFO_MAXSIZE as usize];
        // SAFETY: the length is that of `text`.
        let n = unsafe { libc::proc_pidpath(id, text.as_mut_ptr().cast(), text.len() as u32) };
        String::from_utf8_lossy(&text[..n.max(0) as usize]).to_lowercase()
    };
    let all = ids.into_iter().filter(|id| *id > 0).map(path);
    all.filter(|p| !p.is_empty())
        .map(|path| Seen {
            name: String::new(),
            path,
            line: String::new(),
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn seen(name: &str, path: &str, line: &str) -> Seen {
        Seen {
            name: name.into(),
            path: path.into(),
            line: line.into(),
        }
    }

    #[test]
    fn an_agent_of_the_user_counts_and_the_desktop_app_does_not() {
        for s in [
            seen("claude.exe", "c:/users/x/.local/bin/claude.exe", ""),
            // The system doesn't say where it is.
            seen("claude.exe", "", ""),
            seen("", "/home/x/.local/share/claude/versions/2.1.300", ""),
            seen("claude", "/usr/bin/node", ""),
            seen(
                "node",
                "/usr/bin/node",
                "node\0/usr/lib/node_modules/@anthropic-ai/claude-code/cli.js",
            ),
            seen("node", "/usr/bin/node", "node\0/usr/local/bin/claude\0-p"),
        ] {
            assert!(is("claude", &s), "{} {}", s.name, s.path);
        }
        assert!(is("codex", &seen("codex-command-runner.exe", "", "")));
        for s in [
            seen(
                "claude.exe",
                "c:/program files/windowsapps/claude_1.0_x64/app/claude.exe",
                "",
            ),
            seen(
                "claude.exe",
                "c:/users/x/appdata/local/anthropicclaude/app-1.0/claude.exe",
                "",
            ),
            seen("", "/applications/claude.app/contents/macos/claude", ""),
            seen("claudette.exe", "c:/x/claudette.exe", ""),
            seen("node", "/usr/bin/node", "node\0/home/x/claude/server.js"),
        ] {
            assert!(!is("claude", &s), "{} {}", s.name, s.path);
        }
    }

    #[test]
    fn it_sees_a_program_that_runs() {
        // This test itself, by its own name.
        let me = std::env::current_exe().unwrap();
        let me = me.file_stem().unwrap().to_string_lossy().to_lowercase();
        // Linux keeps 15 letters of the name, but the whole path.
        assert!(list(&me).iter().any(|s| is(&me, s)));
        assert!(
            !list("savrion-nobody")
                .iter()
                .any(|s| is("savrion-nobody", s))
        );
    }
}
