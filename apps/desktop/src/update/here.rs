//! What Windows does for an update: fetching, sums, signatures. Its own parts for that are kept safe by Windows Update, and they
//! make our programs no larger.

use std::fs::File;
use std::io::{self, Read};
use std::path::Path;
use std::ptr::{null, null_mut};
use windows_sys::Win32::Networking::WinHttp::*;
use windows_sys::Win32::Security::Cryptography::*;
use windows_sys::Win32::Storage::FileSystem::{
    GetDiskFreeSpaceExW, GetFileVersionInfoSizeW, GetFileVersionInfoW, VS_FIXEDFILEINFO,
    VerQueryValueW,
};

fn wide(s: &std::ffi::OsStr) -> Vec<u16> {
    std::os::windows::ffi::OsStrExt::encode_wide(s)
        .chain([0])
        .collect()
}

/// The version that stands in a program. Setup compares the same one, so the two never disagree.
pub fn version_of(exe: &Path) -> Option<super::release::Version> {
    let name = wide(exe.as_os_str());
    // SAFETY: the name ends with a 0, the block is as large as Windows asked for, and what is read lies in it.
    unsafe {
        let size = GetFileVersionInfoSizeW(name.as_ptr(), null_mut());
        let mut block = vec![0u8; size as usize];
        if size == 0 || GetFileVersionInfoW(name.as_ptr(), 0, size, block.as_mut_ptr().cast()) == 0
        {
            return None;
        }
        let (mut at, mut len) = (null_mut(), 0);
        let root = [b'\\' as u16, 0];
        if VerQueryValueW(block.as_ptr().cast(), root.as_ptr(), &mut at, &mut len) == 0
            || (len as usize) < size_of::<VS_FIXEDFILEINFO>()
        {
            return None;
        }
        let v: VS_FIXEDFILEINFO = std::ptr::read_unaligned(at.cast());
        Some((
            v.dwFileVersionMS >> 16,
            v.dwFileVersionMS & 0xffff,
            v.dwFileVersionLS >> 16,
        ))
    }
}

/// How many bytes this user can still write there.
pub fn free(folder: &Path) -> Option<u64> {
    let mut free = 0;
    let name = wide(folder.as_os_str());
    // SAFETY: the name ends with a 0.
    (unsafe { GetDiskFreeSpaceExW(name.as_ptr(), &mut free, null_mut(), null_mut()) } != 0)
        .then_some(free)
}

pub struct Sum(BCRYPT_HASH_HANDLE);

impl Sum {
    pub fn new() -> Option<Sum> {
        let mut h = null_mut();
        // SAFETY: a handle of Windows for SHA-256, and no memory or secret of our own.
        (unsafe {
            BCryptCreateHash(
                BCRYPT_SHA256_ALG_HANDLE,
                &mut h,
                null_mut(),
                0,
                null(),
                0,
                0,
            )
        } >= 0)
            .then_some(Sum(h))
    }
    pub fn add(&mut self, bytes: &[u8]) {
        for part in bytes.chunks(1 << 30) {
            // SAFETY: the handle is ours until drop, and the length is that of the part. A failure shows at the end.
            unsafe { BCryptHashData(self.0, part.as_ptr(), part.len() as u32, 0) };
        }
    }
    pub fn done(self) -> Option<[u8; 32]> {
        let mut out = [0; 32];
        // SAFETY: SHA-256 is 32 bytes.
        (unsafe { BCryptFinishHash(self.0, out.as_mut_ptr(), 32, 0) } >= 0).then_some(out)
    }
}

impl Drop for Sum {
    fn drop(&mut self) {
        // SAFETY: made in `new`, and gone only here.
        unsafe { BCryptDestroyHash(self.0) };
    }
}

pub fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

fn unhex<const N: usize>(text: &str) -> Option<[u8; N]> {
    let mut out = [0; N];
    if text.len() != 2 * N || !text.bytes().all(|b| b.is_ascii_hexdigit()) {
        return None;
    }
    for (i, b) in out.iter_mut().enumerate() {
        *b = u8::from_str_radix(&text[2 * i..2 * i + 2], 16).ok()?;
    }
    Some(out)
}

pub fn sum_of(file: &mut File) -> io::Result<String> {
    let mut sum = Sum::new().ok_or_else(io::Error::last_os_error)?;
    let mut part = vec![0; 1 << 16];
    loop {
        match file.read(&mut part)? {
            0 => break,
            n => sum.add(&part[..n]),
        }
    }
    sum.done()
        .map(|s| hex(&s))
        .ok_or_else(io::Error::last_os_error)
}

/// ECDSA with P-256 and SHA-256. `key` is the point, x and then y. `signature` is r and then s. All in hex.
pub fn signed(key: &str, message: &[u8], signature: &str) -> bool {
    let check = || {
        let (point, signature) = (unhex::<64>(key)?, unhex::<64>(signature)?);
        let mut sum = Sum::new()?;
        sum.add(message);
        let sum = sum.done()?;
        let mut blob = Vec::with_capacity(72);
        blob.extend(BCRYPT_ECDSA_PUBLIC_P256_MAGIC.to_le_bytes());
        blob.extend(32u32.to_le_bytes());
        blob.extend(point);
        let mut k = null_mut();
        // SAFETY: every pointer comes with its own length, and the key is given back. Windows checks that the point is one.
        unsafe {
            let alg = BCRYPT_ECDSA_P256_ALG_HANDLE;
            let blob_kind = BCRYPT_ECCPUBLIC_BLOB;
            if BCryptImportKeyPair(
                alg,
                null_mut(),
                blob_kind,
                &mut k,
                blob.as_ptr(),
                blob.len() as u32,
                0,
            ) < 0
            {
                return None;
            }
            let ok =
                BCryptVerifySignature(k, null(), sum.as_ptr(), 32, signature.as_ptr(), 64, 0) == 0;
            BCryptDestroyKey(k);
            Some(ok)
        }
    };
    check() == Some(true)
}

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

struct Handle(*mut core::ffi::c_void);
impl Drop for Handle {
    fn drop(&mut self) {
        if !self.0.is_null() {
            // SAFETY: ours, and gone only here.
            unsafe { WinHttpCloseHandle(self.0) };
        }
    }
}

/// Fetches an address, with the proxy of Windows. It sends no cookies, no version and nothing else about the user. Windows
/// itself refuses to go from https to http.
pub fn get(address: &str, mut take: impl FnMut(&[u8]) -> io::Result<()>) -> Result<(), Miss> {
    let url = tauri::Url::parse(address).map_err(|_| Miss::Broken)?;
    let safe = url.scheme() == "https";
    let (Some(host), Some(port)) = (url.host_str(), url.port_or_known_default()) else {
        return Err(Miss::Broken);
    };
    // Plain http is only for tests.
    if !safe && host != "127.0.0.1" {
        return Err(Miss::Broken);
    }
    let text = |s: &str| wide(s.as_ref());
    let (name, host, verb, path) = (text("Savrion"), text(host), text("GET"), text(url.path()));
    // SAFETY: all texts end with a 0 and live until the end, every handle is closed in the right order, and each length is that
    // of the memory next to it.
    unsafe {
        let session = Handle(WinHttpOpen(
            name.as_ptr(),
            WINHTTP_ACCESS_TYPE_AUTOMATIC_PROXY,
            null(),
            null(),
            0,
        ));
        if session.0.is_null() {
            return Err(Miss::Away);
        }
        WinHttpSetTimeouts(session.0, 15_000, 15_000, 30_000, 30_000);
        let to = Handle(WinHttpConnect(session.0, host.as_ptr(), port, 0));
        if to.0.is_null() {
            return Err(Miss::Away);
        }
        let flags = if safe { WINHTTP_FLAG_SECURE } else { 0 };
        let ask = Handle(WinHttpOpenRequest(
            to.0,
            verb.as_ptr(),
            path.as_ptr(),
            null(),
            null(),
            null(),
            flags,
        ));
        if ask.0.is_null() {
            return Err(Miss::Away);
        }
        let off = WINHTTP_DISABLE_COOKIES;
        WinHttpSetOption(
            ask.0,
            WINHTTP_OPTION_DISABLE_FEATURE,
            (&raw const off).cast(),
            4,
        );
        if WinHttpSendRequest(ask.0, null(), 0, null(), 0, 0, 0) == 0
            || WinHttpReceiveResponse(ask.0, null_mut()) == 0
        {
            return Err(Miss::Away);
        }
        let (mut status, mut len) = (0u32, 4u32);
        let what = WINHTTP_QUERY_STATUS_CODE | WINHTTP_QUERY_FLAG_NUMBER;
        if WinHttpQueryHeaders(
            ask.0,
            what,
            null(),
            (&raw mut status).cast(),
            &mut len,
            null_mut(),
        ) == 0
        {
            return Err(Miss::Broken);
        }
        match status {
            200 => {}
            404 => return Err(Miss::Missing),
            _ => return Err(Miss::Broken),
        }
        let mut part = vec![0u8; 1 << 16];
        loop {
            let mut came = 0;
            if WinHttpReadData(
                ask.0,
                part.as_mut_ptr().cast(),
                part.len() as u32,
                &mut came,
            ) == 0
            {
                return Err(Miss::Broken);
            }
            if came == 0 {
                return Ok(());
            }
            take(&part[..came as usize]).map_err(Miss::Kept)?;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;
    use std::net::TcpListener;

    /// Made once with Node, as packaging/release.mjs does. The other half of this key is nowhere.
    const KEY: &str = "dcf14bc075d7a28c74a74b04f3a0426a4b11edcfb8ec5c20d43ed7f5e209f318f6a1777688b5960dbd51f135e9cf88644819407d032b1c5b5687005f9a304085";
    const SIGNATURE: &str = "5b13ce4af9e9c52d9854a9e5498262f86c888524ffaf72c2e745fb07ea1584bab3b1927e7162f2a65f84000c98fa37d822a9421dfaa48f1706ffd1f849b057a1";

    #[test]
    fn a_signature_of_node_counts_and_nothing_else() {
        let other = |text: &str| {
            text.replacen(&text[..1], if text.starts_with('1') { "2" } else { "1" }, 1)
        };
        assert!(signed(KEY, b"Savrion 0.2.0", SIGNATURE));
        assert!(!signed(KEY, b"Savrion 0.2.1", SIGNATURE));
        assert!(!signed(KEY, b"Savrion 0.2.0", &other(SIGNATURE)));
        assert!(
            !signed(&other(KEY), b"Savrion 0.2.0", SIGNATURE),
            "another key, or no point at all"
        );
        for bad in ["", "00", &"0".repeat(128), &"zz".repeat(64)] {
            assert!(
                !signed(KEY, b"Savrion 0.2.0", bad) && !signed(bad, b"Savrion 0.2.0", SIGNATURE)
            );
        }
        let mut sum = Sum::new().unwrap();
        sum.add(b"ab");
        sum.add(b"c");
        assert_eq!(
            hex(&sum.done().unwrap()),
            "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"
        );
    }

    /// Answers once with these bytes, and gives what was asked.
    fn server(answer: &'static str) -> (String, std::thread::JoinHandle<String>) {
        let l = TcpListener::bind("127.0.0.1:0").unwrap();
        let at = format!("http://{}/list.txt?x=1", l.local_addr().unwrap());
        let asked = std::thread::spawn(move || {
            let (mut s, _) = l.accept().unwrap();
            let mut got = vec![0; 4096];
            let n = s.read(&mut got).unwrap();
            s.write_all(answer.as_bytes()).unwrap();
            String::from_utf8_lossy(&got[..n]).into_owned()
        });
        (at, asked)
    }

    #[test]
    fn it_fetches_whole_files_and_tells_what_went_wrong() {
        let fetch = |at: &str| {
            let mut all: Vec<u8> = vec![];
            get(at, |b| {
                all.extend(b);
                Ok(())
            })
            .map(|()| all)
        };
        let (at, asked) = server(
            "HTTP/1.1 200 OK\r\nContent-Length: 5\r\nSet-Cookie: a=b\r\nConnection: close\r\n\r\nhello",
        );
        assert_eq!(fetch(&at).ok().unwrap(), b"hello");
        let asked = asked.join().unwrap();
        // Nothing about the user or this version goes along.
        let lines: Vec<_> = asked
            .lines()
            .filter(|l| !l.is_empty())
            .map(|l| l.split(':').next().unwrap())
            .collect();
        assert_eq!(
            lines,
            ["GET /list.txt HTTP/1.1", "Connection", "User-Agent", "Host"],
            "{asked}"
        );
        assert!(asked.contains("User-Agent: Savrion\r\n"), "{asked}");

        let (at, _t) =
            server("HTTP/1.1 404 Not Found\r\nContent-Length: 5\r\nConnection: close\r\n\r\nhello");
        assert!(matches!(fetch(&at), Err(Miss::Missing)));
        let (at, _t) = server(
            "HTTP/1.1 500 Server Error\r\nContent-Length: 5\r\nConnection: close\r\n\r\nhello",
        );
        assert!(matches!(fetch(&at), Err(Miss::Broken)));
        let (at, _t) =
            server("HTTP/1.1 200 OK\r\nContent-Length: 500\r\nConnection: close\r\n\r\nhalf");
        // Windows doesn't always say so, and then the size does.
        assert!(fetch(&at).map_or(true, |b| b.len() < 500));
        let (at, _t) =
            server("HTTP/1.1 200 OK\r\nContent-Length: 5\r\nConnection: close\r\n\r\nhello");
        assert!(matches!(
            get(&at, |_| Err(io::ErrorKind::StorageFull.into())),
            Err(Miss::Kept(_))
        ));
        let gone = TcpListener::bind("127.0.0.1:0")
            .unwrap()
            .local_addr()
            .unwrap();
        assert!(matches!(fetch(&format!("http://{gone}/")), Err(Miss::Away)));
        assert!(
            matches!(fetch("http://example.invalid/"), Err(Miss::Broken)),
            "only https, outside of a test"
        );
    }
}
