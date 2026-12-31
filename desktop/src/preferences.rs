//! Preferences of this PC, in a file next to the data. They never go to the database:
//! each device can have its own.

use crate::app::Tab;
use crate::exchange::INTERVALS;
use buckme_core::{i18n, legacy};
use serde::{Deserialize, Serialize};
use std::io;
use std::path::Path;

const FILE: &str = "preferences.json";

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Preferences {
    /// A language code, or `i18n::AUTO` to follow Windows.
    pub language: String,
    pub animations: bool,
    /// The side menu starts open, with the page names.
    pub menu_open: bool,
    pub start_page: Tab,
    /// Currency the Exchange page shows first.
    pub convert_to: String,
    /// Minutes between two updates of the quotes.
    pub quote_minutes: u32,
}

impl Default for Preferences {
    fn default() -> Self {
        Preferences { language: i18n::AUTO.into(), animations: true, menu_open: false, start_page: Tab::Home, convert_to: "USD".into(), quote_minutes: 10 }
    }
}

impl Preferences {
    /// `data_file` is any file of the data folder. Without a file, or with an unreadable one, defaults apply.
    pub fn read(data_file: &Path) -> Self {
        let mut a: Self = std::fs::read_to_string(data_file.with_file_name(FILE)).ok().and_then(|t| legacy::read_json(&t).ok()).unwrap_or_default();
        if !INTERVALS.contains(&a.quote_minutes) {
            a.quote_minutes = Self::default().quote_minutes;
        }
        a
    }

    pub fn save(&self, data_file: &Path) -> io::Result<()> {
        let file = data_file.with_file_name(FILE);
        let tmp = file.with_extension("json.tmp");
        std::fs::write(&tmp, serde_json::to_string_pretty(self)?)?;
        std::fs::rename(&tmp, &file)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn saves_and_reads_preferences() {
        let folder = std::env::temp_dir().join(format!("buckme-preferences-{}", std::process::id()));
        std::fs::create_dir_all(&folder).unwrap();
        let data_file = folder.join("local-copy.json");
        assert_eq!(Preferences::read(&data_file), Preferences::default());
        let a = Preferences { language: "de".into(), animations: false, menu_open: true, start_page: Tab::Bills, convert_to: "EUR".into(), quote_minutes: 30 };
        a.save(&data_file).unwrap();
        assert_eq!(Preferences::read(&data_file), a);
        // a file from another version keeps whatever can be understood
        std::fs::write(folder.join(FILE), r#"{"menu_aberto":true,"cotacao_minutos":1,"future":1}"#).unwrap();
        assert_eq!(Preferences::read(&data_file), Preferences { menu_open: true, ..Default::default() });
        std::fs::write(folder.join(FILE), "broken").unwrap();
        assert_eq!(Preferences::read(&data_file), Preferences::default());
        std::fs::remove_dir_all(&folder).unwrap();
    }
}
