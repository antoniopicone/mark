//! Import notes from Apple Notes on macOS into the open vault.
//!
//! Reads notes via macOS Automation (`osascript -l JavaScript` talking to `Application("Notes")`),
//! converts HTML bodies to Markdown using `crate::html2md`, preserves `#tags`, optionally seals
//! imported password-protected notes with Mark's lock format, and saves one `.md` file per note
//! inside the `"Importate da Note di macOS"` subfolder of the open vault.

#[cfg(any(target_os = "macos", test))]
use std::collections::BTreeSet;
#[cfg(any(target_os = "macos", test))]
use std::path::Path;
#[cfg(target_os = "macos")]
use std::path::PathBuf;

#[cfg(any(target_os = "macos", test))]
use serde::Deserialize;

#[cfg(target_os = "macos")]
use crate::app::App;
#[cfg(any(target_os = "macos", test))]
use crate::i18n::Lang;
#[cfg(target_os = "macos")]
use crate::sync::app::Job;
#[cfg(any(target_os = "macos", test))]
use crate::{html2md, lock, md};

/// Subfolder inside the vault where imported macOS Notes are stored.
#[cfg(any(target_os = "macos", test))]
pub const IMPORT_FOLDER: &str = "Importate da Note di macOS";

/// State kept on `App` for the Settings -> Import notes tab.
#[cfg(target_os = "macos")]
pub struct ImportState {
    pub include_locked: bool,
    pub folder_as_tag: bool,
    pub status: ImportStatus,
    job: Option<Job<ImportOutcome>>,
}

#[cfg(target_os = "macos")]
impl Default for ImportState {
    fn default() -> Self {
        Self {
            include_locked: true,
            folder_as_tag: false,
            status: ImportStatus::Idle,
            job: None,
        }
    }
}

#[cfg(target_os = "macos")]
impl ImportState {
    pub fn busy(&self) -> bool {
        #[cfg(target_os = "macos")]
        { self.job.is_some() }
        #[cfg(not(target_os = "macos"))]
        { false }
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
#[cfg(target_os = "macos")]
pub enum ImportStatus {
    #[default]
    Idle,
    Running,
    Done(String),
    Error(String),
}

/// One note retrieved from Apple Notes.
#[derive(Clone, Debug, Default, Deserialize)]
#[cfg(any(target_os = "macos", test))]
pub struct AppleNote {
    #[serde(default)]
    pub name: String,
    #[serde(default)]
    pub body: String,
    #[serde(default)]
    pub plaintext: String,
    #[serde(default)]
    pub folder: String,
    #[serde(default, rename = "passwordProtected")]
    pub password_protected: bool,
}

/// Options selected by the user before starting the import.
#[derive(Clone, Debug)]
#[cfg(any(target_os = "macos", test))]
pub struct ImportOptions {
    pub include_locked: bool,
    pub folder_as_tag: bool,
    pub lock_password: Option<String>,
    pub lang: Lang,
}

/// Result returned by the background import thread.
#[derive(Clone, Debug, Default)]
#[cfg(any(target_os = "macos", test))]
pub struct ImportOutcome {
    /// Vault-relative paths and their saved file contents (plain or sealed).
    pub written: Vec<(String, String)>,
    pub imported: usize,
    pub locked_imported: usize,
    pub still_locked: usize,
    pub skipped_locked: usize,
    pub tags_found: usize,
}

/// Normalizes a hashtag candidate into a Mark-compatible ASCII tag token (without leading `#`).
#[cfg(any(target_os = "macos", test))]
pub fn normalize_tag(raw: &str) -> Option<String> {
    let trimmed = raw.trim().trim_start_matches('#');
    if trimmed.is_empty() {
        return None;
    }
    let mut out = String::with_capacity(trimmed.len());
    for ch in trimmed.chars() {
        let mapped = match ch {
            'à' | 'á' | 'â' | 'ã' | 'ä' | 'å' | 'À' | 'Á' | 'Â' | 'Ã' | 'Ä' | 'Å' => 'a',
            'è' | 'é' | 'ê' | 'ë' | 'È' | 'É' | 'Ê' | 'Ë' => 'e',
            'ì' | 'í' | 'î' | 'ï' | 'Ì' | 'Í' | 'Î' | 'Ï' => 'i',
            'ò' | 'ó' | 'ô' | 'õ' | 'ö' | 'Ò' | 'Ó' | 'Ô' | 'Õ' | 'Ö' => 'o',
            'ù' | 'ú' | 'û' | 'ü' | 'Ù' | 'Ú' | 'Û' | 'Ü' => 'u',
            'ç' | 'Ç' => 'c',
            'ñ' | 'Ñ' => 'n',
            c if c.is_ascii_alphanumeric() => c.to_ascii_lowercase(),
            '_' | '/' | '-' => ch,
            ' ' => '-',
            _ => continue,
        };
        if mapped == '-' && (out.is_empty() || out.ends_with('-')) {
            continue;
        }
        out.push(mapped);
    }
    let out = out.trim_matches('-').to_string();
    if out.as_bytes().first().is_some_and(u8::is_ascii_alphabetic) {
        Some(out)
    } else {
        None
    }
}

/// Extracts `#tag` tokens from plain or converted text, including Unicode hashtags (normalized).
#[cfg(any(target_os = "macos", test))]
pub fn extract_tags(text: &str) -> Vec<String> {
    let mut seen = BTreeSet::new();
    let mut out = Vec::new();
    let chars: Vec<(usize, char)> = text.char_indices().collect();
    let mut i = 0;
    while i < chars.len() {
        let (_, ch) = chars[i];
        if ch == '#' {
            let ok_before = i == 0 || chars[i - 1].1.is_whitespace() || matches!(chars[i - 1].1, '(' | '[' | ',' | ';');
            if ok_before && i + 1 < chars.len() && chars[i + 1].1.is_alphabetic() {
                let start = chars[i + 1].0;
                let mut j = i + 1;
                while j < chars.len() {
                    let c = chars[j].1;
                    if c.is_alphanumeric() || matches!(c, '_' | '/' | '-') {
                        j += 1;
                    } else {
                        break;
                    }
                }
                let end = if j < chars.len() { chars[j].0 } else { text.len() };
                if let Some(tag) = normalize_tag(&text[start..end]) {
                    if seen.insert(tag.clone()) {
                        out.push(tag);
                    }
                }
                i = j;
                continue;
            }
        }
        i += 1;
    }
    out
}

/// Converts a single Apple Note to Markdown and returns `(markdown, tag_count)`.
#[cfg(any(target_os = "macos", test))]
pub fn note_to_markdown(note: &AppleNote, folder_as_tag: bool) -> (String, usize) {
    let mut body = if !note.body.trim().is_empty() {
        html2md::convert(&note.body)
    } else {
        String::new()
    };
    if body.trim().is_empty() && !note.plaintext.trim().is_empty() {
        body = note.plaintext.replace("\r\n", "\n").trim().to_string();
    }
    body = collapse_blank_lines(body.trim());

    let title = note.name.trim();
    if !title.is_empty() {
        if body.is_empty() {
            body = format!("# {title}");
        } else if !body.starts_with("# ") {
            let mut lines = body.lines();
            let first = lines.next().unwrap_or("").trim();
            let first_clean = first.trim_start_matches(['#', '*', '_', ' ']).trim_end_matches(['*', '_', ' ']);
            if first_clean.eq_ignore_ascii_case(title) {
                let rest: String = lines.collect::<Vec<_>>().join("\n");
                let rest = rest.trim_start_matches('\n');
                body = if rest.is_empty() {
                    format!("# {title}")
                } else {
                    format!("# {title}\n\n{rest}")
                };
            } else {
                body = format!("# {title}\n\n{body}");
            }
        }
    }

    // Collect all tags from both the Apple Notes plaintext and the converted Markdown.
    let mut all_tags = extract_tags(&body);
    for t in extract_tags(&note.plaintext) {
        if !all_tags.contains(&t) {
            all_tags.push(t);
        }
    }
    if folder_as_tag && !is_default_notes_folder(&note.folder) {
        if let Some(ftag) = normalize_tag(&note.folder) {
            if !all_tags.contains(&ftag) {
                all_tags.push(ftag);
            }
        }
    }

    // Ensure every extracted tag is recognized by Mark's own `#tag` index.
    let indexed: BTreeSet<String> = md::note_tags(&body).into_iter().collect();
    let missing: Vec<String> = all_tags.iter().filter(|t| !indexed.contains(t.as_str())).map(|t| format!("#{t}")).collect();
    if !missing.is_empty() {
        if !body.is_empty() {
            body.push_str("\n\n");
        }
        body.push_str(&missing.join(" "));
    }
    if !body.ends_with('\n') {
        body.push('\n');
    }
    let tag_count = md::note_tags(&body).len();
    (body, tag_count)
}

#[cfg(any(target_os = "macos", test))]
fn is_default_notes_folder(name: &str) -> bool {
    let n = name.trim().to_ascii_lowercase();
    n.is_empty() || matches!(n.as_str(), "notes" | "note" | "all icloud" | "tutte su icloud")
}

#[cfg(any(target_os = "macos", test))]
fn collapse_blank_lines(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut blanks = 0usize;
    for line in s.lines() {
        let trimmed = line.trim_end();
        if trimmed.is_empty() {
            blanks += 1;
            if blanks <= 1 && !out.is_empty() {
                out.push('\n');
            }
        } else {
            blanks = 0;
            if !out.is_empty() {
                out.push('\n');
            }
            out.push_str(trimmed);
        }
    }
    out
}

/// Allocates a unique vault-relative `.md` path inside `IMPORT_FOLDER`.
#[cfg(any(target_os = "macos", test))]
fn unique_rel_path(title: &str, existing: &mut BTreeSet<String>, lang: Lang) -> String {
    let fallback = match lang {
        Lang::It => "Nota senza titolo",
        Lang::En => "Untitled note",
    };
    let clean = md::clean_name(title);
    let base = if clean.is_empty() { fallback.to_string() } else { clean };
    let mut candidate = format!("{IMPORT_FOLDER}/{base}.md");
    if existing.insert(candidate.clone()) {
        return candidate;
    }
    let mut n = 2usize;
    loop {
        candidate = format!("{IMPORT_FOLDER}/{base} {n}.md");
        if existing.insert(candidate.clone()) {
            return candidate;
        }
        n += 1;
    }
}

/// Processes fetched Apple Notes and writes them to `<root>/Importate da Note di macOS/`.
#[cfg(any(target_os = "macos", test))]
pub fn save_notes(root: &Path, notes: Vec<AppleNote>, mut existing: BTreeSet<String>, opts: &ImportOptions) -> Result<ImportOutcome, String> {
    let target_dir = root.join(IMPORT_FOLDER);
    std::fs::create_dir_all(&target_dir).map_err(|e| format!("Cannot create folder {IMPORT_FOLDER}: {e}"))?;

    let mut outcome = ImportOutcome::default();
    let mut all_tags = BTreeSet::new();

    for note in notes {
        if note.password_protected {
            if !opts.include_locked {
                outcome.skipped_locked += 1;
                continue;
            }
            if note.body.trim().is_empty() && note.plaintext.trim().is_empty() {
                outcome.still_locked += 1;
                continue;
            }
        }

        let (markdown, _) = note_to_markdown(&note, opts.folder_as_tag);
        for t in md::note_tags(&markdown) {
            all_tags.insert(t);
        }

        let content = if note.password_protected {
            outcome.locked_imported += 1;
            if let Some(pass) = opts.lock_password.as_deref().filter(|p| !p.is_empty()) {
                let key = lock::new_key(pass);
                lock::seal(&key, &markdown)
            } else {
                markdown
            }
        } else {
            markdown
        };

        let rel = unique_rel_path(&note.name, &mut existing, opts.lang);
        let full = root.join(&rel);
        std::fs::write(&full, content.as_bytes()).map_err(|e| format!("Cannot write {rel}: {e}"))?;
        outcome.written.push((rel, content));
        outcome.imported += 1;
    }

    outcome.tags_found = all_tags.len();
    Ok(outcome)
}

/// JXA script that enumerates all Apple Notes across accounts and folders, skipping Trash.
#[cfg(target_os = "macos")]
const APPLE_NOTES_JXA: &str = r#"
function run() {
  var Notes = Application("Notes");
  var out = [];
  var accounts = [];
  try {
    accounts = Notes.accounts();
  } catch (e) {
    return JSON.stringify({ error: String(e), notes: [] });
  }
  function isDeletedFolder(name) {
    var n = String(name || "").toLowerCase().trim();
    return n === "recently deleted" || n === "eliminate di recente";
  }
  for (var a = 0; a < accounts.length; a++) {
    var folders = [];
    try { folders = accounts[a].folders(); } catch (e) { continue; }
    for (var f = 0; f < folders.length; f++) {
      var folder = folders[f];
      var fname = "";
      try { fname = String(folder.name() || ""); } catch (e) {}
      if (isDeletedFolder(fname)) continue;
      var notesRef = folder.notes;
      var count = 0;
      try { count = notesRef.length; } catch (e) { continue; }
      if (count === 0) continue;

      // Fast batch read first; fall back to per-note try/catch if a locked note throws.
      var names = null, bodies = null, plains = null, locked = null;
      try {
        names = notesRef.name();
        bodies = notesRef.body();
        plains = notesRef.plaintext();
        locked = notesRef.passwordProtected();
      } catch (e) {
        names = null;
      }

      if (names && bodies && plains && locked && names.length === count) {
        for (var i = 0; i < count; i++) {
          out.push({
            name: String(names[i] || ""),
            body: String(bodies[i] || ""),
            plaintext: String(plains[i] || ""),
            folder: fname,
            passwordProtected: Boolean(locked[i])
          });
        }
      } else {
        var list = [];
        try { list = notesRef(); } catch (e) { continue; }
        for (var j = 0; j < list.length; j++) {
          var n = list[j];
          var item = { name: "", body: "", plaintext: "", folder: fname, passwordProtected: false };
          try { item.name = String(n.name() || ""); } catch (e) {}
          try { item.passwordProtected = Boolean(n.passwordProtected()); } catch (e) {}
          try { item.body = String(n.body() || ""); } catch (e) {}
          try { item.plaintext = String(n.plaintext() || ""); } catch (e) {}
          out.push(item);
        }
      }
    }
  }
  return JSON.stringify({ notes: out });
}
"#;

#[derive(Deserialize)]
#[cfg(target_os = "macos")]
struct JxaResponse {
    #[serde(default)]
    notes: Vec<AppleNote>,
    #[serde(default)]
    error: Option<String>,
}

/// Fetches all notes from Apple Notes on macOS via `osascript -l JavaScript`.
#[cfg(target_os = "macos")]
fn fetch_apple_notes(lang: Lang) -> Result<Vec<AppleNote>, String> {
    let out = std::process::Command::new("osascript")
        .args(["-l", "JavaScript", "-e", APPLE_NOTES_JXA])
        .output()
        .map_err(|e| match lang {
            Lang::It => format!("Impossibile avviare osascript: {e}"),
            Lang::En => format!("Could not start osascript: {e}"),
        })?;
    if !out.status.success() {
        let stderr = String::from_utf8_lossy(&out.stderr).trim().to_string();
        if stderr.contains("-1743") || stderr.to_ascii_lowercase().contains("not authorized") {
            return Err(match lang {
                Lang::It => "Permesso negato per Note di macOS. Consenti a Mark di controllare Note in Impostazioni di Sistema → Privacy e sicurezza → Automazione.".into(),
                Lang::En => "Permission denied for Apple Notes. Allow Mark to control Notes in System Settings → Privacy & Security → Automation.".into(),
            });
        }
        return Err(if stderr.is_empty() {
            match lang {
                Lang::It => "Impossibile leggere le note da Note di macOS.".into(),
                Lang::En => "Could not read notes from Apple Notes.".into(),
            }
        } else {
            stderr
        });
    }
    let raw = String::from_utf8_lossy(&out.stdout);
    let parsed: JxaResponse = serde_json::from_str(raw.trim()).map_err(|e| match lang {
        Lang::It => format!("Risposta non valida da Note di macOS: {e}"),
        Lang::En => format!("Invalid response from Apple Notes: {e}"),
    })?;
    if let Some(err) = parsed.error.filter(|e| !e.is_empty()) {
        return Err(err);
    }
    Ok(parsed.notes)
}

#[cfg(target_os = "macos")]
fn format_summary(o: &ImportOutcome, sealed_in_mark: bool, lang: Lang) -> String {
    let mut parts = Vec::new();
    match lang {
        Lang::It => {
            parts.push(format!(
                "Importate {} {} in «{IMPORT_FOLDER}»",
                o.imported,
                if o.imported == 1 { "nota" } else { "note" }
            ));
            if o.tags_found > 0 {
                parts.push(format!("{} tag conservati", o.tags_found));
            }
            if o.locked_imported > 0 {
                if sealed_in_mark {
                    parts.push(format!("{} protette cifrate in Mark", o.locked_imported));
                } else {
                    parts.push(format!("{} protette importate", o.locked_imported));
                }
            }
            let mut s = format!("{}.", parts.join(" · "));
            if o.still_locked > 0 {
                s.push_str(&format!(
                    " {} {} ancora bloccate in Note di macOS: sbloccale in Note e ripeti l'importazione.",
                    o.still_locked,
                    if o.still_locked == 1 { "nota era" } else { "note erano" }
                ));
            }
            s
        }
        Lang::En => {
            parts.push(format!(
                "Imported {} {} into “{IMPORT_FOLDER}”",
                o.imported,
                if o.imported == 1 { "note" } else { "notes" }
            ));
            if o.tags_found > 0 {
                parts.push(format!("{} tags preserved", o.tags_found));
            }
            if o.locked_imported > 0 {
                if sealed_in_mark {
                    parts.push(format!("{} protected notes locked in Mark", o.locked_imported));
                } else {
                    parts.push(format!("{} protected notes imported", o.locked_imported));
                }
            }
            let mut s = format!("{}.", parts.join(" · "));
            if o.still_locked > 0 {
                s.push_str(&format!(
                    " {} {} still locked in Apple Notes: unlock them in Notes and import again.",
                    o.still_locked,
                    if o.still_locked == 1 { "note was" } else { "notes were" }
                ));
            }
            s
        }
    }
}

#[cfg(target_os = "macos")]
impl App {
    /// Starts importing all notes from Apple Notes on a background thread.
    pub fn start_apple_notes_import(&mut self) {
        if self.import.busy() {
            return;
        }
        let lang = self.lang();
        let Some(v) = &self.vault else {
            self.import.status = ImportStatus::Error(match lang {
                Lang::It => "Apri prima una cartella di note.".into(),
                Lang::En => "Open a notes folder first.".into(),
            });
            return;
        };
        let lock_pass = self.fields.get("import-lock-pass").map(|e| e.text.clone()).unwrap_or_default();
        if self.import.include_locked && !lock_pass.is_empty() && lock_pass.chars().count() < lock::MIN_PASSWORD {
            self.import.status = ImportStatus::Error(match lang {
                Lang::It => format!("La password deve avere almeno {} caratteri (oppure lasciala vuota).", lock::MIN_PASSWORD),
                Lang::En => format!("The password needs at least {} characters (or leave it empty).", lock::MIN_PASSWORD),
            });
            return;
        }

        let root: PathBuf = v.path.clone();
        let existing: BTreeSet<String> = v.files.keys().cloned().collect();
        let opts = ImportOptions {
            include_locked: self.import.include_locked,
            folder_as_tag: self.import.folder_as_tag,
            lock_password: (!lock_pass.is_empty()).then_some(lock_pass),
            lang,
        };
        self.import.status = ImportStatus::Running;
        self.import.job = Some(Job::spawn(self.waker.clone(), move || {
            let notes = fetch_apple_notes(opts.lang)?;
            save_notes(&root, notes, existing, &opts)
        }));
    }

    /// Picks up a finished Apple Notes import job and updates the open vault in memory.
    pub fn poll_import(&mut self) -> bool {
        let Some(res) = self.import.job.as_ref().and_then(Job::take) else {
            return false;
        };
        self.import.job = None;
        let lang = self.lang();
        let sealed_in_mark = self.fields.get("import-lock-pass").is_some_and(|e| !e.text.is_empty());
        match res {
            Ok(outcome) => {
                if let Some(v) = &mut self.vault {
                    let now = crate::app::now_ns();
                    if !outcome.written.is_empty() {
                        if !v.folders.iter().any(|f| f == IMPORT_FOLDER) {
                            v.folders.push(IMPORT_FOLDER.to_string());
                            v.folders.sort();
                        }
                        self.expanded.insert(IMPORT_FOLDER.to_string());
                    }
                    for (rel, content) in &outcome.written {
                        v.files.insert(rel.clone(), content.clone());
                        v.born.insert(rel.clone(), now);
                    }
                }
                if !outcome.written.is_empty() {
                    self.files_gen = self.files_gen.wrapping_add(1);
                    self.others_gen = self.others_gen.wrapping_add(1);
                    self.rebuild_names();
                    self.sync_after_save();
                }
                self.import.status = ImportStatus::Done(format_summary(&outcome, sealed_in_mark, lang));
            }
            Err(err) => {
                self.import.status = ImportStatus::Error(err);
            }
        }
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn converts_apple_note_html_and_preserves_tags() {
        let note = AppleNote {
            name: "Lista della spesa".into(),
            body: "<div><h1>Lista della spesa</h1></div><div><ul><li>Pane</li><li>Latte</li></ul></div><div><span>#casa</span> <span>#spesa</span></div>".into(),
            plaintext: "Lista della spesa\nPane\nLatte\n#casa #spesa #Università".into(),
            folder: "Personale".into(),
            password_protected: false,
        };
        let (md_text, count) = note_to_markdown(&note, true);
        assert!(md_text.starts_with("# Lista della spesa\n"));
        assert!(md_text.contains("- Pane\n- Latte"));
        let tags = md::note_tags(&md_text);
        assert!(tags.contains(&"casa".to_string()));
        assert!(tags.contains(&"spesa".to_string()));
        assert!(tags.contains(&"universita".to_string()));
        assert!(tags.contains(&"personale".to_string()));
        assert_eq!(count, tags.len());
    }

    #[test]
    fn saves_one_md_per_note_handles_collisions_and_locked_notes() {
        let dir = std::env::temp_dir().join(format!("mark-import-test-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();

        let notes = vec![
            AppleNote {
                name: "Appunti".into(),
                body: "<div>Appunti</div><div>Contenuto #lavoro</div>".into(),
                plaintext: "Appunti\nContenuto #lavoro".into(),
                folder: "Note".into(),
                password_protected: false,
            },
            AppleNote {
                name: "Appunti".into(),
                body: "<div>Seconda nota con stesso titolo</div>".into(),
                plaintext: "Seconda nota con stesso titolo".into(),
                folder: "Note".into(),
                password_protected: false,
            },
            AppleNote {
                name: "Segreto sbloccato".into(),
                body: "<div>Codice segreto 1234 #privato</div>".into(),
                plaintext: "Codice segreto 1234 #privato".into(),
                folder: "Note".into(),
                password_protected: true,
            },
            AppleNote {
                name: "Segreto ancora bloccato".into(),
                body: "".into(),
                plaintext: "".into(),
                folder: "Note".into(),
                password_protected: true,
            },
        ];

        let opts = ImportOptions {
            include_locked: true,
            folder_as_tag: false,
            lock_password: Some("supersegreto".into()),
            lang: Lang::It,
        };
        let outcome = save_notes(&dir, notes, BTreeSet::new(), &opts).unwrap();
        assert_eq!(outcome.imported, 3);
        assert_eq!(outcome.locked_imported, 1);
        assert_eq!(outcome.still_locked, 1);
        assert_eq!(outcome.written.len(), 3);
        assert_eq!(outcome.written[0].0, format!("{IMPORT_FOLDER}/Appunti.md"));
        assert_eq!(outcome.written[1].0, format!("{IMPORT_FOLDER}/Appunti 2.md"));
        assert_eq!(outcome.written[2].0, format!("{IMPORT_FOLDER}/Segreto sbloccato.md"));

        // The password-protected note was sealed with Mark's lock format.
        let sealed_disk = std::fs::read_to_string(dir.join(&outcome.written[2].0)).unwrap();
        assert!(lock::is_locked(&sealed_disk));
        let (opened, _) = lock::open(&sealed_disk, "supersegreto").unwrap();
        assert!(opened.contains("Codice segreto 1234"));
        assert!(opened.contains("#privato"));

        let _ = std::fs::remove_dir_all(&dir);
    }
}
