//! Keys of services such as Google Drive and Onshape, in the key store of the system: Keychain on macOS, Credential Manager on Windows. A key is never
//! written into a file, a project or the log. The window can set a key but cannot read it. The token of the team is here too.

use std::collections::HashMap;
use std::sync::{Mutex, MutexGuard};

static MEMORY: Mutex<Option<HashMap<String, String>>> = Mutex::new(None);

fn memory() -> MutexGuard<'static, Option<HashMap<String, String>>> {
    MEMORY.lock().unwrap_or_else(|e| e.into_inner())
}

/// For tests: they must not touch the keys of the person. Everything is forgotten when the process ends.
pub fn keep_in_memory() {
    memory().get_or_insert_default();
}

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

pub fn available() -> bool {
    store::AVAILABLE || memory().is_some()
}

pub fn get(name: &str) -> Option<String> {
    match &*memory() {
        Some(m) => m.get(name).cloned(),
        None => store::get(name),
    }
}

/// An empty text deletes it
pub fn set(name: &str, secret: &str) -> Result<(), String> {
    match &mut *memory() {
        Some(m) if secret.is_empty() => drop(m.remove(name)),
        Some(m) => drop(m.insert(name.into(), secret.into())),
        None => return store::set(name, secret),
    }
    Ok(())
}
