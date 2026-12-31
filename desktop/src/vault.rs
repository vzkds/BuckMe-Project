//! The database connection in the Windows password vault, and where the data lives on this PC.

use buckme_core::database::Address;
use std::path::PathBuf;

/// Another data file (BUCKME_DATA) uses another connection.
fn credential() -> keyring::Result<keyring::Entry> {
    let account = if cfg!(test) {
        format!("test-{:?}", std::thread::current().id())
    } else {
        std::env::var("BUCKME_DATA").map(|p| format!("banco:{p}")).unwrap_or_else(|_| "banco".into())
    };
    // first name of the app; changing it here would lose the saved connection
    keyring::Entry::new("Cofrinho", &account)
}

pub fn saved_address() -> Option<Address> {
    serde_json::from_str(&credential().ok()?.get_password().ok()?).ok()
}

pub fn save_address(e: &Address) -> Result<(), String> {
    let json = serde_json::to_string(e).map_err(|e| e.to_string())?;
    credential().and_then(|x| x.set_password(&json)).map_err(|e| format!("O Windows não guardou a conexão: {e}"))
}

pub fn forget_address() {
    if let Ok(e) = credential() {
        let _ = e.delete_credential();
    }
}

/// File of old versions of the app: dados.json, in Documents\BuckMe, or in
/// Documents\Minhas Finanças for whoever already used the app under that name.
/// Today it is only read on the first run; the local copy sits next to it (sync::local_copy_path).
/// (the BUCKME_DATA environment variable points to another one).
pub fn data_path() -> PathBuf {
    if let Ok(p) = std::env::var("BUCKME_DATA") {
        return PathBuf::from(p);
    }
    let base = dirs::document_dir()
        .or_else(dirs::home_dir)
        .unwrap_or_else(|| PathBuf::from("."));
    let old_dir = base.join("Minhas Finanças");
    if old_dir.is_dir() { old_dir } else { base.join("BuckMe") }.join("dados.json")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn windows_vault_stores_and_forgets() {
        let e = Address::read("postgresql://u:p@1@h.exemplo:4086/b").unwrap();
        save_address(&e).unwrap();
        assert!(saved_address() == Some(e));
        forget_address();
        assert!(saved_address().is_none());
    }
}
