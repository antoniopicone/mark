//! Shared Markdown utilities for Mark across macOS, iOS, and iPadOS:
//! `#tags`, `[[wiki-links]]`, headings/outline, task toggling, word counts, clean file names,
//! and full-text note search.

use std::collections::{BTreeMap, BTreeSet};

/// A Markdown heading extracted for the outline panel.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Heading {
    pub level: u8,
    pub text: String,
    pub line: u32,
}

/// One search match inside a note.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SearchHit {
    pub path: String,
    pub line: u32,
    pub snippet: String,
}

/// Sanitizes a note title into a filesystem-safe stem (without `.md`).
pub fn clean_name(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for c in s.trim().chars() {
        if matches!(c, '/' | '\\' | ':' | '*' | '?' | '"' | '<' | '>' | '|') || c.is_control() {
            out.push(' ');
        } else {
            out.push(c);
        }
    }
    let collapsed: String = out.split_whitespace().collect::<Vec<_>>().join(" ");
    collapsed.trim_matches('.').trim().to_string()
}

/// Extracts `#tags` from a Markdown note, skipping fenced code blocks and inline code.
pub fn note_tags(text: &str) -> Vec<String> {
    let mut seen = Vec::new();
    let mut in_fence = false;
    for line in text.lines() {
        let trimmed = line.trim_start();
        if trimmed.starts_with("```") || trimmed.starts_with("~~~") {
            in_fence = !in_fence;
            continue;
        }
        if in_fence {
            continue;
        }
        let b = line.as_bytes();
        let mut in_code = false;
        let mut i = 0;
        while i < b.len() {
            if b[i] == b'`' {
                in_code = !in_code;
                i += 1;
                continue;
            }
            if !in_code && b[i] == b'#' {
                let ok_before = i == 0 || line[..i].chars().next_back().is_some_and(|c| c.is_whitespace() || c == '(');
                if ok_before && b.get(i + 1).is_some_and(u8::is_ascii_alphabetic) {
                    let mut j = i + 2;
                    while j < b.len() && (b[j].is_ascii_alphanumeric() || matches!(b[j], b'_' | b'/' | b'-')) {
                        j += 1;
                    }
                    let tag = line[i + 1..j].to_ascii_lowercase();
                    if !seen.contains(&tag) {
                        seen.push(tag);
                    }
                    i = j;
                    continue;
                }
            }
            i += 1;
        }
    }
    seen
}

/// Extracts `[[wiki-links]]` targets from a Markdown note.
pub fn wiki_links(text: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut rest = text;
    while let Some(a) = rest.find("[[") {
        let after = &rest[a + 2..];
        if let Some(e) = after.find(|c| c == ']' || c == '\n') {
            if e > 0 && after[e..].starts_with("]]") {
                let raw = &after[..e];
                let target = raw.split('|').next().unwrap_or(raw).trim();
                if !target.is_empty() && !out.iter().any(|x| x == target) {
                    out.push(target.to_string());
                }
                rest = &after[e + 2..];
                continue;
            }
        }
        rest = after;
    }
    out
}

/// Extracts ATX headings (`#`..`######`) for the document outline.
pub fn headings(text: &str) -> Vec<Heading> {
    let mut out = Vec::new();
    let mut in_fence = false;
    for (idx, line) in text.lines().enumerate() {
        let trimmed = line.trim_start();
        if trimmed.starts_with("```") || trimmed.starts_with("~~~") {
            in_fence = !in_fence;
            continue;
        }
        if in_fence {
            continue;
        }
        let hashes = trimmed.bytes().take_while(|&b| b == b'#').count();
        if (1..=6).contains(&hashes) && trimmed.as_bytes().get(hashes) == Some(&b' ') {
            let title = trimmed[hashes + 1..].trim().trim_end_matches('#').trim().to_string();
            if !title.is_empty() {
                out.push(Heading {
                    level: hashes as u8,
                    text: title,
                    line: idx as u32,
                });
            }
        }
    }
    out
}

/// Counts words in a Markdown note.
pub fn word_count(text: &str) -> u32 {
    text.split_whitespace().count() as u32
}

/// Toggles a Markdown task checkbox (`- [ ]` <-> `- [x]`) on 0-based `line`.
pub fn toggle_task(text: &str, line: u32) -> String {
    let target = line as usize;
    let mut out = Vec::new();
    for (i, ln) in text.split('\n').enumerate() {
        if i == target {
            if let Some(pos) = ln.find("[ ]") {
                let mut s = ln.to_string();
                s.replace_range(pos..pos + 3, "[x]");
                out.push(s);
                continue;
            }
            if let Some(pos) = ln.find("[x]").or_else(|| ln.find("[X]")) {
                let mut s = ln.to_string();
                s.replace_range(pos..pos + 3, "[ ]");
                out.push(s);
                continue;
            }
        }
        out.push(ln.to_string());
    }
    out.join("\n")
}

/// Case-insensitive full-text search across a map of `(path -> content)`.
pub fn search_notes(notes: &[(String, String)], query: &str) -> Vec<SearchHit> {
    let q = query.trim().to_lowercase();
    if q.is_empty() {
        return Vec::new();
    }
    let mut hits = Vec::new();
    for (path, text) in notes {
        if crate::pq_lock::is_locked(text) {
            continue;
        }
        for (idx, line) in text.lines().enumerate() {
            if line.to_lowercase().contains(&q) {
                hits.push(SearchHit {
                    path: path.clone(),
                    line: idx as u32,
                    snippet: line.trim().chars().take(120).collect(),
                });
                if hits.len() >= 200 {
                    return hits;
                }
            }
        }
    }
    hits
}

/// Aggregates `#tag` counts across all unlocked notes, sorted by frequency then name.
pub fn aggregate_tags(notes: &[(String, String)]) -> Vec<(String, u32)> {
    let mut counts: BTreeMap<String, u32> = BTreeMap::new();
    for (_, text) in notes {
        if crate::pq_lock::is_locked(text) {
            continue;
        }
        let unique: BTreeSet<String> = note_tags(text).into_iter().collect();
        for tag in unique {
            *counts.entry(tag).or_default() += 1;
        }
    }
    let mut v: Vec<(String, u32)> = counts.into_iter().collect();
    v.sort_by(|a, b| b.1.cmp(&a.1).then_with(|| a.0.cmp(&b.0)));
    v
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_tags_headings_links_and_toggles_tasks() {
        let doc = "# Titolo\n\nTesto con [[Altra Nota|alias]] e #lavoro #idee/2026\n\n- [ ] Fare spesa\n```\n#non_tag\n```\n";
        assert_eq!(note_tags(doc), vec!["lavoro", "idee/2026"]);
        assert_eq!(wiki_links(doc), vec!["Altra Nota"]);
        let hs = headings(doc);
        assert_eq!(hs.len(), 1);
        assert_eq!(hs[0].text, "Titolo");
        let toggled = toggle_task(doc, 4);
        assert!(toggled.contains("- [x] Fare spesa"));
        assert_eq!(toggle_task(&toggled, 4), doc);
    }
}
