//! Where a key is kept: Credential Manager on Windows, Keychain on macOS, and the Secret Service on Linux (GNOME Keyring,
//! KWallet). Nowhere else, also not when that store doesn't work: then the user hears so.

use crate::{Secret, Service};

#[cfg_attr(windows, path = "keys/win.rs")]
#[cfg_attr(target_os = "macos", path = "keys/mac.rs")]
#[cfg_attr(target_os = "linux", path = "keys/linux.rs")]
mod sys;

/// How the user knows that store.
pub const PLACE: &str = if cfg!(windows) {
    "Windows Credential Manager"
} else if cfg!(target_os = "macos") {
    "your Mac’s Keychain"
} else {
    "your system’s keyring"
};

/// The keys of one folder with data.
#[derive(Debug, Clone)]
pub struct Keys {
    group: String,
}

impl Keys {
    /// `group`: "Savrion" for the user's own data. Tests and other folders with data have a name of their own, so that they never
    /// touch those keys.
    pub fn new(group: &str) -> Self {
        Self {
            group: group.into(),
        }
    }

    fn name(&self, service: Service) -> String {
        format!("{}: {}", self.group, service.name())
    }

    /// Takes the place of an older one.
    pub fn put(&self, service: Service, key: &Secret) -> Result<(), String> {
        sys::put(&self.name(service), key.show().as_bytes()).map_err(|e| say("keep", &e))
    }

    /// None: there is none, also when somebody took it out by hand.
    pub fn get(&self, service: Service) -> Result<Option<Secret>, String> {
        let found = sys::get(&self.name(service)).map_err(|e| say("read", &e))?;
        Ok(found.and_then(|b| Secret::new(std::str::from_utf8(&b).ok()?)))
    }

    /// Fine when there is none.
    pub fn remove(&self, service: Service) -> Result<(), String> {
        sys::remove(&self.name(service)).map_err(|e| say("remove", &e))
    }
}

/// `why` is a number or a few words of the system. It never has the key in it.
fn say(what: &str, why: &str) -> String {
    format!("Savrion couldn’t {what} the key in {PLACE}. {why}")
}

#[cfg(test)]
mod tests {
    use super::*;

    /// With the real store of this computer, under a name that says what it is. It's gone at the end, also after a failure.
    #[test]
    fn a_key_is_kept_replaced_and_removed() {
        struct Clean(Keys);
        impl Drop for Clean {
            fn drop(&mut self) {
                let _ = self.0.remove(Service::OpenAi);
            }
        }
        let keys = Clean(Keys::new(&format!("Savrion test {}", std::process::id())));
        let key = |t: &str| Secret::new(t).unwrap();
        // A build machine without a desktop has no such store on Linux.
        if cfg!(target_os = "linux") && keys.0.put(Service::OpenAi, &key("made-up-first")).is_err()
        {
            println!("skipped: this computer has no keyring");
            return;
        }
        assert_eq!(keys.0.get(Service::ElevenLabs), Ok(None));
        keys.0.put(Service::OpenAi, &key("made-up-first")).unwrap();
        assert_eq!(keys.0.get(Service::OpenAi), Ok(Some(key("made-up-first"))));
        keys.0
            .put(Service::OpenAi, &key("made-up-second-one"))
            .unwrap();
        assert_eq!(
            keys.0.get(Service::OpenAi),
            Ok(Some(key("made-up-second-one")))
        );
        assert_eq!(keys.0.get(Service::ElevenLabs), Ok(None));
        keys.0.remove(Service::OpenAi).unwrap();
        assert_eq!(keys.0.get(Service::OpenAi), Ok(None));
        keys.0.remove(Service::OpenAi).unwrap();
    }
}
