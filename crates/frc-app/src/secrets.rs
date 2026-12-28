//! Keys of providers, in the key store of the system: Keychain on macOS, Credential Manager on Windows. A key is never
//! written into a file, a project or the log. The window can set a key but cannot read it.

#[cfg(any(target_os = "macos", windows))]
mod store {
    pub const AVAILABLE: bool = true;

    fn entry(provider: &str) -> Result<keyring::Entry, String> {
        keyring::Entry::new("org.frcdesign.app", provider).map_err(|e| e.to_string())
    }

    pub fn get(provider: &str) -> Option<String> {
        entry(provider).ok()?.get_password().ok()
    }

    pub fn set(provider: &str, key: &str) -> Result<(), String> {
        let entry = entry(provider)?;
        let result = if key.is_empty() { entry.delete_credential() } else { entry.set_password(key) };
        match result {
            Err(keyring::Error::NoEntry) => Ok(()),
            other => other.map_err(|e| format!("the key store of the system refused: {e}")),
        }
    }
}

#[cfg(not(any(target_os = "macos", windows)))]
mod store {
    pub const AVAILABLE: bool = false;

    pub fn get(_: &str) -> Option<String> {
        None
    }

    pub fn set(_: &str, _: &str) -> Result<(), String> {
        Err("this system has no supported key store".into())
    }
}

pub use store::{AVAILABLE, get, set};
