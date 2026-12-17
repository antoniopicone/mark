//! Vault cleanup analyzer: detects empty notes and duplicate notes (identical content)
//! so the user can inspect the report and delete or move them via sidebar multi-selection.

use std::collections::{BTreeMap, HashMap};

use crate::app::App;
use crate::{lock, md};

/// A note whose normalized content duplicates another note kept as the original.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DuplicateEntry {
    pub path: String,
    pub original: String,
}

/// Result of scanning the open vault for empty and duplicate notes.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct CleanupReport {
    pub scanned: usize,
    pub skipped_locked: usize,
    pub empty: Vec<String>,
    pub duplicates: Vec<DuplicateEntry>,
}

impl CleanupReport {
    pub fn total_flagged(&self) -> usize {
        self.empty.len() + self.duplicates.len()
    }

    pub fn all_paths(&self) -> Vec<String> {
        let mut out = Vec::with_capacity(self.total_flagged());
        out.extend(self.empty.iter().cloned());
        for d in &self.duplicates {
            if !out.contains(&d.path) {
                out.push(d.path.clone());
            }
        }
        out
    }

    pub fn has_nested(&self) -> bool {
        self.all_paths().iter().any(|p| !md::dir(p).is_empty())
    }
}

/// Returns `true` when an unlocked note has no non-whitespace content beyond its title
/// (the first non-empty line) and line breaks/whitespace.
pub fn is_empty_note(text: &str) -> bool {
    let is_blank_char = |c: char| c.is_whitespace() || matches!(c, '\u{200B}' | '\u{FEFF}');
    let mut non_empty_lines = text
        .lines()
        .filter(|line| line.chars().any(|c| !is_blank_char(c)));
    // First non-empty line is the title (e.g. `# Title` or plain first-line title).
    // If there is no second non-empty line (i.e. zero non-whitespace characters after the
    // title and newlines), the note is considered empty.
    let _title = non_empty_lines.next();
    non_empty_lines.next().is_none()
}

/// Normalizes line endings and outer whitespace for duplicate content detection.
pub fn normalize_for_dup(text: &str) -> String {
    let normalized = text.replace("\r\n", "\n");
    let lines: Vec<&str> = normalized.lines().map(str::trim_end).collect();
    let start = lines.iter().position(|l| !l.is_empty()).unwrap_or(lines.len());
    let end = lines.iter().rposition(|l| !l.is_empty()).map_or(start, |i| i + 1);
    lines[start..end].join("\n")
}

/// Scans `files` for empty notes and duplicate notes, skipping locked notes.
pub fn analyze(
    files: &BTreeMap<String, String>,
    born: &HashMap<String, u128>,
    pinned: &[String],
    active: Option<&str>,
) -> CleanupReport {
    let mut report = CleanupReport::default();
    let mut by_body: BTreeMap<String, Vec<String>> = BTreeMap::new();

    for (path, text) in files {
        report.scanned += 1;
        if lock::is_locked(text) {
            report.skipped_locked += 1;
            continue;
        }
        if is_empty_note(text) {
            report.empty.push(path.clone());
            continue;
        }
        let norm = normalize_for_dup(text);
        by_body.entry(norm).or_default().push(path.clone());
    }

    for (_, mut group) in by_body {
        if group.len() < 2 {
            continue;
        }
        // Keep the best candidate as original: pinned -> active -> shallowest -> oldest -> path.
        group.sort_by(|a, b| {
            let pa = !pinned.contains(a);
            let pb = !pinned.contains(b);
            let aa = active != Some(a.as_str());
            let ab = active != Some(b.as_str());
            let da = a.matches('/').count();
            let db = b.matches('/').count();
            let ba = born.get(a).copied().unwrap_or(u128::MAX);
            let bb = born.get(b).copied().unwrap_or(u128::MAX);
            pa.cmp(&pb)
                .then_with(|| aa.cmp(&ab))
                .then_with(|| da.cmp(&db))
                .then_with(|| ba.cmp(&bb))
                .then_with(|| a.cmp(b))
        });
        let original = group[0].clone();
        for dup in group.into_iter().skip(1) {
            report.duplicates.push(DuplicateEntry {
                path: dup,
                original: original.clone(),
            });
        }
    }

    report.empty.sort();
    report.duplicates.sort_by(|a, b| a.path.cmp(&b.path));
    report
}

impl App {
    /// Runs the vault cleanup analysis, selects all empty/duplicate notes in the sidebar,
    /// and opens the Cleanup modal with the full report.
    pub fn open_cleanup(&mut self) {
        self.flush_notes();
        let Some(v) = &self.vault else { return };
        let report = analyze(&v.files, &v.born, &self.pinned, self.active.as_deref());
        let flagged = report.all_paths();
        self.selected_notes.clear();
        if !flagged.is_empty() {
            // Make sure the sidebar list is visible and parent folders are expanded so every
            // selected empty/duplicate note can be inspected right away.
            self.persist.left_open = true;
            self.query = rune::TextEdit::new("");
            self.tag_filter.clear();
            for p in &flagged {
                self.selected_notes.insert(p.clone());
                let mut dir = md::dir(p).to_string();
                while !dir.is_empty() {
                    self.expanded.insert(dir.clone());
                    dir = md::dir(&dir).to_string();
                }
            }
            self.selection_anchor = flagged.first().cloned();
        }
        self.tree_menu = None;
        self.cleanup_modal = Some(report);
    }

    pub fn close_cleanup(&mut self) {
        self.cleanup_modal = None;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn detects_empty_and_duplicate_notes_skipping_locked() {
        let mut files = BTreeMap::new();
        files.insert("Empty.md".into(), "   \n\n".into());
        files.insert("HeadingOnly.md".into(), "# Solo titolo\n\n   \n".into());
        files.insert("PlainTitleOnly.md".into(), "Titolo senza testo\n\n".into());
        files.insert("Original.md".into(), "# Nota\n\nContenuto identico.".into());
        files.insert("Copie/Original copia.md".into(), "# Nota\r\n\r\nContenuto identico.   \n".into());
        files.insert("Unica.md".into(), "# Unica\n\nTesto diverso.".into());
        let locked = lock::seal(&lock::new_key("supersecret"), "# Segreta\n");
        files.insert("Segreta.md".into(), locked);

        let mut born = HashMap::new();
        born.insert("Original.md".into(), 100);
        born.insert("Copie/Original copia.md".into(), 200);

        let report = analyze(&files, &born, &[], None);
        assert_eq!(report.scanned, 7);
        assert_eq!(report.skipped_locked, 1);
        assert_eq!(report.empty, vec!["Empty.md", "HeadingOnly.md", "PlainTitleOnly.md"]);
        assert_eq!(report.duplicates.len(), 1);
        assert_eq!(report.duplicates[0].path, "Copie/Original copia.md");
        assert_eq!(report.duplicates[0].original, "Original.md");
        assert_eq!(report.total_flagged(), 4);
        assert!(report.has_nested());
    }
}
