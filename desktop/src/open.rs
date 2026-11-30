//! Notes and folders opened from outside the app: Finder's "Open with", a drop on the Dock
//! icon, and a drop on the window.

use std::path::{Component, Path, PathBuf};

use rune::Tx;

use crate::app::App;

/// Wakes the window when macOS hands the app a document.
pub fn watch(waker: rune::Waker) {
    #[cfg(target_os = "macos")]
    {
        winit::platform::macos::opened_files::on_arrival({
            let waker = waker.clone();
            move || waker()
        });
        // The documents that launched the app are already waiting.
        waker();
    }
    #[cfg(not(target_os = "macos"))]
    let _ = waker;
}

fn is_note(p: &Path) -> bool {
    p.extension().is_some_and(|e| e.eq_ignore_ascii_case("md"))
}

/// What a drop on the window takes.
pub fn accepts(p: &Path) -> bool {
    is_note(p) || p.is_dir()
}

/// The note's path inside `root`, `/`-separated. None when the folder's notes leave it out:
/// it is outside `root`, or hidden.
pub(crate) fn inside(root: &Path, file: &Path) -> Option<String> {
    let rel = file.strip_prefix(root.canonicalize().ok()?).ok()?;
    let mut parts = Vec::new();
    for c in rel.components() {
        let Component::Normal(name) = c else { return None };
        let name = name.to_str()?;
        if name.starts_with('.') || name == "node_modules" {
            return None;
        }
        parts.push(name);
    }
    (!parts.is_empty()).then(|| parts.join("/"))
}

impl App {
    pub(crate) fn poll_opened_files(&mut self, tx: &mut Tx) -> bool {
        #[cfg(target_os = "macos")]
        {
            let paths = winit::platform::macos::opened_files::take();
            if paths.is_empty() {
                return false;
            }
            self.open_paths(&paths, tx);
            true
        }
        #[cfg(not(target_os = "macos"))]
        {
            let _ = tx;
            false
        }
    }

    /// The folder to show for a note: the open one if it holds the note, else the closest
    /// folder Mark knows that does, else the note's own folder.
    pub(crate) fn folder_for(&self, file: &Path) -> Option<PathBuf> {
        if let Some(v) = self.vault.as_ref().filter(|v| inside(&v.path, file).is_some()) {
            return Some(v.path.clone());
        }
        self.persist
            .vaults
            .iter()
            .filter(|v| inside(&v.path, file).is_some())
            .max_by_key(|v| v.path.components().count())
            .map(|v| v.path.clone())
            .or_else(|| file.parent().map(Path::to_path_buf))
    }

    /// Call before opening `root` to show a file in it: a folder Mark did not know stays out
    /// of sync until the person turns it on.
    pub(crate) fn hold_new_folder(&mut self, root: &Path) {
        let real = root.canonicalize().ok();
        let known = self.persist.vaults.iter().any(|v| v.path == root || (real.is_some() && v.path.canonicalize().ok() == real));
        if !known {
            self.persist.sync_held.insert(root.to_path_buf());
            self.persist_later();
        }
    }

    /// Opens a folder, or notes as tabs with the first one in front. Notes from outside the
    /// first note's folder stay closed.
    pub fn open_paths(&mut self, paths: &[PathBuf], tx: &mut Tx) {
        let paths: Vec<PathBuf> = paths.iter().filter_map(|p| p.canonicalize().ok()).collect();
        let notes: Vec<&PathBuf> = paths.iter().filter(|p| p.is_file() && is_note(p)).collect();
        let Some(first) = notes.first() else {
            if let Some(dir) = paths.iter().find(|p| p.is_dir()) {
                if !self.is_open(dir) {
                    self.open_vault(dir.clone(), tx);
                }
            } else if !paths.is_empty() {
                self.notice = Some(self.lang().pick("Mark opens folders and .md files.", "Mark apre cartelle e file .md.").into());
            }
            return;
        };
        let Some(root) = self.folder_for(first) else { return };
        if !self.is_open(&root) {
            self.hold_new_folder(&root);
            self.open_vault(root.clone(), tx);
            if !self.is_open(&root) {
                return;
            }
        }
        self.screen = crate::app::Screen::Vault;
        self.settings_open = false;
        let mut left_out = 0;
        // Last to first, so the first note ends in front.
        for file in notes.iter().rev() {
            match inside(&root, file).filter(|rel| self.take_in(rel, file)) {
                Some(rel) => self.open_file(&rel, None, tx),
                None => left_out += 1,
            }
        }
        if left_out > 0 {
            self.notice = Some(match self.lang() {
                crate::i18n::Lang::En => format!("Could not open {left_out} of the notes: they are hidden, unreadable or in another folder."),
                crate::i18n::Lang::It => format!("Impossibile aprire {left_out} note: sono nascoste, illeggibili o in un'altra cartella."),
            });
        }
    }

    fn is_open(&self, root: &Path) -> bool {
        self.screen == crate::app::Screen::Vault
            && self.vault.as_ref().is_some_and(|v| v.path == root || v.path.canonicalize().is_ok_and(|p| p == root))
    }

    /// Makes sure the folder's notes include `rel`. A file made a moment ago may not have
    /// reached the folder watcher yet.
    fn take_in(&mut self, rel: &str, file: &Path) -> bool {
        if self.files().contains_key(rel) {
            return true;
        }
        let Ok(text) = std::fs::read_to_string(file) else { return false };
        let Some(v) = &mut self.vault else { return false };
        v.files.insert(rel.to_string(), text.replace("\r\n", "\n"));
        self.rebuild_names_pub();
        true
    }
}

#[cfg(test)]
mod tests {
    use rune::{Env, Runtime};

    /// A note outside every known folder opens its own folder, one inside the open folder
    /// keeps it, and several open as tabs with the first in front.
    #[test]
    fn notes_open_from_outside() {
        let _env = crate::scroll_tests::ENV.lock().unwrap_or_else(|e| e.into_inner());
        let dir = std::env::temp_dir().join(format!("mark-open-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        // SAFETY: the ENV lock keeps other tests that read these variables out.
        unsafe {
            std::env::set_var("HOME", &dir);
            std::env::set_var("XDG_CONFIG_HOME", dir.join("cfg"));
            std::env::set_var("XDG_DATA_HOME", dir.join("data"));
        }
        let other = dir.join("other");
        std::fs::create_dir_all(other.join("sub")).unwrap();
        std::fs::write(other.join("a.md"), "# A").unwrap();
        std::fs::write(other.join("sub/b.MD"), "# B").unwrap();
        std::fs::write(other.join(".hidden.md"), "# H").unwrap();
        let mut rt = Runtime::new(crate::app::init(), crate::ui::view, (1280.0, 800.0), Env { system_dark: false, scale: 1.0 });
        rt.frame(1.0 / 60.0);
        rt.update(|s, tx| {
            s.persist.settings.language = "en".into();
            s.open_paths(&[other.join("a.md")], tx);
            let root = other.canonicalize().unwrap();
            assert_eq!(s.vault.as_ref().unwrap().path, root);
            assert_eq!(s.active.as_deref(), Some("a.md"));

            s.open_paths(&[other.join("sub/b.MD")], tx);
            assert_eq!(s.vault.as_ref().unwrap().path, root, "the open folder holds it");
            assert_eq!(s.active.as_deref(), Some("sub/b.MD"));

            std::fs::write(other.join("new.md"), "# New").unwrap();
            s.open_paths(&[other.join("new.md"), other.join("a.md")], tx);
            assert_eq!(s.active.as_deref(), Some("new.md"), "the first is in front");
            assert_eq!(s.active_text(), "# New");

            assert!(s.notice.is_none());

            // The folder came in with a file, so it stays out of sync until turned on.
            s.persist.settings.sync.provider = "s3".into();
            s.persist.settings.sync.connected = true;
            assert!(s.sync_held() && !s.sync_ready());
            s.sync_now();
            assert!(!s.sync.busy());
            assert_eq!(s.sync_label().unwrap().0, "sync off for this folder");
            s.open_paths(std::slice::from_ref(&root), tx);
            assert!(s.sync_held(), "opening it again does not turn sync on");
            s.persist.settings.sync.when = "manual".into();
            s.allow_sync();
            assert!(!s.sync_held() && s.sync_ready());
            s.persist.settings.sync.connected = false;

            // A folder opened as a folder syncs as before.
            let plain = dir.join("plain");
            std::fs::create_dir_all(&plain).unwrap();
            std::fs::write(plain.join("p.md"), "# P").unwrap();
            s.open_paths(std::slice::from_ref(&plain), tx);
            assert!(!s.sync_held());
            s.open_paths(&[plain.join("p.md")], tx);
            assert!(!s.sync_held(), "a known folder is not held");
            s.open_paths(&[other.join("a.md")], tx);
            s.open_paths(&[other.join(".hidden.md")], tx);
            assert!(s.notice.is_some(), "a hidden note says why it stays closed");
        });
        let _ = std::fs::remove_dir_all(&dir);
    }
}
