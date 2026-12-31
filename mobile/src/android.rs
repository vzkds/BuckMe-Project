//! The door for Android: three functions called by the `br.buckme.app.NativeCore` class.

use crate::App;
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

/// `folder`: where the data lives. `vault`: the saved connection string, if any.
#[no_mangle]
pub extern "system" fn Java_br_buckme_app_NativeCore_open(mut env: JNIEnv, _: JClass, folder: JString, vault: JString) {
    let (Some(folder), vault) = (read(&mut env, &folder), read(&mut env, &vault)) else { return };
    let _ = catch_unwind(|| APP.get_or_init(|| App::open(Path::new(&folder), vault.as_deref())));
}

#[no_mangle]
pub extern "system" fn Java_br_buckme_app_NativeCore_call(mut env: JNIEnv, _: JClass, request: JString) -> jstring {
    let request = read(&mut env, &request).unwrap_or_default();
    // a bug of ours becomes a message on screen, never an app that closes by itself
    let r = catch_unwind(AssertUnwindSafe(|| APP.get().map(|a| a.handle(&request)))).ok().flatten();
    put_back(&env, Some(r.unwrap_or_else(|| r#"{"error":"Algo deu errado aqui dentro. Feche o app e abra de novo."}"#.into())))
}

/// The connection string that must go to the vault: null = nothing changed, empty = forget.
#[no_mangle]
pub extern "system" fn Java_br_buckme_app_NativeCore_vaultChanged(env: JNIEnv, _: JClass) -> jstring {
    put_back(&env, catch_unwind(|| APP.get().and_then(|a| a.vault_changed())).ok().flatten())
}
