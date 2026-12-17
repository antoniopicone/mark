//! Localization for Mark desktop (English and Italian).
//!
//! Settings store `"auto"`, `"en"`, or `"it"`. `"auto"` follows the OS locale
//! (defaulting to English in tests so existing assertions stay deterministic).

use std::collections::HashMap;
use std::sync::OnceLock;

use serde::Deserialize;

#[derive(Deserialize)]
struct Catalog {
    values: HashMap<String, String>,
}

impl Catalog {
    fn lookup(&'static self, key: &'static str) -> Option<&'static str> {
        self.values.get(key).map(String::as_str)
    }
}

fn en_catalog() -> &'static Catalog {
    static CATALOG: OnceLock<Catalog> = OnceLock::new();
    CATALOG.get_or_init(|| serde_json::from_str(include_str!("../locales/en.json")).expect("invalid en locale"))
}

fn it_catalog() -> &'static Catalog {
    static CATALOG: OnceLock<Catalog> = OnceLock::new();
    CATALOG.get_or_init(|| serde_json::from_str(include_str!("../locales/it.json")).expect("invalid it locale"))
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Lang {
    En,
    It,
}

impl Lang {
    /// Returns a translated string from the external locale catalog.
    pub fn t(self, key: &'static str) -> &'static str {
        match self {
            Lang::En => en_catalog().lookup(key).unwrap_or(key),
            Lang::It => it_catalog().lookup(key).or_else(|| en_catalog().lookup(key)).unwrap_or(key),
        }
    }

    /// Formats an integer with locale thousands grouping (`1,234` vs `1.234`).
    pub fn group(self, n: usize) -> String {
        let sep = match self {
            Lang::En => ',',
            Lang::It => '.',
        };
        let s = n.to_string();
        let mut out = String::with_capacity(s.len() + s.len() / 3);
        for (i, c) in s.chars().enumerate() {
            if i > 0 && (s.len() - i) % 3 == 0 {
                out.push(sep);
            }
            out.push(c);
        }
        out
    }

    /// Formats a long date for today's journal heading:
    /// `"Thursday 12 November"` (EN) or `"Giovedì 12 novembre"` (IT).
    pub fn long_date(self, year: i32, month: u32, day: u32) -> String {
        const DAYS_EN: [&str; 7] = ["Sunday", "Monday", "Tuesday", "Wednesday", "Thursday", "Friday", "Saturday"];
        const MONTHS_EN: [&str; 12] = ["January", "February", "March", "April", "May", "June", "July", "August", "September", "October", "November", "December"];
        const DAYS_IT: [&str; 7] = ["Domenica", "Lunedì", "Martedì", "Mercoledì", "Giovedì", "Venerdì", "Sabato"];
        const MONTHS_IT: [&str; 12] = ["gennaio", "febbraio", "marzo", "aprile", "maggio", "giugno", "luglio", "agosto", "settembre", "ottobre", "novembre", "dicembre"];
        // Sakamoto's method: 0 is Sunday.
        const T: [i32; 12] = [0, 3, 2, 5, 0, 3, 5, 1, 4, 6, 2, 4];
        let y = if month < 3 { year - 1 } else { year };
        let w = (y + y / 4 - y / 100 + y / 400 + T[(month as usize + 11) % 12] + day as i32).rem_euclid(7) as usize;
        let m = (month as usize + 11) % 12;
        match self {
            Lang::En => format!("{} {} {}", DAYS_EN[w], day, MONTHS_EN[m]),
            Lang::It => format!("{} {} {}", DAYS_IT[w], day, MONTHS_IT[m]),
        }
    }

    /// Formats a relative time for sync labels (`"just now"`, `"2m ago"`, `"2m fa"`).
    pub fn ago(self, secs: f64) -> String {
        match self {
            Lang::En => {
                if secs < 45.0 {
                    "just now".into()
                } else if secs < 3600.0 {
                    format!("{}m ago", (secs / 60.0).round() as i64)
                } else if secs < 86_400.0 {
                    format!("{}h ago", (secs / 3600.0).round() as i64)
                } else {
                    format!("{}d ago", (secs / 86_400.0).round() as i64)
                }
            }
            Lang::It => {
                if secs < 45.0 {
                    "adesso".into()
                } else if secs < 3600.0 {
                    format!("{}m fa", (secs / 60.0).round() as i64)
                } else if secs < 86_400.0 {
                    format!("{}h fa", (secs / 3600.0).round() as i64)
                } else {
                    format!("{}g fa", (secs / 86_400.0).round() as i64)
                }
            }
        }
    }

    /// Translates `crate::lock::open` error messages when shown in the UI.
    pub fn lock_error(self, err: String) -> String {
        if self == Lang::En {
            return err;
        }
        if err == "The password does not open this note." {
            return "La password non apre questa nota.".into();
        }
        if err == "This note is not in the locked note format." {
            return "Questa nota non è nel formato delle note bloccate.".into();
        }
        if err == "The note is not text." {
            return "La nota non contiene testo valido.".into();
        }
        if err == "The note has another password now." {
            return "La nota ora ha un'altra password.".into();
        }
        if let Some(rest) = err.strip_prefix("This note is locked with a newer format (") {
            if let Some(ver) = rest.strip_suffix("). Update Mark to open it.") {
                return format!("Questa nota è bloccata con un formato più recente ({ver}). Aggiorna Mark per aprirla.");
            }
        }
        err
    }

    /// Translates provider names in Sync settings.
    /// When a note last changed, for the status bar: `"edited 10 min ago"`, `"modificato ieri"`.
    /// `secs` is how long ago; `when` the time itself, in seconds since 1970, for a date.
    pub fn edited_ago(self, secs: f64, when: i64) -> String {
        let secs = secs.max(0.0);
        let (m, h, d) = ((secs / 60.0).floor() as i64, (secs / 3600.0).floor() as i64, (secs / 86_400.0).floor() as i64);
        const MONTHS_EN: [&str; 12] = ["Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec"];
        const MONTHS_IT: [&str; 12] = ["gen", "feb", "mar", "apr", "mag", "giu", "lug", "ago", "set", "ott", "nov", "dic"];
        let (y, mo, day) = civil(when.div_euclid(86_400));
        match self {
            Lang::En => match () {
                _ if secs < 60.0 => "edited just now".into(),
                _ if m < 60 => format!("edited {m} min ago"),
                _ if h == 1 => "edited 1 hour ago".into(),
                _ if h < 24 => format!("edited {h} hours ago"),
                _ if d == 1 => "edited yesterday".into(),
                _ if d < 7 => format!("edited {d} days ago"),
                _ => format!("edited {day} {} {y}", MONTHS_EN[mo as usize - 1]),
            },
            Lang::It => match () {
                _ if secs < 60.0 => "modificato adesso".into(),
                _ if m < 60 => format!("modificato {m} min fa"),
                _ if h == 1 => "modificato 1 ora fa".into(),
                _ if h < 24 => format!("modificato {h} ore fa"),
                _ if d == 1 => "modificato ieri".into(),
                _ if d < 7 => format!("modificato {d} giorni fa"),
                _ => format!("modificato il {day} {} {y}", MONTHS_IT[mo as usize - 1]),
            },
        }
    }

    /// Translates MCP tool descriptions.
    pub fn mcp_tool_desc(self, id: &str, default: &'static str) -> &'static str {
        if self == Lang::En {
            return default;
        }
        match id {
            "list_notes" => "Elenca note e cartelle",
            "read_note" => "Leggi una nota come Markdown",
            "search_notes" => "Ricerca full-text e per tag",
            "get_backlinks" => "Trova note che puntano a una nota",
            "create_note" => "Crea una nuova nota",
            "update_note" => "Sostituisci o aggiungi testo a una nota",
            "rename_note" => "Rinomina una nota e aggiorna i link",
            "delete_note" => "Sposta una nota nel cestino",
            _ => default,
        }
    }

    /// Translates accent swatch names.
    pub fn accent_name(self, name: &'static str) -> &'static str {
        if self == Lang::En {
            return name;
        }
        match name {
            "Theme accent" => "Accento del tema",
            "Violet" => "Viola",
            "Blue" => "Blu",
            "Teal" => "Ottanio",
            "Green" => "Verde",
            "Amber" => "Ambra",
            "Orange" => "Arancione",
            "Red" => "Rosso",
            "Pink" => "Rosa",
            "Graphite" => "Grafite",
            _ => name,
        }
    }

    /// Settings section label.
    pub fn section_label(self, sec: crate::app::Sec) -> &'static str {
        use crate::app::Sec;
        match (self, sec) {
            (Lang::En, Sec::Appearance) => "Appearance",
            (Lang::En, Sec::Editor) => "Editor",
            (Lang::En, Sec::Files) => "Files & links",
            (Lang::En, Sec::Import) => "Import notes",
            (Lang::En, Sec::Sync) => "Sync & backup",
            (Lang::En, Sec::Mcp) => "MCP",
            (Lang::En, Sec::Keys) => "Shortcuts",
            (Lang::It, Sec::Appearance) => "Aspetto",
            (Lang::It, Sec::Editor) => "Editor",
            (Lang::It, Sec::Files) => "File e link",
            (Lang::It, Sec::Import) => "Importa note",
            (Lang::It, Sec::Sync) => "Sincronizzazione",
            (Lang::It, Sec::Mcp) => "MCP",
            (Lang::It, Sec::Keys) => "Scorciatoie",
        }
    }

    pub fn notes_count(self, n: usize) -> String {
        match self {
            Lang::En => format!("{n} {}", if n == 1 { "note" } else { "notes" }),
            Lang::It => format!("{n} {}", if n == 1 { "nota" } else { "note" }),
        }
    }

    pub fn pinned_count(self, n: usize) -> String {
        match self {
            Lang::En => format!("{n} pinned {}", if n == 1 { "note" } else { "notes" }),
            Lang::It => format!("{n} {} in evidenza", if n == 1 { "nota" } else { "note" }),
        }
    }

    pub fn words_count(self, n: usize) -> String {
        let g = self.group(n);
        match self {
            Lang::En => format!("{g} {}", if n == 1 { "word" } else { "words" }),
            Lang::It => format!("{g} {}", if n == 1 { "parola" } else { "parole" }),
        }
    }

    pub fn words_of(self, sel: usize, total: usize) -> String {
        match self {
            Lang::En => format!("{} of {} words", self.group(sel), self.group(total)),
            Lang::It => format!("{} di {} parole", self.group(sel), self.group(total)),
        }
    }

    pub fn focus_hint(self, wc: usize) -> String {
        match self {
            Lang::En => format!("{} · esc to leave focus", self.words_count(wc)),
            Lang::It => format!("{} · esc per uscire", self.words_count(wc)),
        }
    }

    pub fn search_matches(self, total: usize, notes: usize) -> String {
        match self {
            Lang::En => format!("{total} {} in {notes} {}", if total == 1 { "match" } else { "matches" }, if notes == 1 { "note" } else { "notes" }),
            Lang::It => format!("{total} {} in {notes} {}", if total == 1 { "risultato" } else { "risultati" }, if notes == 1 { "nota" } else { "note" }),
        }
    }

    pub fn confirm_delete_folder(self, name: &str, n: usize) -> String {
        match self {
            Lang::En => format!("Move {name} and its {n} {} to the trash?", if n == 1 { "note" } else { "notes" }),
            Lang::It => {
                if n == 1 {
                    format!("Spostare {name} e la sua nota nel cestino?")
                } else {
                    format!("Spostare {name} e le sue {n} note nel cestino?")
                }
            }
        }
    }
}

/// Resolves the setting (`"auto"`, `"en"`, `"it"`) to a concrete `Lang`.
pub fn resolve(setting: &str) -> Lang {
    match setting.trim().to_ascii_lowercase().as_str() {
        "it" | "it-it" | "italian" | "italiano" => Lang::It,
        "en" | "en-us" | "en-gb" | "english" => Lang::En,
        _ => system_lang(),
    }
}

/// Parses a POSIX/BCP-47 locale tag (`"it_IT.UTF-8"`, `"it-IT"`, `"en_US"`).
fn parse_locale(raw: &str) -> Option<Lang> {
    let tag = raw.trim().trim_matches(|c| c == '"' || c == '\'' || c == ',');
    if tag.is_empty() || tag == "C" || tag == "POSIX" {
        return None;
    }
    let primary = tag.split(['_', '-', '.', '@', ':']).next()?.to_ascii_lowercase();
    match primary.as_str() {
        "it" => Some(Lang::It),
        "en" => Some(Lang::En),
        _ => None,
    }
}

/// Detects the OS language once per process. Tests always default to English so
/// existing unit tests remain deterministic on non-English systems.
pub fn system_lang() -> Lang {
    if cfg!(test) {
        return Lang::En;
    }
    static DETECTED: OnceLock<Lang> = OnceLock::new();
    *DETECTED.get_or_init(detect_system_lang)
}

fn detect_system_lang() -> Lang {
    for var in ["LC_ALL", "LC_MESSAGES", "LANG", "LANGUAGE"] {
        if let Ok(val) = std::env::var(var) {
            for part in val.split(':') {
                if let Some(l) = parse_locale(part) {
                    return l;
                }
            }
        }
    }
    #[cfg(target_os = "macos")]
    {
        if let Ok(out) = std::process::Command::new("defaults").args(["read", "-g", "AppleLanguages"]).output() {
            if out.status.success() {
                let text = String::from_utf8_lossy(&out.stdout);
                for line in text.lines() {
                    if let Some(l) = parse_locale(line) {
                        return l;
                    }
                }
            }
        }
    }
    Lang::En
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn resolves_explicit_and_locale_tags() {
        assert_eq!(resolve("it"), Lang::It);
        assert_eq!(resolve("en"), Lang::En);
        assert_eq!(resolve("auto"), Lang::En);
        assert_eq!(parse_locale("it_IT.UTF-8"), Some(Lang::It));
        assert_eq!(parse_locale("\"it-IT\","), Some(Lang::It));
        assert_eq!(parse_locale("en_GB.UTF-8"), Some(Lang::En));
        assert_eq!(parse_locale("C"), None);
    }

    #[test]
    fn formats_italian_dates_and_numbers() {
        assert_eq!(Lang::En.group(1234567), "1,234,567");
        assert_eq!(Lang::It.group(1234567), "1.234.567");
        assert_eq!(Lang::En.long_date(2026, 11, 12), "Thursday 12 November");
        assert_eq!(Lang::It.long_date(2026, 11, 12), "Giovedì 12 novembre");
        assert_eq!(Lang::It.ago(10.0), "adesso");
        assert_eq!(Lang::It.ago(180.0), "3m fa");
        assert_eq!(Lang::It.notes_count(1), "1 nota");
        assert_eq!(Lang::It.notes_count(3), "3 note");
    }

    #[test]
    fn loads_external_locale_catalogs() {
        assert_eq!(Lang::En.t("sidebar.files"), "files");
        assert_eq!(Lang::It.t("sidebar.files"), "file");
        assert_eq!(Lang::It.t("sidebar.settings"), "Impostazioni");
    }
}

/// Year, month and day of a day count since 1970 (Howard Hinnant's days-to-civil).
fn civil(days: i64) -> (i64, u32, u32) {
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z.rem_euclid(146_097);
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = (doy - (153 * mp + 2) / 5 + 1) as u32;
    let m = if mp < 10 { mp + 3 } else { mp - 9 } as u32;
    (yoe + era * 400 + i64::from(m <= 2), m, d)
}

#[cfg(test)]
mod edited_tests {
    use super::Lang;

    #[test]
    fn edits_read_as_people_say_them() {
        let it = |s: f64| Lang::It.edited_ago(s, 1_764_547_200 - s as i64);
        assert_eq!(it(20.0), "modificato adesso");
        assert_eq!(it(600.0), "modificato 10 min fa");
        assert_eq!(it(3700.0), "modificato 1 ora fa");
        assert_eq!(it(5.0 * 3600.0), "modificato 5 ore fa");
        assert_eq!(it(30.0 * 3600.0), "modificato ieri");
        assert_eq!(it(3.0 * 86_400.0), "modificato 3 giorni fa");
        // 2025-12-01 minus 30 days.
        assert_eq!(it(30.0 * 86_400.0), "modificato il 1 nov 2025");
        assert_eq!(Lang::En.edited_ago(600.0, 0), "edited 10 min ago");
    }
}
