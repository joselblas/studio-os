//! Credentials live in the macOS Keychain, never in SQLite and never in a webview payload.
//! No command here returns a secret value.

use crate::db::{self, Db};
use rusqlite::Connection;
use tauri::State;

const SERVICE: &str = "com.joseblas.studio-os";
/// Only these names may be stored. A command cannot be used to probe arbitrary Keychain items.
const ALLOWED: &[&str] = &["openai_api_key"];

pub trait SecretStore {
    fn get(&self, name: &str) -> Result<Option<String>, String>;
    fn set(&self, name: &str, value: &str) -> Result<(), String>;
    fn delete(&self, name: &str) -> Result<(), String>;
}

pub struct Keychain;

impl SecretStore for Keychain {
    fn get(&self, name: &str) -> Result<Option<String>, String> {
        let e = keyring::Entry::new(SERVICE, name).map_err(|e| e.to_string())?;
        match e.get_password() {
            Ok(v) => Ok(Some(v)),
            Err(keyring::Error::NoEntry) => Ok(None),
            Err(e) => Err(e.to_string()),
        }
    }
    fn set(&self, name: &str, value: &str) -> Result<(), String> {
        keyring::Entry::new(SERVICE, name).map_err(|e| e.to_string())?.set_password(value).map_err(|e| e.to_string())
    }
    fn delete(&self, name: &str) -> Result<(), String> {
        match keyring::Entry::new(SERVICE, name).map_err(|e| e.to_string())?.delete_credential() {
            Ok(()) | Err(keyring::Error::NoEntry) => Ok(()),
            Err(e) => Err(e.to_string()),
        }
    }
}

fn check_name(name: &str) -> Result<(), String> {
    if ALLOWED.contains(&name) { Ok(()) } else { Err(format!("unknown secret: {name}")) }
}

/// One-time move of a plaintext key out of SQLite. The setting is blanked only after the value
/// has been written to the store and read back identically; on any failure it is left untouched.
pub fn migrate_plaintext(conn: &Connection, store: &dyn SecretStore) -> Result<bool, String> {
    let plain = db::get_setting(conn, "openai_api_key").unwrap_or_default();
    if plain.trim().is_empty() {
        return Ok(false);
    }
    store.set("openai_api_key", &plain)?;
    match store.get("openai_api_key")? {
        Some(back) if back == plain => {
            db::set_setting(conn, "openai_api_key", "");
            Ok(true)
        }
        _ => Err("keychain read-back did not match; plaintext key left in place".into()),
    }
}

/// Used when building a provider: Rust reads the secret, the webview never does.
pub fn get_for_provider(name: &str) -> Option<String> {
    Keychain.get(name).ok().flatten()
}

#[tauri::command]
pub fn set_secret(db: State<Db>, name: String, value: String) -> Result<(), String> {
    check_name(&name)?;
    if value.trim().is_empty() {
        return Err("empty value; use delete to remove a secret".into());
    }
    Keychain.set(&name, value.trim())?;
    // Make sure no plaintext copy survives.
    if let Ok(conn) = db.0.lock() {
        db::set_setting(&conn, &name, "");
    }
    Ok(())
}

#[tauri::command]
pub fn delete_secret(name: String) -> Result<(), String> {
    check_name(&name)?;
    Keychain.delete(&name)
}

#[tauri::command]
pub fn secret_status(name: String) -> Result<bool, String> {
    check_name(&name)?;
    Ok(Keychain.get(&name)?.is_some())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::RefCell;
    use std::collections::HashMap;

    #[derive(Default)]
    struct Mem {
        m: RefCell<HashMap<String, String>>,
        corrupt: bool,
        fail: bool,
    }
    impl SecretStore for Mem {
        fn get(&self, n: &str) -> Result<Option<String>, String> {
            Ok(self.m.borrow().get(n).map(|v| if self.corrupt { format!("{v}x") } else { v.clone() }))
        }
        fn set(&self, n: &str, v: &str) -> Result<(), String> {
            if self.fail { return Err("locked".into()); }
            self.m.borrow_mut().insert(n.into(), v.into());
            Ok(())
        }
        fn delete(&self, n: &str) -> Result<(), String> {
            self.m.borrow_mut().remove(n);
            Ok(())
        }
    }

    fn conn_with(key: &str) -> Connection {
        let c = Connection::open_in_memory().unwrap();
        c.execute_batch("CREATE TABLE settings (key TEXT PRIMARY KEY, value TEXT NOT NULL);").unwrap();
        db::set_setting(&c, "openai_api_key", key);
        c
    }

    #[test]
    fn plaintext_key_moves_to_the_store_and_is_blanked() {
        let c = conn_with("sk-abc");
        let s = Mem::default();
        assert_eq!(migrate_plaintext(&c, &s), Ok(true));
        assert_eq!(s.get("openai_api_key").unwrap().as_deref(), Some("sk-abc"));
        assert_eq!(db::get_setting(&c, "openai_api_key").as_deref(), Some(""));
    }

    #[test]
    fn failure_leaves_the_plaintext_untouched() {
        let c = conn_with("sk-abc");
        assert!(migrate_plaintext(&c, &Mem { fail: true, ..Default::default() }).is_err());
        assert_eq!(db::get_setting(&c, "openai_api_key").as_deref(), Some("sk-abc"));
        let c = conn_with("sk-abc");
        assert!(migrate_plaintext(&c, &Mem { corrupt: true, ..Default::default() }).is_err());
        assert_eq!(db::get_setting(&c, "openai_api_key").as_deref(), Some("sk-abc"));
    }

    #[test]
    fn empty_setting_is_a_no_op_and_unknown_names_are_refused() {
        let c = conn_with("");
        assert_eq!(migrate_plaintext(&c, &Mem::default()), Ok(false));
        assert!(check_name("something_else").is_err());
        assert!(check_name("openai_api_key").is_ok());
    }
}
