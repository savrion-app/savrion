//! The address of a remote that has a sign-in in it, such as `https://me:token@github.com/me/shop`. Git starts a helper with
//! the whole address on its command line, and every program of this computer can read that. So Git gets the address without
//! the sign-in, and the sign-in as variables, which a program of another account can't read.

use crate::run::Run;

/// Where Git really goes.
#[derive(Debug, PartialEq)]
pub(crate) struct Address {
    /// Without a name, a password or a token.
    pub clean: String,
    /// None: the address has no sign-in, and Git finds its own way with the user's settings.
    sign_in: Option<SignIn>,
}

#[derive(Debug, PartialEq)]
struct SignIn {
    name: String,
    key: Option<String>,
}

impl Address {
    /// `rules`: the user's `insteadOf` and `pushInsteadOf`, because the sign-in can be in one of those.
    pub fn of(url: &str, rules: &[(String, String)], pushes: bool) -> Address {
        let rewritten = |end: &str| {
            let all = rules.iter().filter_map(|(key, from)| {
                let to = key.strip_prefix("url.")?.strip_suffix(end)?;
                Some((url.strip_prefix(from.as_str())?, to))
            });
            // As Git does: the longest one counts.
            all.min_by_key(|(rest, _)| rest.len()).map(|(rest, to)| format!("{to}{rest}"))
        };
        let push = if pushes { rewritten(".pushinsteadof") } else { None };
        let real = push.or_else(|| rewritten(".insteadof"));
        let (clean, sign_in) = split(real.as_deref().unwrap_or(url));
        match sign_in {
            Some(_) => Address { clean, sign_in },
            // A rewrite can remove a sign-in too. Don't pass the original to Git in that case.
            None if real.is_some() && split(url).1.is_some() => Address { clean, sign_in },
            // Otherwise Git can do the rewrite itself.
            None => Address { clean: url.into(), sign_in },
        }
    }

    pub fn signed(&self) -> bool {
        self.sign_in.is_some()
    }

    /// `more`: other settings that may not be on the command line either.
    pub fn tell(&self, run: Run<'static>, more: Vec<(String, String)>) -> Run<'static> {
        let mut all = more;
        let mut run = run;
        if let Some(s) = &self.sign_in {
            // As long as the address, so no shorter rule of the user puts the sign-in back.
            for rule in ["insteadOf", "pushInsteadOf"] {
                all.push((format!("url.{}.{rule}", self.clean), self.clean.clone()));
            }
            // Only for this host, also when it sends Git somewhere else.
            let host = self.clean.split('/').take(3).collect::<Vec<_>>().join("/");
            if let Some(key) = &s.key {
                all.push(("credential.helper".into(), String::new()));
                all.push((format!("credential.{host}.helper"), HELPER.into()));
                run = run.env("SAVRION_GIT_NAME", &s.name).env("SAVRION_GIT_KEY", key);
            } else {
                all.push((format!("credential.{host}.username"), s.name.clone()));
            }
        }
        run = run.env("GIT_CONFIG_COUNT", all.len().to_string());
        for (n, (key, value)) in all.iter().enumerate() {
            run = run.env(&format!("GIT_CONFIG_KEY_{n}"), key).env(&format!("GIT_CONFIG_VALUE_{n}"), value);
        }
        run
    }
}

/// Git runs this in its own shell when the other side asks who it is. `printf` is a part of that shell, so this starts no
/// program that would have the key on its command line.
const HELPER: &str =
    r#"!f() { test "$1" = get && printf 'username=%s\npassword=%s\n' "$SAVRION_GIT_NAME" "$SAVRION_GIT_KEY"; }; f"#;

/// The address without the sign-in, and that sign-in. A name for ssh, as in `ssh://git@`, isn't one.
fn split(url: &str) -> (String, Option<SignIn>) {
    let plain = || (url.to_string(), None);
    let Some((kind, rest)) = url.split_once("://") else { return plain() };
    if !["https", "http"].iter().any(|k| kind.eq_ignore_ascii_case(k)) {
        return plain();
    }
    let (host, path) = rest.split_at(rest.find(['/', '?', '#']).unwrap_or(rest.len()));
    let Some((who, host)) = host.rsplit_once('@') else { return plain() };
    let (name, key) = who.split_once(':').map_or((who, None), |(name, key)| (name, Some(decoded(key))));
    (format!("{kind}://{host}{path}"), Some(SignIn { name: decoded(name), key }))
}

/// `%40` is `@`.
fn decoded(text: &str) -> String {
    let (bytes, mut out, mut i) = (text.as_bytes(), vec![], 0);
    while i < bytes.len() {
        let hex = |b: Option<&u8>| b.and_then(|b| (*b as char).to_digit(16));
        match (bytes[i], hex(bytes.get(i + 1)), hex(bytes.get(i + 2))) {
            (b'%', Some(a), Some(b)) => {
                out.push((a * 16 + b) as u8);
                i += 3;
            }
            (b, ..) => {
                out.push(b);
                i += 1;
            }
        }
    }
    // It can't have a line end, or it could tell Git more than a password.
    String::from_utf8_lossy(&out).chars().filter(|c| !c.is_control()).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rules(all: &[(&str, &str)]) -> Vec<(String, String)> {
        all.iter().map(|(a, b)| (a.to_string(), b.to_string())).collect()
    }

    #[test]
    fn privacy_a_git_rewrite_does_not_restore_the_original_sign_in() {
        let all = rules(&[("url.git@example.invalid:.insteadof", "https://person:pretend-pass@example.invalid/")]);
        let address = Address::of("https://person:pretend-pass@example.invalid/shop", &all, false);
        assert!(!address.clean.contains("pretend-pass"));
    }

    #[test]
    fn the_sign_in_is_taken_out_of_every_kind_of_address() {
        let of = |url: &str| Address::of(url, &[], false);
        let has = |name: &str, key: Option<&str>| Some(SignIn { name: name.into(), key: key.map(String::from) });
        for (url, name, key) in [
            ("https://sam:ghp_1@github.com/tide/pool.git", "sam", Some("ghp_1")),
            ("https://ghp_1@github.com/tide/pool.git", "ghp_1", None),
            ("HTTPS://s%40m:a%3Ab@github.com/tide/pool.git", "s@m", Some("a:b")),
            ("https://sam:a@b@github.com/tide/pool.git", "sam", Some("a@b")),
            ("https://sam:@github.com/tide/pool.git", "sam", Some("")),
        ] {
            let a = of(url);
            assert!(a.clean.ends_with("://github.com/tide/pool.git"), "{a:?}");
            assert_eq!(a.sign_in, has(name, key), "{url}");
        }
        for url in ["https://github.com/a/b@2.git", "ssh://git@github.com/a/b", "git@github.com:a/b.git", r"C:\a@b\c"] {
            assert_eq!(of(url), Address { clean: url.into(), sign_in: None });
        }
    }

    /// Git itself asks for the sign-in, as it does when the other side wants one.
    #[test]
    fn git_gets_the_sign_in_for_this_host_only() {
        let dir = tempfile::tempdir().unwrap();
        let git = crate::Git::new(dir.path().join("data")).unwrap();
        let none = dir.path().join("no-settings");
        let fill = |url: &str, host: &str| {
            let run = git.reach(dir.path(), &crate::Net::default(), url, false).unwrap();
            let run = run.env("GIT_CONFIG_GLOBAL", &none).env("GIT_CONFIG_NOSYSTEM", "1");
            run.args(["credential", "fill"]).input(format!("protocol=https\nhost={host}\n\n")).run().unwrap()
        };
        let said = fill("https://sam:gh%40%25p$1'\"@pool.invalid/tide/pool", "pool.invalid");
        let said = String::from_utf8_lossy(&said.out).into_owned();
        assert!(said.contains("username=sam\n") && said.contains("password=gh@%p$1'\"\n"), "{said}");
        assert_ne!(fill("https://sam:ghp_1@pool.invalid/tide/pool", "other.invalid").code, 0);
        // Only a name: the key comes from the user's own settings, and here they have none.
        let name = fill("https://sam@pool.invalid/tide/pool", "pool.invalid");
        assert!(name.code != 0 && name.err.contains("Password for"), "{}", name.err);
    }

    #[test]
    fn a_rule_of_the_user_can_have_it_too() {
        let all = rules(&[
            ("url.https://x:ghp_1@github.com/.insteadof", "https://github.com/"),
            ("url.git@github.com:.pushinsteadof", "https://github.com/"),
            ("url.https://x:ghp_2@github.com/tide/.insteadof", "https://github.com/tide/"),
        ]);
        let a = Address::of("https://github.com/tide/pool", &all, false);
        assert_eq!((a.clean.as_str(), a.signed()), ("https://github.com/tide/pool", true));
        assert_eq!(a.sign_in.unwrap().key.as_deref(), Some("ghp_2"));
        // A push goes another way, and Git does that itself.
        let a = Address::of("https://github.com/tide/pool", &all, true);
        assert_eq!((a.clean.as_str(), a.signed()), ("https://github.com/tide/pool", false));
    }
}
