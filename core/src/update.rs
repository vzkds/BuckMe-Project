//! The app version and the notice that a new one came out. The app only tells: whoever wants
//! it opens the project page and downloads it there. Nothing is downloaded or replaced here.
//!
//! A single version for PC and phone, the one in `core/Cargo.toml`: MAJOR.MINOR.PATCH.

use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

pub const VERSION: &str = env!("CARGO_PKG_VERSION");
/// Build number, which goes up with every change to the project. Only exists in what the
/// scripts build.
const BUILD: Option<&str> = option_env!("BUCKME_BUILD");

pub const PAGE_URL: &str = "https://github.com/vzkds/BuckMe-Project/releases/latest";
const LATEST_API: &str = "https://api.github.com/repos/vzkds/BuckMe-Project/releases/latest";

const INTERVAL: Duration = Duration::from_secs(6 * 3600);
const AFTER_FAILURE: Duration = Duration::from_secs(15 * 60);

/// "1.0.0" or "1.0.0 (build 21)".
pub fn full_version() -> String {
    match BUILD {
        Some(n) if !n.is_empty() => format!("{VERSION} (build {n})"),
        _ => VERSION.into(),
    }
}

#[derive(Clone, PartialEq, Debug)]
pub enum Status {
    /// No answer yet, or no internet: nothing can be said.
    Unknown,
    UpToDate,
    /// This version came out, newer than the app.
    New(String),
}

struct Inner {
    status: Status,
    fetching: bool,
    next_at: Option<Instant>,
}

/// Asks GitHub, in the background, which version is the newest.
#[derive(Clone)]
pub struct UpdateChecker(Arc<Mutex<Inner>>);

impl Default for UpdateChecker {
    fn default() -> Self {
        Self::with_status(Status::Unknown)
    }
}

impl UpdateChecker {
    pub fn with_status(status: Status) -> Self {
        UpdateChecker(Arc::new(Mutex::new(Inner { status, fetching: false, next_at: None })))
    }

    pub fn status(&self) -> Status {
        self.lock_state().status.clone()
    }

    fn lock_state(&self) -> std::sync::MutexGuard<'_, Inner> {
        self.0.lock().unwrap_or_else(|e| e.into_inner())
    }

    /// Can be called all the time: it only asks when it is due. `arrived` runs on
    /// another thread, when the status changes.
    pub fn check(&self, arrived: impl FnOnce() + Send + 'static) {
        if cfg!(any(test, feature = "test-support")) {
            return;
        }
        {
            let mut d = self.lock_state();
            if d.fetching || d.next_at.is_some_and(|t| Instant::now() < t) {
                return;
            }
            d.fetching = true;
        }
        let me = self.clone();
        std::thread::spawn(move || {
            let new_version = fetch().map(|v| compare(VERSION, &v));
            let changed = {
                let mut d = me.lock_state();
                d.fetching = false;
                d.next_at = Some(Instant::now() + if new_version.is_some() { INTERVAL } else { AFTER_FAILURE });
                // without an answer, what was already known stays
                let new_version = new_version.unwrap_or_else(|| d.status.clone());
                let changed = new_version != d.status;
                d.status = new_version;
                changed
            };
            if changed {
                arrived();
            }
        });
    }
}

fn fetch() -> Option<String> {
    parse_response(&crate::net::read(LATEST_API)?)
}

fn parse_response(json: &str) -> Option<String> {
    let v: serde_json::Value = serde_json::from_str(json).ok()?;
    let v = v["tag_name"].as_str()?.trim_start_matches(['v', 'V']);
    numbers(v).map(|(a, b, c)| format!("{a}.{b}.{c}"))
}

fn numbers(v: &str) -> Option<(u32, u32, u32)> {
    let mut p = v.split('.').map(|x| x.parse().ok());
    let n = (p.next()??, p.next()??, p.next()??);
    p.next().is_none().then_some(n)
}

fn compare(current: &str, published: &str) -> Status {
    if numbers(published) > numbers(current) {
        Status::New(published.into())
    } else {
        Status::UpToDate
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_announces_newer_versions() {
        for (current, published, new_version) in [
            ("1.0.0", "1.0.0", false),
            ("1.0.0", "1.0.1", true),
            ("1.0.9", "1.0.10", true),
            ("1.9.9", "1.10.0", true),
            ("1.1.0", "1.0.9", false),
            ("2.0.0", "1.9.9", false),
        ] {
            assert_eq!(compare(current, published) == Status::New(published.into()), new_version, "{current} and {published}");
        }
        assert!(numbers(VERSION).is_some());
    }

    #[test]
    fn reads_the_github_response() {
        assert_eq!(parse_response(r#"{"tag_name":"v1.2.3","name":"BuckMe 1.2.3"}"#).as_deref(), Some("1.2.3"));
        // repository without a published version, or an unusual tag
        assert_eq!(parse_response(r#"{"message":"Not Found"}"#), None);
        for t in ["test", "v1.2", "v1.2.3.4", "v1.2.3-beta"] {
            assert_eq!(parse_response(&format!(r#"{{"tag_name":"{t}"}}"#)), None, "{t}");
        }
    }
}
