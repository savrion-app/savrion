//! A local connection that only this account can open.

use std::io;
use std::path::Path;

#[cfg(windows)]
mod system {
    use super::*;
    use std::collections::HashMap;
    use std::mem::zeroed;
    use std::os::windows::io::AsRawHandle;
    use std::ptr::{null, null_mut};
    use tokio::net::windows::named_pipe::{NamedPipeServer, ServerOptions};
    use windows_sys::Win32::Foundation::{
        CloseHandle, FILETIME, HANDLE, INVALID_HANDLE_VALUE, LocalFree,
    };
    use windows_sys::Win32::Security::Authorization::{
        ConvertSidToStringSidW, ConvertStringSecurityDescriptorToSecurityDescriptorW,
    };
    use windows_sys::Win32::Security::{
        GetTokenInformation, SECURITY_ATTRIBUTES, TOKEN_QUERY, TOKEN_USER, TokenUser,
    };
    use windows_sys::Win32::System::Diagnostics::ToolHelp::*;
    use windows_sys::Win32::System::Pipes::GetNamedPipeClientProcessId;
    use windows_sys::Win32::System::Threading::*;

    pub struct Listener {
        name: String,
        /// Made once and never freed. Windows reads it for every new connection.
        rights: usize,
        next: NamedPipeServer,
    }

    impl Listener {
        pub fn open(_data: &Path, random: &str) -> io::Result<Self> {
            let name = format!(r"\\.\pipe\savrion-{random}");
            let rights = only_this_account()?;
            let next = instance(&name, rights, true)?;
            Ok(Self { name, rights, next })
        }

        pub fn name(&self) -> String {
            self.name.clone()
        }

        pub async fn accept(&mut self) -> io::Result<NamedPipeServer> {
            loop {
                self.next.connect().await?;
                let next = instance(&self.name, self.rights, false)?;
                let came = std::mem::replace(&mut self.next, next);
                let mut who = 0;
                // SAFETY: the pipe is open, and `who` lives until the call returns.
                let known =
                    unsafe { GetNamedPipeClientProcessId(came.as_raw_handle(), &mut who) } != 0;
                // What goes on after an agent can have no parent anymore, so that is looked up apart.
                if known && !started_by(who, std::process::id()) && !agents::is_ours(who) {
                    return Ok(came);
                }
            }
        }
    }

    /// If `who` was started by `above`, or by something that `above` started. Programs of an agent have the same rights
    /// as the window, so they could answer questions in your place. This stops the simple ways, not a clever one: a
    /// program can have another one started by Windows itself.
    pub fn started_by(who: u32, above: u32) -> bool {
        // SAFETY: plain calls with values that live long enough, and the handle is closed.
        let parents: HashMap<u32, u32> = unsafe {
            let list = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0);
            if list == INVALID_HANDLE_VALUE {
                return true;
            }
            let mut one = PROCESSENTRY32W {
                dwSize: size_of::<PROCESSENTRY32W>() as u32,
                ..zeroed()
            };
            let mut all = HashMap::new();
            let mut more = Process32FirstW(list, &mut one);
            while more != 0 {
                all.insert(one.th32ProcessID, one.th32ParentProcessID);
                more = Process32NextW(list, &mut one);
            }
            CloseHandle(list);
            all
        };
        let mut at = who;
        for _ in 0..64 {
            let Some(parent) = parents.get(&at).copied().filter(|p| *p != 0) else {
                return false;
            };
            // Windows uses numbers again. A real parent is older than its child.
            if !matches!((began(parent), began(at)), (Some(p), Some(a)) if p <= a) {
                return false;
            }
            if parent == above {
                return true;
            }
            at = parent;
        }
        true
    }

    fn began(id: u32) -> Option<u64> {
        // SAFETY: every pointer is to a local variable, and the handle is closed.
        unsafe {
            let process = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, id);
            if process.is_null() {
                return None;
            }
            let mut t: [FILETIME; 4] = zeroed();
            let [a, b, c, d] = &mut t;
            let ok = GetProcessTimes(process, a, b, c, d) != 0;
            CloseHandle(process);
            ok.then_some((u64::from(t[0].dwHighDateTime) << 32) | u64::from(t[0].dwLowDateTime))
        }
    }

    fn instance(name: &str, rights: usize, first: bool) -> io::Result<NamedPipeServer> {
        let mut attributes = SECURITY_ATTRIBUTES {
            nLength: size_of::<SECURITY_ATTRIBUTES>() as u32,
            lpSecurityDescriptor: rights as *mut _,
            bInheritHandle: 0,
        };
        // SAFETY: `attributes` is complete and lives until the call returns.
        unsafe {
            ServerOptions::new()
                .first_pipe_instance(first)
                .reject_remote_clients(true)
                .in_buffer_size(1 << 16)
                .out_buffer_size(1 << 18)
                .create_with_security_attributes_raw(name, (&raw mut attributes).cast())
        }
    }

    /// Names the account itself. "Owner" would be all administrators when Savrion runs as one.
    fn only_this_account() -> io::Result<usize> {
        // SAFETY: every pointer is to a local variable that lives long enough, and every result is checked.
        unsafe {
            let check = |ok: i32| {
                if ok == 0 {
                    Err(io::Error::last_os_error())
                } else {
                    Ok(())
                }
            };
            let mut token: HANDLE = null_mut();
            check(OpenProcessToken(
                GetCurrentProcess(),
                TOKEN_QUERY,
                &mut token,
            ))?;
            let mut user = [0u64; 32];
            let mut size = 0;
            let got = check(GetTokenInformation(
                token,
                TokenUser,
                user.as_mut_ptr().cast(),
                size_of_val(&user) as u32,
                &mut size,
            ));
            CloseHandle(token);
            got?;
            let mut sid = null_mut();
            check(ConvertSidToStringSidW(
                (*user.as_ptr().cast::<TOKEN_USER>()).User.Sid,
                &mut sid,
            ))?;
            let len = (0..).take_while(|i| *sid.add(*i) != 0).count();
            let text = String::from_utf16_lossy(std::slice::from_raw_parts(sid, len));
            LocalFree(sid.cast());
            let rule: Vec<u16> = format!("D:P(A;;GA;;;{text})\0").encode_utf16().collect();
            let mut rights = null_mut();
            check(ConvertStringSecurityDescriptorToSecurityDescriptorW(
                rule.as_ptr(),
                1,
                &mut rights,
                null::<u32>().cast_mut(),
            ))?;
            Ok(rights as usize)
        }
    }
}

#[cfg(unix)]
mod system {
    use super::*;
    use std::os::unix::fs::PermissionsExt;
    use tokio::net::{UnixListener, UnixStream};

    pub struct Listener(UnixListener, String);

    // Socket permissions alone are not enforced the same way on every Unix.
    // A matching account still has to pass Hello before it can become a window.
    fn check_peer(user: libc::uid_t, peer: io::Result<libc::uid_t>) -> io::Result<()> {
        if peer.is_ok_and(|uid| uid == user) {
            Ok(())
        } else {
            Err(io::ErrorKind::PermissionDenied.into())
        }
    }

    impl Listener {
        pub fn open(data: &Path, _random: &str) -> io::Result<Self> {
            let file = data.join("engine.sock");
            if crate::place::socket_present(data)? {
                std::fs::remove_file(&file)?;
            }
            let listener = UnixListener::bind(&file)?;
            std::fs::set_permissions(&file, PermissionsExt::from_mode(0o600))?;
            Ok(Self(listener, file.to_string_lossy().into_owned()))
        }

        pub fn name(&self) -> String {
            self.1.clone()
        }

        pub async fn accept(&mut self) -> io::Result<UnixStream> {
            // SAFETY: geteuid takes no arguments and has no preconditions.
            let user = unsafe { libc::geteuid() };
            self.accept_for(user).await
        }

        async fn accept_for(&mut self, user: libc::uid_t) -> io::Result<UnixStream> {
            let (stream, _) = self.0.accept().await?;
            check_peer(user, stream.peer_cred().map(|peer| peer.uid()))?;
            Ok(stream)
        }
    }

    #[cfg(test)]
    mod tests {
        use super::*;

        #[test]
        fn unix_peer_requires_a_confirmed_matching_account() {
            assert!(check_peer(501, Ok(501)).is_ok());
            for peer in [
                Ok(0),
                Ok(502),
                Err(io::ErrorKind::Unsupported.into()),
                Err(io::ErrorKind::Interrupted.into()),
            ] {
                assert_eq!(
                    check_peer(501, peer).unwrap_err().kind(),
                    io::ErrorKind::PermissionDenied
                );
            }
        }

        #[tokio::test]
        async fn unix_peer_rejection_closes_only_that_connection() {
            use std::os::unix::fs::MetadataExt;
            use tokio::io::AsyncReadExt;

            let temp = tempfile::tempdir().unwrap();
            std::fs::set_permissions(temp.path(), PermissionsExt::from_mode(0o700)).unwrap();
            let mut listener = Listener::open(temp.path(), "sample").unwrap();
            let mut first = UnixStream::connect(listener.name()).await.unwrap();
            // Simulate the wrong expected account without changing user or process credentials.
            let other = std::fs::metadata(temp.path()).unwrap().uid() ^ 1;
            let denied = listener.accept_for(other).await.unwrap_err();
            assert_eq!(denied.kind(), io::ErrorKind::PermissionDenied);
            assert_eq!(first.read(&mut [0]).await.unwrap(), 0);

            let _second = UnixStream::connect(listener.name()).await.unwrap();
            assert!(listener.accept().await.is_ok());
        }
    }
}

pub use system::Listener;

#[cfg(all(test, unix))]
#[tokio::test]
async fn listener_preserves_a_file_replacing_its_socket() {
    let temp = tempfile::tempdir().unwrap();
    let path = temp.path().join("engine.sock");
    std::fs::write(&path, "unrelated").unwrap();
    assert!(Listener::open(temp.path(), "sample").is_err());
    assert_eq!(std::fs::read_to_string(path).unwrap(), "unrelated");
}

#[cfg(all(test, windows))]
mod tests {
    use super::*;

    #[tokio::test]
    async fn programs_we_started_are_not_let_in() {
        let tmp = tempfile::tempdir().unwrap();
        let mut door = Listener::open(tmp.path(), &format!("test-{}", std::process::id())).unwrap();
        // A program started by a program that we started.
        let name = door.name().replace(r"\\.\pipe\", "");
        let open = format!(
            "$p=New-Object IO.Pipes.NamedPipeClientStream('.','{name}','InOut'); $p.Connect(9000); $p.ReadByte()"
        );
        let mut c = crate::hidden::command("cmd");
        c.args(["/c", "powershell", "-NoProfile", "-Command", &open])
            .stdout(std::process::Stdio::piped());
        let child = c.spawn().unwrap();
        let accepted = tokio::time::timeout(std::time::Duration::from_secs(120), async {
            // Not `spawn_blocking`: a test that fails would wait there for a program that waits for the test.
            let (tell, said) = tokio::sync::oneshot::channel();
            std::thread::spawn(move || tell.send(child.wait_with_output().unwrap()));
            tokio::select! {
                came = door.accept() => panic!("it was let in, or the door broke: {came:?}"),
                said = said => String::from_utf8_lossy(&said.unwrap().stdout).trim().to_owned(),
            }
        });
        assert_eq!(
            accepted.await.expect("the program ends in time"),
            "-1",
            "the connection is closed at once"
        );

        // This test itself wasn't started by the program behind this door, so a window like it gets in.
        assert!(!system::started_by(std::process::id(), u32::MAX));
    }
}
