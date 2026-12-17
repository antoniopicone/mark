//! Locking notes in the app: the lock dialog, unlock, lock again and remove the password.

use rune::Tx;

use crate::app::{App, Mode, Unlocked};
use crate::lock;

impl App {
    /// Seals an unlocked note's new text into the folder copy, to save soon.
    pub(crate) fn store_unlocked(&mut self, rel: &str, text: String) {
        let Some(u) = self.unlocked.get_mut(rel) else { return };
        if u.text == text {
            return;
        }
        u.text = text;
        let sealed = lock::seal(&u.key, &u.text);
        if let Some(v) = &mut self.vault {
            v.files.insert(rel.to_string(), sealed);
        }
        self.mark_dirty_pub(rel);
    }

    /// An unlocked note changed outside the app, through sync or another app. The new text
    /// opens with the key in memory, or the note locks again.
    pub(crate) fn outside_locked_text(&mut self, rel: &str, text: String) {
        let opened = match self.unlocked.get(rel) {
            Some(u) if lock::is_locked(&text) => lock::open_with(&u.key, &text).map(Some),
            Some(_) => Ok(None),
            None => return,
        };
        if let Some(v) = &mut self.vault {
            v.files.insert(rel.to_string(), text.clone());
        }
        match opened {
            Ok(Some(plain)) => {
                if let Some(u) = self.unlocked.get_mut(rel) {
                    u.text = plain.clone();
                }
                if let Some(e) = self.edits.get_mut(rel) {
                    let (a, b) = (e.anchor.min(plain.len()), e.focus.min(plain.len()));
                    e.replace_text(plain);
                    e.set_selection(a, b);
                }
            }
            // The password was removed elsewhere: the note is plain now.
            Ok(None) => {
                self.unlocked.remove(rel);
                if let Some(e) = self.edits.get_mut(rel) {
                    e.replace_text(text);
                }
            }
            Err(_) => {
                self.unlocked.remove(rel);
                self.edits.remove(rel);
                let name = crate::md::base(rel);
                self.notice = Some(match self.lang() {
                    crate::i18n::Lang::En => format!("{name} has another password now. Unlock it again."),
                    crate::i18n::Lang::It => format!("{name} ora ha un'altra password. Sbloccala di nuovo."),
                });
            }
        }
    }

    /// Opens the dialog that asks for a new password, for the active note.
    pub fn ask_lock(&mut self, tx: &mut Tx) {
        let Some(a) = self.active.clone() else { return };
        if self.note_unlocked(&a) {
            self.relock();
            return;
        }
        if self.note_locked(&a) {
            return;
        }
        self.ask_lock_paths(vec![a], tx);
    }

    /// Opens the post-quantum lock dialog for one or more plain notes (from the sidebar menu).
    pub fn ask_lock_paths(&mut self, paths: Vec<String>, tx: &mut Tx) {
        let targets: Vec<String> = paths
            .into_iter()
            .filter(|p| self.files().contains_key(p) && !self.note_locked(p) && !self.note_unlocked(p))
            .collect();
        if targets.is_empty() {
            return;
        }
        self.lock_targets = targets;
        self.fields.remove("lock-pass");
        self.fields.remove("lock-repeat");
        self.tree_menu = None;
        self.lock_dialog = Some(String::new());
        tx.focus("lock-pass", false);
    }

    /// Locks one or more target notes with the password in the dialog (Post-Quantum v2).
    pub fn lock_note(&mut self, tx: &mut Tx) {
        let pass = self.fields.get("lock-pass").map(|e| e.text.clone()).unwrap_or_default();
        let repeat = self.fields.get("lock-repeat").map(|e| e.text.clone()).unwrap_or_default();
        if pass.chars().count() < lock::MIN_PASSWORD {
            let min = lock::MIN_PASSWORD;
            self.lock_dialog = Some(match self.lang() {
                crate::i18n::Lang::En => format!("The password needs at least {min} characters."),
                crate::i18n::Lang::It => format!("La password deve avere almeno {min} caratteri."),
            });
            return;
        }
        if pass != repeat {
            self.lock_dialog = Some(self.lang().t("ui.the_two_passwords_are_not_the_same").into());
            return;
        }
        let targets = if !self.lock_targets.is_empty() {
            std::mem::take(&mut self.lock_targets)
        } else {
            self.active.clone().into_iter().collect()
        };
        if targets.is_empty() {
            self.lock_dialog = None;
            return;
        }
        self.lock_dialog = None;
        self.fields.remove("lock-pass");
        self.fields.remove("lock-repeat");

        let batch = targets.len() > 1;
        for path in targets {
            if !self.files().contains_key(&path) || self.note_locked(&path) || self.note_unlocked(&path) {
                continue;
            }
            let plain = if self.active.as_deref() == Some(path.as_str()) {
                self.active_text().to_string()
            } else {
                self.edits
                    .get(&path)
                    .map(|e| e.text.clone())
                    .or_else(|| self.files().get(&path).cloned())
                    .unwrap_or_default()
            };
            let key = lock::new_key(&pass);
            if self.active.as_deref() == Some(path.as_str()) && !batch {
                // Single active note stays open after locking, locking when closed or via "Lock now".
                self.unlocked.insert(path.clone(), Unlocked { key, text: String::new() });
                self.store_unlocked(&path, plain);
            } else {
                let sealed = lock::seal(&key, &plain);
                if let Some(v) = &mut self.vault {
                    v.files.insert(path.clone(), sealed);
                }
                self.edits.remove(&path);
                self.unlocked.remove(&path);
                self.mark_dirty_pub(&path);
            }
        }
        if batch {
            self.selected_notes.clear();
        }
        self.flush_notes();
        self.rebuild_names_pub();
        self.focus_editor(tx);
    }

    /// Re-locks a specific unlocked note by path.
    pub fn relock_path(&mut self, path: &str) {
        if !self.unlocked.contains_key(path) {
            return;
        }
        self.flush_notes();
        self.unlocked.remove(path);
        self.edits.remove(path);
        if self.active.as_deref() == Some(path) {
            self.unlock_error = None;
            self.fields.remove("unlock-pass");
        }
    }

    /// Locks the active note again: its plain text leaves memory.
    pub fn relock(&mut self) {
        let Some(a) = self.active.clone() else { return };
        if !self.unlocked.contains_key(&a) {
            return;
        }
        self.flush_notes();
        self.unlocked.remove(&a);
        self.edits.remove(&a);
        self.unlock_error = None;
        self.fields.remove("unlock-pass");
    }

    /// Opens the active locked note with the password in the lock panel.
    pub fn unlock(&mut self, tx: &mut Tx) {
        let Some(a) = self.active.clone() else { return };
        let Some(text) = self.files().get(&a).cloned() else { return };
        let pass = self.fields.get("unlock-pass").map(|e| e.text.clone()).unwrap_or_default();
        match lock::open(&text, &pass) {
            Ok((plain, key)) => {
                self.unlock_error = None;
                self.fields.remove("unlock-pass");
                self.edits.remove(&a);
                self.unlocked.insert(a, Unlocked { key, text: plain });
                self.rebuild_names_pub();
                self.focus_editor(tx);
            }
            Err(e) => self.unlock_error = Some(self.lang().lock_error(e)),
        }
    }

    /// Starts Touch ID / macOS Keychain post-quantum unlock (`ML-KEM-1024 + X25519`) on a
    /// background thread so the UI stays responsive while the system auth prompt is visible.
    pub fn unlock_with_biometrics(&mut self) {
        if self.bio_unlock.is_some() {
            return;
        }
        let Some(a) = self.active.clone() else { return };
        let Some(text) = self.files().get(&a).cloned() else { return };
        let reason = match self.lang() {
            crate::i18n::Lang::It => format!("Sblocca la nota protetta «{}»", crate::md::base(&a)),
            crate::i18n::Lang::En => format!("Unlock protected note “{}”", crate::md::base(&a)),
        };
        self.unlock_error = None;
        self.bio_unlock = Some(crate::sync::app::Job::spawn(self.waker.clone(), move || {
            let id = crate::keychain::authenticate_and_load_identity(&reason)?;
            let (plain, key) = lock::open_with_identity(&text, &id)?;
            Ok((a, plain, key))
        }));
    }

    /// Picks up a completed biometric post-quantum unlock job.
    pub(crate) fn poll_bio_unlock(&mut self, tx: &mut Tx) -> bool {
        let Some(res) = self.bio_unlock.as_ref().and_then(crate::sync::app::Job::take) else {
            return false;
        };
        self.bio_unlock = None;
        match res {
            Ok((a, plain, key)) => {
                self.unlock_error = None;
                self.fields.remove("unlock-pass");
                self.edits.remove(&a);
                self.unlocked.insert(a, Unlocked { key, text: plain });
                self.rebuild_names_pub();
                self.focus_editor(tx);
            }
            Err(e) => self.unlock_error = Some(self.lang().lock_error(e)),
        }
        true
    }

    /// Saves the active unlocked note as plain text again.
    pub fn remove_password(&mut self, tx: &mut Tx) {
        let Some(a) = self.active.clone() else { return };
        self.unprotect_unlocked_path(&a, tx);
    }

    /// Saves an already-unlocked note as plain text again.
    pub fn unprotect_unlocked_path(&mut self, path: &str, tx: &mut Tx) {
        let Some(u) = self.unlocked.remove(path) else { return };
        if let Some(v) = &mut self.vault {
            v.files.insert(path.to_string(), u.text);
        }
        self.mark_dirty_pub(path);
        self.flush_notes();
        self.rebuild_names_pub();
        if self.active.as_deref() == Some(path) && self.mode == Mode::Source {
            self.focus_editor(tx);
        }
    }

    /// Removes protection from one or more protected notes: if all of them are already unlocked
    /// in memory they are unprotected immediately; otherwise opens the Remove Protection dialog.
    pub fn ask_unprotect_paths(&mut self, paths: Vec<String>, tx: &mut Tx) {
        let targets: Vec<String> = paths
            .into_iter()
            .filter(|p| self.files().contains_key(p) && (self.note_locked(p) || self.note_unlocked(p)))
            .collect();
        if targets.is_empty() {
            return;
        }
        self.tree_menu = None;
        if targets.iter().all(|p| self.note_unlocked(p)) {
            for p in &targets {
                if let Some(u) = self.unlocked.remove(p) {
                    if let Some(v) = &mut self.vault {
                        v.files.insert(p.clone(), u.text);
                    }
                    self.mark_dirty_pub(p);
                }
            }
            if targets.len() > 1 {
                self.selected_notes.clear();
            }
            self.flush_notes();
            self.rebuild_names_pub();
            self.focus_editor(tx);
            return;
        }
        self.unprotect_targets = targets;
        self.fields.remove("unprotect-pass");
        self.unprotect_dialog = Some(String::new());
        tx.focus("unprotect-pass", false);
    }

    /// Decrypts all `unprotect_targets` with the password in the Remove Protection dialog and
    /// saves them as plain `.md` files again.
    pub fn unprotect_notes_with_password(&mut self, tx: &mut Tx) {
        let pass = self.fields.get("unprotect-pass").map(|e| e.text.clone()).unwrap_or_default();
        let targets = self.unprotect_targets.clone();
        if targets.is_empty() {
            self.unprotect_dialog = None;
            return;
        }
        let mut plain_results: Vec<(String, String)> = Vec::new();
        let mut first_err: Option<String> = None;
        for path in &targets {
            if let Some(u) = self.unlocked.get(path) {
                plain_results.push((path.clone(), u.text.clone()));
                continue;
            }
            let Some(sealed) = self.files().get(path) else { continue };
            match lock::open(sealed, &pass) {
                Ok((plain, _)) => plain_results.push((path.clone(), plain)),
                Err(e) => {
                    if first_err.is_none() {
                        first_err = Some(self.lang().lock_error(e));
                    }
                }
            }
        }
        if plain_results.is_empty() {
            self.unprotect_dialog = Some(first_err.unwrap_or_else(|| self.lang().lock_error("The password does not open this note.".into())));
            return;
        }
        self.apply_unprotected(plain_results, first_err, tx);
    }

    /// Starts Touch ID / macOS Keychain post-quantum unprotect for `unprotect_targets`.
    pub fn unprotect_with_biometrics(&mut self) {
        if self.bio_unprotect.is_some() {
            return;
        }
        let targets = self.unprotect_targets.clone();
        if targets.is_empty() {
            return;
        }
        let mut items: Vec<(String, Option<String>, Option<String>)> = Vec::new();
        for path in targets {
            if let Some(u) = self.unlocked.get(&path) {
                items.push((path, Some(u.text.clone()), None));
            } else if let Some(sealed) = self.files().get(&path).cloned() {
                items.push((path, None, Some(sealed)));
            }
        }
        let n = items.len();
        let reason = match self.lang() {
            crate::i18n::Lang::It => {
                if n == 1 {
                    format!("Rimuovi la protezione da «{}»", crate::md::base(&items[0].0))
                } else {
                    format!("Rimuovi la protezione da {n} note")
                }
            }
            crate::i18n::Lang::En => {
                if n == 1 {
                    format!("Remove protection from “{}”", crate::md::base(&items[0].0))
                } else {
                    format!("Remove protection from {n} notes")
                }
            }
        };
        self.unprotect_dialog = Some(String::new());
        self.bio_unprotect = Some(crate::sync::app::Job::spawn(self.waker.clone(), move || {
            let id = crate::keychain::authenticate_and_load_identity(&reason)?;
            let mut out = Vec::new();
            let mut last_err = None;
            for (path, already_plain, sealed) in items {
                if let Some(plain) = already_plain {
                    out.push((path, plain));
                } else if let Some(text) = sealed {
                    match lock::open_with_identity(&text, &id) {
                        Ok((plain, _)) => out.push((path, plain)),
                        Err(e) => last_err = Some(e),
                    }
                }
            }
            if out.is_empty() {
                return Err(last_err.unwrap_or_else(|| "This device's vault key cannot open this note.".into()));
            }
            Ok(out)
        }));
    }

    pub(crate) fn poll_bio_unprotect(&mut self, tx: &mut Tx) -> bool {
        let Some(res) = self.bio_unprotect.as_ref().and_then(crate::sync::app::Job::take) else {
            return false;
        };
        self.bio_unprotect = None;
        match res {
            Ok(results) => {
                let skipped = self.unprotect_targets.len().saturating_sub(results.len());
                let warn = if skipped > 0 {
                    Some(match self.lang() {
                        crate::i18n::Lang::It => format!("{skipped} note non sbloccabili con questa chiave sono rimaste protette."),
                        crate::i18n::Lang::En => format!("{skipped} notes could not be unlocked with this key and stayed protected."),
                    })
                } else {
                    None
                };
                self.apply_unprotected(results, warn, tx);
            }
            Err(e) => self.unprotect_dialog = Some(self.lang().lock_error(e)),
        }
        true
    }

    fn apply_unprotected(&mut self, results: Vec<(String, String)>, partial_warning: Option<String>, tx: &mut Tx) {
        let batch = self.unprotect_targets.len() > 1;
        for (path, plain) in results {
            self.unlocked.remove(&path);
            self.edits.remove(&path);
            if let Some(v) = &mut self.vault {
                v.files.insert(path.clone(), plain);
            }
            self.mark_dirty_pub(&path);
        }
        self.unprotect_dialog = None;
        self.unprotect_targets.clear();
        self.fields.remove("unprotect-pass");
        if batch {
            self.selected_notes.clear();
        }
        if let Some(w) = partial_warning {
            self.notice = Some(w);
        }
        self.flush_notes();
        self.rebuild_names_pub();
        self.focus_editor(tx);
    }
}
