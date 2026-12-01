//! Sync in the app: when it runs, the job thread, and what its outcome changes.

use std::sync::{Arc, Mutex};
use std::time::Duration;

use rune::Tx;

use super::{Outcome, Remote};
use crate::app::{App, SyncStatus};
use crate::vault::Op;

/// Work on another thread whose answer the app picks up in `poll`.
pub struct Job<T> {
    slot: Arc<Mutex<Option<Result<T, String>>>>,
}

impl<T: Send + 'static> Job<T> {
    pub(crate) fn spawn(waker: Option<rune::Waker>, f: impl FnOnce() -> Result<T, String> + Send + 'static) -> Job<T> {
        let slot: Arc<Mutex<Option<Result<T, String>>>> = Arc::default();
        let s2 = slot.clone();
        let _ = std::thread::Builder::new().name("mark-sync".into()).spawn(move || {
            let r = f();
            if let Ok(mut g) = s2.lock() {
                *g = Some(r);
            }
            if let Some(w) = waker {
                w();
            }
        });
        Job { slot }
    }

    pub(crate) fn take(&self) -> Option<Result<T, String>> {
        self.slot.lock().ok().and_then(|mut g| g.take())
    }
}

#[derive(Default)]
pub struct SyncState {
    job: Option<Job<Outcome>>,
    test: Option<Job<String>>,
    /// Another sync was asked for while one ran.
    again: bool,
    /// When the next sync is due, on the app clock.
    at: Option<f64>,
    /// The person pressed "Sync now", so the settings show how it went.
    manual: bool,
    /// The last sync failed, with this message.
    pub error: Option<String>,
    /// The pins the running sync started with. The app applies only what the sync changed.
    pins_sent: Option<std::collections::BTreeSet<String>>,
    /// When the last sync started, on the app clock. "Every 5 min" counts from it, so a sync
    /// that fails does not start again at once.
    last_try: Option<f64>,
    last_tick: f64,
    /// Nextcloud's sign-in in the browser: asking the server for it, then waiting for the
    /// person to approve it.
    nc_start: Option<Job<super::clouds::Flow>>,
    nc_wait: Option<Job<super::clouds::Login>>,
    nc_stop: Arc<std::sync::atomic::AtomicBool>,
    /// Google's sign-in: waiting for the browser to come back to Mark.
    g_wait: Option<Job<super::google::Login>>,
}

impl SyncState {
    pub fn busy(&self) -> bool {
        self.job.is_some()
    }
    pub fn testing(&self) -> bool {
        self.test.is_some()
    }
    /// Nextcloud's sign-in is under way.
    pub fn signing_in(&self) -> bool {
        self.nc_start.is_some() || self.nc_wait.is_some() || self.g_wait.is_some()
    }
}

pub fn ago_lang(ms: i64, lang: crate::i18n::Lang) -> String {
    let d = (super::sign::now_secs() * 1000 - ms).max(0) as f64 / 1000.0;
    lang.ago(d)
}

impl App {
    /// The remote for the open folder, from the settings.
    pub fn remote(&self) -> Option<Remote> {
        let sy = &self.settings().sync;
        if sy.provider == "none" {
            return None;
        }
        let cfg = sy.cfg.get(&sy.provider).cloned().unwrap_or_default();
        let prefix = self.remote_folder();
        Some(Remote { provider: sy.provider.clone(), cfg, prefix: super::clean_prefix(&prefix), encrypt: sy.encrypt, pass: sy.pass.clone() })
    }

    /// The remote folder of the open notes folder, as the settings show it.
    pub fn remote_folder(&self) -> String {
        let Some(v) = &self.vault else { return "Mark/Notes/".into() };
        let key = v.path.to_string_lossy().into_owned();
        self.settings().sync.folders.get(&key).filter(|p| !p.trim().is_empty()).cloned().unwrap_or_else(|| format!("Mark/{}/", v.name))
    }

    /// Why the backup cannot go where the settings say, before it is tried: a backup folder
    /// inside the notes folder, or around it.
    fn backup_overlap(&self, r: &Remote) -> Option<String> {
        let root = self.vault.as_ref()?.path.clone();
        let msg = super::overlap(r, &root)?;
        Some(match self.lang() {
            crate::i18n::Lang::En => msg,
            crate::i18n::Lang::It => "La cartella del backup è dentro la cartella delle note, o la contiene. Scegli un altro posto.".into(),
        })
    }

    /// Starts Nextcloud's sign-in: the browser opens on the server's page, and Mark waits for
    /// the person to approve it there.
    pub fn nextcloud_sign_in(&mut self) {
        let server = self.settings().sync.cfg.get("nextcloud").and_then(|c| c.get("server")).cloned().unwrap_or_default();
        // The address as typed: without a scheme, a server on the local network may answer
        // over http:// only.
        if let Err(msg) = super::clouds::nextcloud_server(&server) {
            self.sync_status = SyncStatus::Error { msg, missing: vec!["server".into()] };
            return;
        }
        self.sync.nc_stop = Arc::default();
        self.sync.nc_wait = None;
        self.sync_status = SyncStatus::Testing { msg: self.lang().t("backup.opening_nextcloud").into() };
        self.sync.nc_start = Some(Job::spawn(self.waker.clone(), move || super::clouds::nextcloud_start(&server)));
    }

    pub fn cancel_sign_in(&mut self) {
        self.sync.nc_stop.store(true, std::sync::atomic::Ordering::Relaxed);
        self.sync.nc_start = None;
        self.sync.nc_wait = None;
        self.sync.g_wait = None;
        self.sync_status = SyncStatus::Idle;
    }

    /// Forgets Nextcloud's app password. It stays valid on the server until removed there,
    /// in Settings, Security.
    pub fn nextcloud_sign_out(&mut self) {
        if let Some(c) = self.settings_mut().sync.cfg.get_mut("nextcloud") {
            c.remove("user");
            c.remove("userId");
            c.remove("appPassword");
        }
        self.sync_changed();
        self.sync_status = SyncStatus::Idle;
    }

    /// Starts Google's sign-in: the browser opens on Google's page, and comes back to a
    /// one-time address of Mark's once the person allowed it.
    pub fn google_sign_in(&mut self, tx: &mut Tx) {
        let cfg = self.settings().sync.cfg.get("gdrive").cloned().unwrap_or_default();
        let v = |k: &str| cfg.get(k).cloned().unwrap_or_default();
        let client = match super::google::Client::new(&v("clientId"), &v("clientSecret")) {
            Ok(c) => c,
            Err(msg) => {
                self.sync_status = SyncStatus::Error { msg, missing: vec!["clientId".into()] };
                return;
            }
        };
        let flow = match super::google::start(client) {
            Ok(f) => f,
            Err(msg) => {
                self.sync_status = SyncStatus::Error { msg, missing: Vec::new() };
                return;
            }
        };
        if let Err(e) = tx.open_url(&flow.url) {
            self.sync_status = SyncStatus::Error { msg: format!("{e}"), missing: Vec::new() };
            return;
        }
        let l = self.lang();
        let page = super::google::Page { done: l.t("backup.google_done").into(), failed: l.t("backup.google_failed").into() };
        self.sync.nc_stop = Arc::default();
        let stop = self.sync.nc_stop.clone();
        self.sync_status = SyncStatus::Testing { msg: l.t("backup.approve_in_the_browser").into() };
        self.sync.g_wait = Some(Job::spawn(self.waker.clone(), move || super::google::wait(flow, page, &stop)));
    }

    /// Forgets Google's sign-in. Mark stays in the account's list of apps until removed at
    /// myaccount.google.com, Security.
    pub fn google_sign_out(&mut self) {
        if let Some(c) = self.settings_mut().sync.cfg.get_mut("gdrive") {
            c.remove("refreshToken");
            c.remove("account");
        }
        self.sync_changed();
        self.sync_status = SyncStatus::Idle;
    }

    fn poll_nextcloud(&mut self, tx: &mut Tx) -> bool {
        let mut changed = false;
        if let Some(res) = self.sync.g_wait.as_ref().and_then(|j| j.take()) {
            self.sync.g_wait = None;
            changed = true;
            match res {
                Ok(login) => {
                    let c = self.settings_mut().sync.cfg.entry("gdrive".into()).or_default();
                    c.insert("refreshToken".into(), login.refresh_token);
                    c.insert("account".into(), login.account);
                    self.sync_changed();
                    self.persist_later();
                    self.start_test();
                }
                Err(msg) => self.sync_status = SyncStatus::Error { msg, missing: Vec::new() },
            }
        }
        if let Some(res) = self.sync.nc_start.as_ref().and_then(|j| j.take()) {
            self.sync.nc_start = None;
            changed = true;
            match res {
                Ok(flow) => {
                    if let Err(e) = tx.open_url(&flow.login) {
                        self.sync_status = SyncStatus::Error { msg: format!("{e}"), missing: Vec::new() };
                    } else {
                        self.sync_status = SyncStatus::Testing { msg: self.lang().t("backup.approve_in_the_browser").into() };
                        let stop = self.sync.nc_stop.clone();
                        self.sync.nc_wait = Some(Job::spawn(self.waker.clone(), move || super::clouds::nextcloud_poll(&flow, &stop)));
                    }
                }
                Err(msg) => self.sync_status = SyncStatus::Error { msg, missing: vec!["server".into()] },
            }
        }
        if let Some(res) = self.sync.nc_wait.as_ref().and_then(|j| j.take()) {
            self.sync.nc_wait = None;
            changed = true;
            match res {
                Ok(login) => {
                    let c = self.settings_mut().sync.cfg.entry("nextcloud".into()).or_default();
                    c.insert("server".into(), login.server);
                    c.insert("user".into(), login.user);
                    c.insert("userId".into(), login.user_id);
                    c.insert("appPassword".into(), login.app_password);
                    // The field shows the address Mark found, not the one typed.
                    self.fields.remove("sync:nextcloud:server");
                    self.sync_changed();
                    self.persist_later();
                    // The sign-in is the connection's test too.
                    self.start_test();
                }
                Err(msg) => self.sync_status = SyncStatus::Error { msg, missing: Vec::new() },
            }
        }
        changed
    }

    /// Sync is set up, its test passed, and the open folder may sync.
    pub fn sync_ready(&self) -> bool {
        let sy = &self.settings().sync;
        sy.provider != "none" && sy.connected && self.vault.is_some() && !self.sync_held()
    }

    /// The open folder came in with a file opened from outside, and sync is off for it.
    pub fn sync_held(&self) -> bool {
        self.vault.as_ref().is_some_and(|v| self.persist.sync_held.contains(&v.path))
    }

    /// Turns sync on for the open folder.
    pub fn allow_sync(&mut self) {
        let Some(path) = self.vault.as_ref().map(|v| v.path.clone()) else { return };
        // The same folder can be held under another path, such as through a link.
        let real = path.canonicalize().ok();
        self.persist.sync_held.retain(|p| *p != path && (real.is_none() || p.canonicalize().ok() != real));
        self.persist_later();
        self.sync_auto(0.2);
    }

    /// The settings changed, so the connection must be tested again.
    pub fn sync_changed(&mut self) {
        if self.persist.settings.sync.connected {
            self.persist.settings.sync.connected = false;
            self.persist_later();
        }
    }

    pub fn sync_soon(&mut self, delay: f64) {
        if self.sync_ready() {
            let due = self.now.get() + delay;
            self.sync.at = Some(self.sync.at.map_or(due, |a| a.min(due)));
        }
    }

    /// A sync the app starts by itself, when a folder opens or a test passes. "Manually" skips it.
    pub fn sync_auto(&mut self, delay: f64) {
        if self.settings().sync.when != "manual" {
            self.sync_soon(delay);
        }
    }

    /// Called after notes are saved: "On save" syncs a moment after typing stops.
    pub fn sync_after_save(&mut self) {
        if self.settings().sync.when == "save" {
            self.sync_soon(1.5);
        }
    }

    pub fn sync_now(&mut self) {
        if self.sync_held() {
            return;
        }
        self.sync.manual = true;
        self.sync_status = SyncStatus::Testing { msg: self.lang().t("ui.syncing").into() };
        self.start_sync();
    }

    fn start_sync(&mut self) {
        self.sync.at = None;
        if self.sync_held() {
            return;
        }
        self.sync.last_try = Some(self.now.get());
        if self.sync.job.is_some() {
            self.sync.again = true;
            return;
        }
        let (Some(r), Some(root)) = (self.remote(), self.vault.as_ref().map(|v| v.path.clone())) else { return };
        if let Some(msg) = self.backup_overlap(&r) {
            self.sync.error = Some(msg);
            return;
        }
        // Saved notes go to disk first, and the sync starts once the writer has caught up.
        self.flush_notes_quiet();
        let done = self.writer.barrier();
        let device = super::device_name();
        let pins: std::collections::BTreeSet<String> = self.pinned.iter().cloned().collect();
        self.sync.pins_sent = Some(pins.clone());
        self.sync.job = Some(Job::spawn(self.waker.clone(), move || {
            let _ = done.recv_timeout(Duration::from_secs(10));
            super::run(&r, &root, &device, &pins)
        }));
    }

    /// Writes unsaved notes without asking for another sync.
    fn flush_notes_quiet(&mut self) {
        let Some(v) = &self.vault else { return };
        for rel in std::mem::take(&mut self.dirty) {
            if let Some(text) = v.files.get(&rel) {
                self.writer.send(Op::Write { root: v.path.clone(), rel, text: text.clone() });
            }
        }
    }

    pub fn start_test(&mut self) {
        let Some(r) = self.remote() else { return };
        if let Some(msg) = self.backup_overlap(&r) {
            self.persist.settings.sync.connected = false;
            self.sync_status = SyncStatus::Error { msg, missing: Vec::new() };
            return;
        }
        let notes = self.files().len();
        let before = self.settings().sync.last_sync.is_some();
        self.sync_status = SyncStatus::Testing { msg: self.lang().t("ui.connecting").into() };
        self.sync.test = Some(Job::spawn(self.waker.clone(), move || super::test(&r, notes, before)));
    }

    /// Picks up finished jobs and starts due syncs. True when something on screen changed.
    pub fn poll_sync(&mut self, t: f64, tx: &mut Tx) -> bool {
        let mut changed = self.poll_nextcloud(tx);
        if let Some(res) = self.sync.test.as_ref().and_then(|j| j.take()) {
            self.sync.test = None;
            changed = true;
            match res {
                Ok(msg) => {
                    self.persist.settings.sync.connected = true;
                    self.sync_status = SyncStatus::Ok { msg };
                    self.persist_later();
                    self.sync_auto(0.2);
                    if self.setup == Some(crate::app::Setup::Backup) {
                        self.finish_setup(tx);
                    }
                }
                Err(msg) => {
                    self.persist.settings.sync.connected = false;
                    self.sync_status = SyncStatus::Error { msg, missing: Vec::new() };
                }
            }
        }
        if let Some(res) = self.sync.job.as_ref().and_then(|j| j.take()) {
            self.sync.job = None;
            changed = true;
            match res {
                Ok(out) => {
                    let n = self.files().len();
                    let place = out.place.clone();
                    self.apply_sync(out);
                    self.sync.error = None;
                    self.persist.settings.sync.last_sync = Some(super::sign::now_secs() * 1000);
                    self.persist_later();
                    if self.sync.manual {
                        let lang = self.lang();
                        let msg = match lang {
                            crate::i18n::Lang::En => format!("Synced {} with {place}.", lang.notes_count(n)),
                            crate::i18n::Lang::It => format!("Sincronizzate {} con {place}.", lang.notes_count(n)),
                        };
                        self.sync_status = SyncStatus::Ok { msg };
                    }
                }
                Err(msg) => {
                    if self.sync.manual {
                        self.sync_status = SyncStatus::Error { msg: msg.clone(), missing: Vec::new() };
                    }
                    self.sync.error = Some(msg);
                }
            }
            // After a sync that started by itself, the settings show the live state again.
            if !self.sync.manual && matches!(self.sync_status, SyncStatus::Ok { .. }) {
                self.sync_status = SyncStatus::Idle;
            }
            self.sync.manual = false;
            if std::mem::take(&mut self.sync.again) {
                self.sync_soon(0.5);
            }
        }
        if self.sync_ready() && self.sync.job.is_none() {
            if self.settings().sync.when == "interval" && self.sync.at.is_none() {
                let next = self.sync.last_try.map_or(t, |l| l + 300.0);
                self.sync.at = Some(next);
            }
            if let Some(at) = self.sync.at {
                if t >= at {
                    self.start_sync();
                    changed = true;
                } else {
                    tx.wake_after(Duration::from_secs_f64(at - t));
                }
            }
        }
        // "synced 2m ago" in the status bar moves on by itself.
        if self.sync_ready() {
            if t - self.sync.last_tick >= 30.0 {
                self.sync.last_tick = t;
                changed = true;
            }
            tx.wake_after(Duration::from_secs(30));
        }
        changed
    }

    /// Lays a sync's outcome over the open folder. A note that changed here while the sync ran
    /// keeps its new text, and the remote text comes in beside it as a conflict copy. A note
    /// another device deleted stays if it changed here. The next sync sends both up.
    pub(super) fn apply_sync(&mut self, mut out: Outcome) {
        // A result for a folder that is no longer open is dropped. Its base is not saved, so the
        // next sync of that folder starts from the last good record.
        let Some(root) = self.vault.as_ref().map(|v| v.path.clone()) else { return };
        if !out.root.as_os_str().is_empty() && out.root != root {
            return;
        }
        let failures_before = self.writer.failed.load(std::sync::atomic::Ordering::SeqCst);
        let base = out.base.take();
        let hash = |t: &str| super::sign::sha256_hex(t.as_bytes());
        let mut conflicts = out.conflicts;
        let mut any = false;
        for pl in out.pulls {
            let cur = self.files().get(&pl.path).map(|t| hash(t));
            if cur.as_deref() == Some(hash(&pl.text).as_str()) {
                continue;
            }
            let path = if self.dirty.contains(&pl.path) || cur != pl.seen {
                let taken: std::collections::BTreeSet<String> = self.files().keys().cloned().collect();
                let c = super::conflict_path(&pl.path, &pl.device, &taken);
                conflicts.push(c.clone());
                c
            } else {
                pl.path
            };
            let text = pl.text;
            self.writer.send(Op::Write { root: root.clone(), rel: path.clone(), text: text.clone() });
            // An unlocked note opens the new sealed text with its key, or locks again.
            if self.unlocked.contains_key(&path) {
                self.outside_locked_text(&path, text);
                any = true;
                continue;
            }
            if let Some(e) = self.edits.get_mut(&path) {
                let (a, b) = (e.anchor.min(text.len()), e.focus.min(text.len()));
                e.replace_text(text.clone());
                e.set_selection(a, b);
            }
            if let Some(v) = &mut self.vault {
                if !v.files.contains_key(&path) {
                    v.born.insert(path.clone(), crate::app::now_ns());
                    let mut d = crate::md::dir(&path).to_string();
                    while !d.is_empty() {
                        if !v.folders.contains(&d) {
                            v.folders.push(d.clone());
                        }
                        d = crate::md::dir(&d).to_string();
                    }
                    v.folders.sort();
                }
                v.files.insert(path, text);
            }
            any = true;
        }
        for (p, seen) in out.removes {
            let cur = self.files().get(&p).map(|t| hash(t));
            if self.dirty.contains(&p) || cur.as_deref() != Some(seen.as_str()) {
                continue;
            }
            if let Some(v) = &mut self.vault {
                v.files.remove(&p);
            }
            self.writer.send(Op::Delete { root: root.clone(), rel: p.clone() });
            if self.tabs.contains(&p) {
                self.close_tab(&p);
            }
            self.recent.retain(|x| x != &p);
            any = true;
        }
        // Images: written when the file here is still what the sync saw, or else as a copy.
        let file_hash = |p: &std::path::Path| std::fs::read(p).ok().map(|b| super::sign::sha256_hex(&b));
        let had_images = !out.image_pulls.is_empty() || !out.image_removes.is_empty();
        for (path, bytes, seen, device) in out.image_pulls {
            let cur = file_hash(&root.join(&path));
            let rel = if cur.is_some() && cur != seen {
                let taken: std::collections::BTreeSet<String> = crate::images::list(&root).into_iter().collect();
                let c = super::conflict_path(&path, &device, &taken);
                conflicts.push(c.clone());
                c
            } else {
                path
            };
            self.writer.send(Op::WriteBytes { root: root.clone(), rel, bytes });
        }
        for (path, seen) in out.image_removes {
            if file_hash(&root.join(&path)).as_deref() == Some(seen.as_str()) {
                self.writer.send(Op::Delete { root: root.clone(), rel: path });
            }
        }
        if had_images {
            self.images.forget_index();
        }
        for f in out.mkdirs {
            if let Some(v) = &mut self.vault
                && !v.folders.contains(&f)
            {
                v.folders.push(f.clone());
                v.folders.sort();
                self.writer.send(Op::Mkdir { root: root.clone(), rel: f });
                any = true;
            }
        }
        for f in out.rmdirs {
            // A note that came in or stayed here keeps its folder. The next sync puts it back.
            let known = self.vault.as_ref().is_some_and(|v| v.folders.contains(&f));
            if known && self.notes_in(&f).is_empty() {
                self.remove_folder(&f);
                any = true;
            }
        }
        // Pins: what the sync added or removed. A pin changed here while it ran stays changed.
        if let (Some(after), Some(sent)) = (out.pins.take(), self.sync.pins_sent.take()) {
            let n = self.pinned.clone();
            self.pinned.retain(|p| after.contains(p) || !sent.contains(p));
            for p in after.difference(&sent) {
                if !self.pinned.contains(p) {
                    self.pinned.push(p.clone());
                }
            }
            if self.pinned != n {
                self.persist_later();
                any = true;
            }
        }
        if let Some((path, bytes)) = base {
            self.writer.send(Op::SaveSyncBase { path, bytes, failures_before });
        }
        if !conflicts.is_empty() {
            let joined = conflicts.join(", ");
            self.notice = Some(match self.lang() {
                crate::i18n::Lang::En => format!(
                    "{} changed on two devices. Mark kept both versions: {joined}.",
                    if conflicts.len() == 1 { "A note" } else { "Some notes" },
                ),
                crate::i18n::Lang::It => format!(
                    "{} su due dispositivi. Mark ha conservato entrambe le versioni: {joined}.",
                    if conflicts.len() == 1 { "Una nota è stata modificata" } else { "Alcune note sono state modificate" },
                ),
            });
            // The copies go up on the next sync.
            self.sync_auto(1.0);
        }
        if any {
            self.rebuild_names_pub();
        }
    }

    /// The status bar's sync label, or None when sync is off.
    pub fn sync_label(&self) -> Option<(String, bool, bool)> {
        let sy = &self.settings().sync;
        if sy.provider == "none" || !sy.connected {
            return None;
        }
        let lang = self.lang();
        if self.sync_held() {
            return Some((lang.t("ui.sync_off_for_this_folder").into(), false, false));
        }
        if self.sync.busy() {
            return Some((lang.t("ui.syncing").into(), true, false));
        }
        if let Some(e) = &self.sync.error {
            let _ = e;
            return Some((lang.t("ui.sync_failed").into(), false, true));
        }
        let lbl = match sy.last_sync {
            None => lang.t("ui.not_synced_yet").to_string(),
            Some(t) => match lang {
                crate::i18n::Lang::En => format!("synced {}", ago_lang(t, lang)),
                crate::i18n::Lang::It => format!("sincronizzato {}", ago_lang(t, lang)),
            },
        };
        Some((lbl, false, false))
    }
}
