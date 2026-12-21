//! What macOS and Linux do for an update: fetching with the system's `curl`, sums and signatures in Rust (portable.rs). The
//! same list format and the same key as on Windows. Replacing the app is in swap.rs.

pub use super::portable::{Sum, hex, signed, sum_of};
use crate::hidden;
use std::io::{self, Read};
use std::path::Path;
use std::process::Stdio;

pub enum Miss {
    /// The release or one of its files is absent (HTTP 404).
    Missing,
    /// Nobody answered: there is no internet now.
    Away,
    /// It broke off, or the answer wasn't the file.
    Broken,
    /// It isn't what the makers of Savrion signed.
    Wrong,
    /// What came in couldn't be kept.
    Kept(io::Error),
}

/// How many bytes this user can still write there.
// The sizes of the fields differ between systems.
#[allow(clippy::unnecessary_cast)]
pub fn free(folder: &Path) -> Option<u64> {
    use std::os::unix::ffi::OsStrExt;
    let name = std::ffi::CString::new(folder.as_os_str().as_bytes()).ok()?;
    // SAFETY: all zeros is a valid statvfs, which the system fills in.
    let mut s: libc::statvfs = unsafe { std::mem::zeroed() };
    // SAFETY: the name ends with a 0, and `s` is ours.
    (unsafe { libc::statvfs(name.as_ptr(), &mut s) } == 0)
        .then(|| (s.f_bavail as u64).saturating_mul(s.f_frsize as u64))
}

/// The arguments for curl. Only https, also after a redirect; plain http only to this computer, for tests. No settings file
/// of the user (`-q` must come first), no cookies, and nothing about the user or this version.
pub fn curl_args(address: &str) -> Option<Vec<String>> {
    let mut url = tauri::Url::parse(address).ok()?;
    let safe = url.scheme() == "https";
    if !safe && !(url.scheme() == "http" && url.host_str()? == "127.0.0.1") {
        return None;
    }
    let proto = if safe { "=https" } else { "=http" };
    url.set_query(None);
    url.set_fragment(None);
    Some(
        [
            "-q",
            "--silent",
            "--fail",
            "--location",
            "--max-redirs",
            "10",
            "--proto",
            proto,
            "--proto-redir",
            proto,
            "--connect-timeout",
            "15",
            // Less than a byte a second for 30 seconds: it broke off.
            "--speed-limit",
            "1",
            "--speed-time",
            "30",
            "--user-agent",
            "Savrion",
            "--write-out",
            "%{stderr}%{http_code}",
            "--",
            url.as_str(),
        ]
        .into_iter()
        .map(String::from)
        .collect(),
    )
}

/// What curl's exit and the last status say. `status` is what `--write-out` wrote.
pub fn outcome(code: Option<i32>, status: &str) -> Result<(), Miss> {
    let status = status.trim();
    match (code, status) {
        (Some(0), "200") => Ok(()),
        (_, "404") => Err(Miss::Missing),
        // Couldn't resolve a proxy or host, couldn't connect, or nothing came in time.
        (Some(5 | 6 | 7 | 28), "000" | "") => Err(Miss::Away),
        _ => Err(Miss::Broken),
    }
}

/// Fetches an address with the system's curl, part by part. A missing curl counts as no connection.
pub fn get(address: &str, mut take: impl FnMut(&[u8]) -> io::Result<()>) -> Result<(), Miss> {
    let args = curl_args(address).ok_or(Miss::Broken)?;
    let mut child = hidden::command("curl")
        .args(&args)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|_| Miss::Away)?;
    let mut out = child.stdout.take().ok_or(Miss::Broken)?;
    let mut part = vec![0u8; 1 << 16];
    let mut kept = Ok(());
    loop {
        match out.read(&mut part) {
            Ok(0) => break,
            Ok(n) => {
                if let Err(e) = take(&part[..n]) {
                    kept = Err(Miss::Kept(e));
                    break;
                }
            }
            Err(e) if e.kind() == io::ErrorKind::Interrupted => {}
            Err(_) => {
                kept = Err(Miss::Broken);
                break;
            }
        }
    }
    if kept.is_err() {
        let _ = child.kill();
    }
    drop(out);
    let mut status = String::new();
    if let Some(mut e) = child.stderr.take() {
        let _ = e.read_to_string(&mut status);
    }
    let code = child.wait().map_err(|_| Miss::Broken)?.code();
    kept?;
    outcome(code, &status)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;
    use std::net::TcpListener;

    #[test]
    fn only_https_and_nothing_of_the_user() {
        let a = curl_args("https://github.com/a/b/releases/latest/download/macos-arm64.txt?x=1#y")
            .unwrap();
        assert_eq!(a[0], "-q", "no ~/.curlrc");
        assert_eq!(
            a.last().unwrap(),
            "https://github.com/a/b/releases/latest/download/macos-arm64.txt"
        );
        assert!(a.windows(2).any(|w| w == ["--proto-redir", "=https"]));
        assert!(
            !a.iter()
                .any(|x| x.starts_with("-b") || x.contains("cookie"))
        );
        assert!(curl_args("http://example.com/x").is_none());
        assert!(curl_args("file:///etc/passwd").is_none());
        assert!(
            curl_args("http://127.0.0.1:9/x")
                .unwrap()
                .windows(2)
                .any(|w| w == ["--proto", "=http"])
        );
    }

    #[test]
    fn what_curl_says_becomes_a_miss() {
        assert!(outcome(Some(0), "200").is_ok());
        assert!(matches!(outcome(Some(22), "404"), Err(Miss::Missing)));
        assert!(matches!(outcome(Some(22), "500"), Err(Miss::Broken)));
        assert!(matches!(outcome(Some(7), "000"), Err(Miss::Away)));
        assert!(
            matches!(outcome(Some(18), "200"), Err(Miss::Broken)),
            "cut off"
        );
        assert!(matches!(outcome(None, ""), Err(Miss::Broken)));
    }

    fn server(answer: &'static str) -> String {
        let l = TcpListener::bind("127.0.0.1:0").unwrap();
        let at = format!("http://{}/list.txt", l.local_addr().unwrap());
        std::thread::spawn(move || {
            let (mut s, _) = l.accept().unwrap();
            let mut got = vec![0; 4096];
            let _ = s.read(&mut got);
            let _ = s.write_all(answer.as_bytes());
        });
        at
    }

    #[test]
    fn it_fetches_with_curl_and_tells_what_went_wrong() {
        let fetch = |at: &str| {
            let mut all: Vec<u8> = vec![];
            get(at, |b| {
                all.extend(b);
                Ok(())
            })
            .map(|()| all)
        };
        let at = server("HTTP/1.1 200 OK\r\nContent-Length: 5\r\nConnection: close\r\n\r\nhello");
        assert_eq!(fetch(&at).ok().unwrap(), b"hello");
        let at =
            server("HTTP/1.1 404 Not Found\r\nContent-Length: 5\r\nConnection: close\r\n\r\nhello");
        assert!(matches!(fetch(&at), Err(Miss::Missing)));
        let at = server("HTTP/1.1 500 Oops\r\nContent-Length: 5\r\nConnection: close\r\n\r\nhello");
        assert!(matches!(fetch(&at), Err(Miss::Broken)));
        let at = server("HTTP/1.1 200 OK\r\nContent-Length: 500\r\nConnection: close\r\n\r\nhalf");
        assert!(matches!(fetch(&at), Err(Miss::Broken)));
        let at = server("HTTP/1.1 200 OK\r\nContent-Length: 5\r\nConnection: close\r\n\r\nhello");
        assert!(matches!(
            get(&at, |_| Err(io::ErrorKind::StorageFull.into())),
            Err(Miss::Kept(_))
        ));
        let gone = TcpListener::bind("127.0.0.1:0")
            .unwrap()
            .local_addr()
            .unwrap();
        assert!(matches!(fetch(&format!("http://{gone}/")), Err(Miss::Away)));
        assert!(matches!(
            fetch("http://example.invalid/"),
            Err(Miss::Broken)
        ));
        assert!(free(Path::new("/")).is_some_and(|n| n > 0));
    }
}
