//! The database connection in the Windows password vault, and where the data lives on this PC.

use buckme_core::database::Address;
use buckme_core::sync::LOCAL_COPY_FILE;
use buckme_core::{legacy, t};
use std::path::PathBuf;

/// Another data folder (BUCKME_DATA) uses another connection.
fn entry(service: &str, name: &str) -> keyring::Result<keyring::Entry> {
    let account = if cfg!(test) {
        format!("test-{name}-{:?}", std::thread::current().id())
    } else {
        std::env::var("BUCKME_DATA").map(|p| format!("{name}:{p}")).unwrap_or_else(|_| name.into())
    };
    keyring::Entry::new(service, &account)
}

fn credential() -> keyring::Result<keyring::Entry> {
    entry("BuckMe", "database")
}

/// Where 1.0 kept it.
fn old_credential() -> keyring::Result<keyring::Entry> {
    entry("Cofrinho", "banco")
}

fn read(e: keyring::Result<keyring::Entry>) -> Option<Address> {
    legacy::read_json(&e.ok()?.get_password().ok()?).ok()
}

pub fn saved_address() -> Option<Address> {
    read(credential()).or_else(|| {
        let old = read(old_credential())?;
        // the old one only goes away after the new one is there for sure
        if save_address(&old).is_ok() && read(credential()).as_ref() == Some(&old) {
            let _ = old_credential().and_then(|e| e.delete_credential());
        }
        Some(old)
    })
}

pub fn save_address(e: &Address) -> Result<(), String> {
    let json = serde_json::to_string(e).map_err(|e| e.to_string())?;
    credential().and_then(|x| x.set_password(&json)).map_err(|e| t!("Windows did not keep the connection: {error}", error = e))
}

pub fn forget_address() {
    for e in [credential(), old_credential()].into_iter().flatten() {
        let _ = e.delete_credential();
    }
}

/// The file with the data: in Documents\BuckMe, or in the folder that the BUCKME_DATA
/// environment variable points to. The first time, brings what an old version left.
pub fn local_copy_file() -> (PathBuf, std::io::Result<()>) {
    if let Some(folder) = std::env::var_os("BUCKME_DATA").map(PathBuf::from) {
        return (folder.join(LOCAL_COPY_FILE), legacy::adopt_files(&folder, &folder));
    }
    let documents = dirs::document_dir().or_else(dirs::home_dir).unwrap_or_else(|| PathBuf::from("."));
    let folder = documents.join("BuckMe");
    let adopted = legacy::adopt_files(&documents.join(legacy::OLD_FOLDER), &folder).and_then(|_| legacy::adopt_files(&folder, &folder));
    (folder.join(LOCAL_COPY_FILE), adopted)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn windows_vault_stores_and_forgets() {
        let e = Address::read("postgresql://u:p@1@h.example:4086/b").unwrap();
        save_address(&e).unwrap();
        assert!(saved_address() == Some(e.clone()));
        forget_address();
        assert!(saved_address().is_none());

        // the connection kept by 1.0 moves to the new name
        let old = r#"{"host":"h.example","porta":4086,"usuario":"u","senha":"p@1","banco":"b","aceita_sem_tls":false}"#;
        old_credential().unwrap().set_password(old).unwrap();
        assert!(saved_address() == Some(e.clone()));
        assert!(old_credential().unwrap().get_password().is_err() && read(credential()) == Some(e));
        forget_address();
        assert!(saved_address().is_none());
    }
}
