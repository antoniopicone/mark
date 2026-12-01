//! Caches for what the view reads from the active note and from the whole folder.
//!
//! The view runs again on every frame that changes something on screen: a hover, a scroll, a
//! caret blink, an animation. The notes change only when someone types or a file changes. So
//! what the view derives from them is kept here and made again only when its input changed.

use std::collections::HashMap;
use std::sync::{Arc, Mutex, OnceLock};

use crate::md::{self, Block, Heading, SearchResult, TableLine};

/// What the view reads from one text: made on first use, kept until the text changes.
pub struct Doc {
    text: String,
    blocks: OnceLock<Vec<Block>>,
    headings: OnceLock<Vec<Heading>>,
    tables: OnceLock<Vec<Option<TableLine>>>,
    code: OnceLock<HashMap<usize, Vec<crate::highlight::Tok>>>,
    words: OnceLock<usize>,
}

impl Doc {
    fn new(text: &str) -> Doc {
        Doc {
            text: text.to_string(),
            blocks: OnceLock::new(),
            headings: OnceLock::new(),
            tables: OnceLock::new(),
            code: OnceLock::new(),
            words: OnceLock::new(),
        }
    }
    /// The preview's blocks.
    pub fn blocks(&self) -> &[Block] {
        self.blocks.get_or_init(|| md::blocks(&self.text))
    }
    pub fn headings(&self) -> &[Heading] {
        self.headings.get_or_init(|| md::headings(&self.text))
    }
    /// The table part of each line, for source mode.
    pub fn tables(&self) -> &[Option<TableLine>] {
        self.tables.get_or_init(|| md::table_lines(&self.text))
    }
    /// The colours of each line of code, for source mode.
    pub fn code(&self) -> &HashMap<usize, Vec<crate::highlight::Tok>> {
        self.code.get_or_init(|| crate::highlight::note_lines(&self.text))
    }
    pub fn words(&self) -> usize {
        *self.words.get_or_init(|| md::words(&self.text))
    }
}

/// The last result for a key that names everything the result depends on.
struct ByKey<K, T> {
    last: Mutex<Option<(K, Arc<T>)>>,
}

impl<K, T> Default for ByKey<K, T> {
    fn default() -> Self {
        ByKey { last: Mutex::new(None) }
    }
}

impl<K: PartialEq, T> ByKey<K, T> {
    fn get(&self, key: K, make: impl FnOnce() -> T) -> Arc<T> {
        let mut last = self.last.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
        if let Some((k, v)) = &*last
            && *k == key
        {
            return v.clone();
        }
        let v = Arc::new(make());
        *last = Some((key, v.clone()));
        v
    }
}

/// The caches of one app.
#[derive(Default)]
pub struct Memo {
    /// Comparing a text with the last one is a plain memory compare, far cheaper than reading
    /// its Markdown again.
    doc: Mutex<Option<Arc<Doc>>>,
    backlinks: ByKey<(String, u64), Vec<(String, usize)>>,
    tags: ByKey<u64, Vec<(String, usize)>>,
    tagged: ByKey<(Vec<String>, u64), std::collections::BTreeSet<String>>,
    search: ByKey<(String, u64), Vec<SearchResult>>,
    /// The margins of the preview's kept blocks, by the version of each block.
    margins: Mutex<HashMap<u64, (f32, f32)>>,
}

impl Memo {
    /// What the view reads from `text`, the active note's.
    pub fn doc(&self, text: &str) -> Arc<Doc> {
        let mut slot = self.doc.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
        match &*slot {
            Some(d) if d.text == text => d.clone(),
            _ => {
                let d = Arc::new(Doc::new(text));
                *slot = Some(d.clone());
                d
            }
        }
    }

    /// The margins of a preview block kept under `version`.
    pub fn margins(&self, version: u64) -> Option<(f32, f32)> {
        self.margins.lock().unwrap_or_else(std::sync::PoisonError::into_inner).get(&version).copied()
    }

    pub fn set_margins(&self, version: u64, m: (f32, f32)) {
        let mut map = self.margins.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
        // Old versions pile up as notes are edited; a block missing here only builds again.
        if map.len() > 4096 {
            map.clear();
        }
        map.insert(version, m);
    }

    /// The notes that link to `active`. `others` changes whenever a note other than the
    /// active one does, so typing in the active note does not read the folder again.
    pub fn backlinks(&self, files: &std::collections::BTreeMap<String, String>, active: &str, others: u64) -> Arc<Vec<(String, usize)>> {
        self.backlinks.get((active.to_string(), others), || md::backlinks(files, active))
    }

    /// Every tag in the folder. `files_gen` changes with any note.
    pub fn tags(&self, files: &std::collections::BTreeMap<String, String>, files_gen: u64) -> Arc<Vec<(String, usize)>> {
        self.tags.get(files_gen, || md::tags(files))
    }

    /// The notes that have every tag of `tags`. `files_gen` changes with any note.
    pub fn tagged(&self, files: &std::collections::BTreeMap<String, String>, tags: &std::collections::BTreeSet<String>, files_gen: u64) -> Arc<std::collections::BTreeSet<String>> {
        let key: Vec<String> = tags.iter().cloned().collect();
        self.tagged.get((key, files_gen), || {
            files.iter().filter(|(_, t)| {
                let have = md::note_tags(t);
                tags.iter().all(|w| have.contains(w))
            }).map(|(p, _)| p.clone()).collect()
        })
    }

    /// The search results for `q`. `files_gen` changes with any note.
    pub fn search(&self, files: &std::collections::BTreeMap<String, String>, q: &str, files_gen: u64) -> Arc<Vec<SearchResult>> {
        self.search.get((q.to_string(), files_gen), || md::search(files, q))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_doc_is_read_again_only_when_its_text_changes() {
        let m = Memo::default();
        let a = m.doc("# One\n\nSome words here");
        assert_eq!(a.words(), 4);
        assert!(Arc::ptr_eq(&a, &m.doc("# One\n\nSome words here")), "the same text is kept");
        let b = m.doc("# One\n\nSome more words here");
        assert!(!Arc::ptr_eq(&a, &b));
        assert_eq!(b.words(), 5);
        assert_eq!(b.headings().len(), 1);
    }

    #[test]
    fn folder_results_follow_their_generation() {
        let m = Memo::default();
        let mut files = std::collections::BTreeMap::new();
        files.insert("A.md".to_string(), "See [[B]] #x".to_string());
        files.insert("B.md".to_string(), "# B".to_string());
        assert_eq!(m.backlinks(&files, "B.md", 1).len(), 1);
        files.insert("C.md".to_string(), "[[B]] #y".to_string());
        assert_eq!(m.backlinks(&files, "B.md", 1).len(), 1, "same generation, same answer");
        assert_eq!(m.backlinks(&files, "B.md", 2).len(), 2, "a new generation reads again");
        assert_eq!(m.tags(&files, 2).len(), 2);
        assert_eq!(m.search(&files, "[[b]]", 2).len(), 2);
    }
}

/// Timings for the audit: `cargo test --release bench_ -- --ignored --nocapture`.
#[cfg(test)]
mod bench {
    use super::*;
    use std::time::Instant;

    fn vault(n: usize) -> std::collections::BTreeMap<String, String> {
        (0..n)
            .map(|i| {
                let body = format!("# Note {i}\n\nSome text with a link to [[Note {}]] and #tag{}.\n\n", (i * 7) % n, i % 20).repeat(12);
                (format!("Folder {}/Note {i}.md", i % 10), body)
            })
            .collect()
    }

    fn per_call(f: impl Fn(), n: u32) -> f64 {
        let t = Instant::now();
        for _ in 0..n {
            f();
        }
        t.elapsed().as_secs_f64() * 1e6 / n as f64
    }

    #[test]
    #[ignore]
    fn bench_frame_work() {
        let files = vault(2000);
        let bytes: usize = files.values().map(String::len).sum();
        let m = Memo::default();
        let active = "Folder 3/Note 3.md";
        let doc = files[active].repeat(40);
        println!("vault: {} notes, {} KB; note: {} KB", files.len(), bytes / 1024, doc.len() / 1024);
        let rows = [
            ("backlinks", per_call(|| drop(md::backlinks(&files, active)), 50), per_call(|| drop(m.backlinks(&files, active, 1)), 50)),
            ("tags", per_call(|| drop(md::tags(&files)), 20), per_call(|| drop(m.tags(&files, 1)), 20)),
            ("search", per_call(|| drop(md::search(&files, "link")), 20), per_call(|| drop(m.search(&files, "link", 1)), 20)),
            (
                "note parse",
                per_call(|| drop((md::blocks(&doc), md::headings(&doc), md::table_lines(&doc), crate::highlight::note_lines(&doc), md::words(&doc))), 50),
                per_call(
                    || {
                        let d = m.doc(&doc);
                        let _ = (d.blocks().len(), d.headings().len(), d.tables().len(), d.code().len(), d.words());
                    },
                    50,
                ),
            ),
        ];
        println!("{:<12} {:>14} {:>14}", "per frame", "before (µs)", "after (µs)");
        for (name, before, after) in rows {
            println!("{name:<12} {before:>14.1} {after:>14.1}");
        }
    }
}
