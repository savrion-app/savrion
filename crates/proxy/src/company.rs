//! The proxy of a company, as the next stop on the way out.

use crate::problem;
use protocol::Problem;
use std::fmt;

/// The password stays in here. It's never in an event, an error, a log line or an answer to the agent.
#[derive(Clone, PartialEq)]
pub struct Company {
    pub(crate) host: String,
    pub(crate) port: u16,
    /// Ready for use as a header line, or empty.
    pub(crate) login: String,
}

impl fmt::Debug for Company {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        write!(f, "Company({}:{})", self.host, self.port)
    }
}

impl Company {
    /// Reads `host:port` or `http://name:password@host:port`.
    pub fn parse(text: &str) -> Result<Company, Problem> {
        // Never with the text in it: there may be a password in there.
        let bad = || problem("The address of the company proxy can't be read.", None);
        let rest = match text.split_once("://") {
            Some((scheme, rest)) if scheme.eq_ignore_ascii_case("http") => rest,
            Some(_) => {
                return Err(problem(
                    "This kind of company proxy doesn't work yet. Only http:// does.",
                    None,
                ));
            }
            None => text,
        };
        let rest = rest.trim_end_matches('/');
        let (login, place) = match rest.rsplit_once('@') {
            Some((login, place)) => (Some(login), place),
            None => (None, rest),
        };
        let (host, port) = match place.rsplit_once(':') {
            Some((host, port)) if !port.ends_with(']') => (host, port.parse().map_err(|_| bad())?),
            _ => (place, 80),
        };
        let host = host.trim_start_matches('[').trim_end_matches(']');
        let fine = |b: u8| b.is_ascii_alphanumeric() || b"-_.:".contains(&b);
        if host.is_empty() || !host.bytes().all(fine) || port == 0 {
            return Err(bad());
        }
        let company = Company {
            host: host.to_owned(),
            port,
            login: String::new(),
        };
        let Some(login) = login else {
            return Ok(company);
        };
        let (user, password) = login.split_once(':').unwrap_or((login, ""));
        let user = unescape(user).ok_or_else(bad)?;
        let password = unescape(password).ok_or_else(bad)?;
        Ok(company.login(&user, &password))
    }

    /// With a name and password, for example from the password store of the system.
    pub fn login(mut self, user: &str, password: &str) -> Company {
        let basic = base64(format!("{user}:{password}").as_bytes());
        self.login = format!("Proxy-Authorization: Basic {basic}\r\n");
        self
    }

    /// What the system says. None: there is no proxy. A problem: there is one, but we can't use it.
    pub fn from_system() -> Result<Option<Company>, Problem> {
        system::setting()?.map(|s| Company::parse(&s)).transpose()
    }
}

/// `%40` to `@`.
fn unescape(text: &str) -> Option<String> {
    let mut parts = text.split('%');
    let mut out = parts.next()?.as_bytes().to_vec();
    for part in parts {
        let hex = part
            .get(..2)
            .filter(|h| h.bytes().all(|b| b.is_ascii_hexdigit()))?;
        out.push(u8::from_str_radix(hex, 16).ok()?);
        out.extend(&part.as_bytes()[2..]);
    }
    String::from_utf8(out).ok()
}

pub(crate) fn base64(bytes: &[u8]) -> String {
    const LETTERS: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::new();
    for three in bytes.chunks(3) {
        let n = (0..3).fold(0, |n, i| n << 8 | usize::from(*three.get(i).unwrap_or(&0)));
        for i in 0..4 {
            let letter = LETTERS[n >> (18 - 6 * i) & 63];
            out.push(if i > three.len() { '=' } else { letter.into() });
        }
    }
    out
}

/// Windows writes one proxy for everything, or `http=a:80;https=b:81`. Nearly all traffic is https.
#[cfg(any(windows, test))]
fn choose(setting: &str) -> Option<&str> {
    let parts = || setting.split([';', ' ']).filter(|p| !p.is_empty());
    let of = |kind: &str| parts().find_map(|p| p.strip_prefix(kind)?.strip_prefix('='));
    of("https")
        .or_else(|| of("http"))
        .or_else(|| parts().find(|p| !p.contains('=')))
}

#[cfg(windows)]
mod system {
    use crate::problem;
    use protocol::Problem;
    use windows_sys::Win32::Foundation::GlobalFree;
    use windows_sys::Win32::Networking::WinHttp::{
        WINHTTP_CURRENT_USER_IE_PROXY_CONFIG, WinHttpGetIEProxyConfigForCurrentUser,
    };
    use windows_sys::core::PWSTR;

    /// The proxy under Settings, Network.
    pub fn setting() -> Result<Option<String>, Problem> {
        let mut found = WINHTTP_CURRENT_USER_IE_PROXY_CONFIG::default();
        // SAFETY: Windows fills the struct. The strings in it are ours, and `text` frees each one once.
        let (proxy, script) = unsafe {
            if WinHttpGetIEProxyConfigForCurrentUser(&mut found) == 0 {
                return Ok(None);
            }
            text(found.lpszProxyBypass);
            (text(found.lpszProxy), text(found.lpszAutoConfigUrl))
        };
        match proxy.as_deref().and_then(super::choose) {
            Some(proxy) => Ok(Some(proxy.to_owned())),
            None if script.is_some() => Err(problem(
                "Windows finds your company proxy with a script. That doesn't work yet. Fill in the proxy yourself.",
                None,
            )),
            None => Ok(None),
        }
    }

    /// SAFETY: `from` is null, or a string with a zero at the end that Windows made with GlobalAlloc.
    unsafe fn text(from: PWSTR) -> Option<String> {
        if from.is_null() {
            return None;
        }
        unsafe {
            let len = (0..).take_while(|i| *from.add(*i) != 0).count();
            let text = String::from_utf16_lossy(std::slice::from_raw_parts(from, len));
            GlobalFree(from.cast());
            Some(text).filter(|t| !t.is_empty())
        }
    }
}

#[cfg(not(windows))]
mod system {
    use protocol::Problem;

    /// What most programs on macOS and Linux look at.
    pub fn setting() -> Result<Option<String>, Problem> {
        let names = ["https_proxy", "HTTPS_PROXY", "http_proxy"];
        let found = names.iter().find_map(|n| std::env::var(n).ok());
        Ok(found.filter(|v| !v.is_empty()))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_an_address_and_never_shows_the_password() {
        let c = Company::parse("http://jan:p%40ss:word@proxy.corp.nl:8080/").unwrap();
        assert_eq!((c.host.as_str(), c.port), ("proxy.corp.nl", 8080));
        let login = base64(b"jan:p@ss:word");
        assert_eq!(c.login, format!("Proxy-Authorization: Basic {login}\r\n"));
        assert_eq!(format!("{c:?}"), "Company(proxy.corp.nl:8080)");
        assert_eq!(Company::parse("10.0.0.5:3128").unwrap().login, "");
        assert_eq!(Company::parse("[fd00::1]:3128").unwrap().host, "fd00::1");
        for bad in [
            "http://jan:hunter2@pro xy:80",
            "http://jan:hunter2%zz@proxy:80",
            "http://jan:hunter2@proxy:x",
            "socks://jan:hunter2@proxy:80",
            "http://jan:hunter2@",
            "http://jan:hunter2@proxy\r\nX: y:80",
        ] {
            let e = Company::parse(bad).unwrap_err();
            assert!(!format!("{e:?}").contains("hunter2"), "{bad}");
        }
    }

    #[test]
    fn a_login_can_never_add_a_header() {
        let c = Company::parse("p:80").unwrap().login("a\r\nX: y", "b");
        assert_eq!(c.login.matches("\r\n").count(), 1);
    }

    #[test]
    fn base64_like_everyone() {
        for (from, to) in [
            ("", ""),
            ("f", "Zg=="),
            ("fo", "Zm8="),
            ("foo", "Zm9v"),
            ("foob", "Zm9vYg=="),
        ] {
            assert_eq!(base64(from.as_bytes()), to);
        }
        assert_eq!(base64(&[255, 254, 253]), "//79");
    }

    #[test]
    fn the_setting_of_windows() {
        assert_eq!(choose("p:80"), Some("p:80"));
        assert_eq!(choose("http=a:80;https=b:81"), Some("b:81"));
        assert_eq!(choose("http=a:80;socks=c:1"), Some("a:80"));
        assert_eq!(choose("socks=c:1"), None);
        // Only that reading the real setting doesn't crash. What's in it differs.
        let _ = Company::from_system();
    }
}
