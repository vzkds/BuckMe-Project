//! The door for Android: three functions called by the `br.buckme.app.NativeCore` class.

use crate::App;
use buckme_core::t;
use jni::objects::{JClass, JString};
use jni::sys::jstring;
use jni::JNIEnv;
use std::panic::{catch_unwind, AssertUnwindSafe};
use std::path::Path;
use std::sync::OnceLock;

static APP: OnceLock<App> = OnceLock::new();

fn read(env: &mut JNIEnv, s: &JString) -> Option<String> {
    if s.is_null() {
        return None;
    }
    env.get_string(s).ok().map(|s| s.into())
}

fn put_back(env: &JNIEnv, s: Option<String>) -> jstring {
    s.and_then(|s| env.new_string(s).ok()).map_or(std::ptr::null_mut(), |s| s.into_raw())
}

/// `folder`: where the data lives. `vault`: the saved connection string, if any. `system`: the
/// language of the phone, such as "pt-BR".
#[no_mangle]
pub extern "system" fn Java_br_buckme_app_NativeCore_open(mut env: JNIEnv, _: JClass, folder: JString, vault: JString, system: JString) {
    let (Some(folder), vault) = (read(&mut env, &folder), read(&mut env, &vault)) else { return };
    let system = read(&mut env, &system).unwrap_or_default();
    let _ = catch_unwind(|| match APP.get() {
        // the window was built again, maybe because the user changed the language of the phone
        Some(a) => a.set_system_language(&system),
        None => drop(APP.set(App::open(Path::new(&folder), vault.as_deref(), &system))),
    });
}

#[no_mangle]
pub extern "system" fn Java_br_buckme_app_NativeCore_call(mut env: JNIEnv, _: JClass, request: JString) -> jstring {
    let request = read(&mut env, &request).unwrap_or_default();
    // a bug of ours becomes a message on screen, never an app that closes by itself
    let r = catch_unwind(AssertUnwindSafe(|| APP.get().map(|a| a.handle(&request)))).ok().flatten();
    put_back(&env, Some(r.unwrap_or_else(|| serde_json::json!({ "error": t!("Something went wrong in here. Close the app and open it again.") }).to_string())))
}

/// The connection string that must go to the vault: null = nothing changed, empty = forget.
#[no_mangle]
pub extern "system" fn Java_br_buckme_app_NativeCore_vaultChanged(env: JNIEnv, _: JClass) -> jstring {
    put_back(&env, catch_unwind(|| APP.get().and_then(|a| a.vault_changed())).ok().flatten())
}
