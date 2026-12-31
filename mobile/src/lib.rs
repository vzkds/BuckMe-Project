//! The phone app, without the part of each system: the screen (in `ui/`) sends a JSON
//! command and gets a JSON answer. Android calls it through `android.rs`; on iPhone it
//! would be just another door to the same `App::call`.

mod app;
mod commands;

#[cfg(target_os = "android")]
mod android;

pub use app::App;
