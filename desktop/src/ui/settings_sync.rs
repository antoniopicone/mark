//! Settings: Sync & backup, and the backup step of the first-run setup (`setup.rs`). The
//! places are the ones try-ubuntu's Cloud Backup offers (`sync/clouds.rs`). "Test connection"
//! checks the place; once it passes, notes sync on save, every 5 minutes or by hand.


use rune::{Color, El, TextEdit, col, row, text, text_input};

use super::V;
use super::settings::{block, body_width, desc_text, row_};
use super::widgets::{label, outline_button, primary_button, seg, settings_seg, switch};
use crate::app::{App, SyncStatus};
use crate::sync::clouds::{self, PROVIDERS, Via};
use crate::theme::{self, mono, sans};

/// A value of the current provider's settings.
fn cfg(s: &App, key: &str) -> String {
    if key == "prefix" {
        return s.remote_folder();
    }
    let sy = &s.settings().sync;
    sy.cfg.get(&sy.provider).and_then(|c| c.get(key)).cloned().unwrap_or_default()
}

/// The text field's key. The remote folder belongs to the open notes folder, so its field does too.
fn field_key(s: &App, key: &str) -> String {
    match (key, &s.vault) {
        ("prefix", Some(v)) => format!("sync:prefix:{}", v.path.display()),
        _ => format!("sync:{}:{key}", s.settings().sync.provider),
    }
}

pub fn set_cfg(s: &mut App, key: &str, v: String) {
    let pid = s.settings().sync.provider.clone();
    if key == "prefix" {
        if let Some(path) = s.vault.as_ref().map(|v| v.path.to_string_lossy().into_owned()) {
            s.settings_mut().sync.folders.insert(path, v);
        }
    } else {
        s.settings_mut().sync.cfg.entry(pid).or_default().insert(key.to_string(), v);
    }
    s.sync_changed();
    s.sync_status = match std::mem::replace(&mut s.sync_status, SyncStatus::Idle) {
        SyncStatus::Error { msg, missing } => SyncStatus::Error { msg, missing: missing.into_iter().filter(|m| m != key).collect() },
        _ => SyncStatus::Idle,
    };
}

/// Picks the place, and forgets the outcome of the last test.
pub fn choose_provider(s: &mut App, id: &str) {
    if s.settings().sync.provider != id {
        if s.sync.signing_in() {
            s.cancel_sign_in();
        }
        s.settings_mut().sync.provider = id.into();
        s.sync_changed();
        s.sync_status = SyncStatus::Idle;
    }
}

/// Checks the form, then reaches the place.
pub fn test_sync(s: &mut App, tx: &mut rune::Tx) {
    let l = s.lang();
    let pid = s.settings().sync.provider.clone();
    let need: &[&str] = match pid.as_str() {
        "nextcloud" => &["server"],
        "sftp" => &["host"],
        _ => &[],
    };
    let missing: Vec<String> = need.iter().filter(|k| cfg(s, k).trim().is_empty()).map(|k| k.to_string()).collect();
    if !missing.is_empty() {
        s.sync_status = SyncStatus::Error { msg: l.t("backup.fill_in_the_fields_in_red").into(), missing };
        return;
    }
    if pid == "nextcloud" && cfg(s, "appPassword").is_empty() {
        s.nextcloud_sign_in();
        return;
    }
    if pid == "gdrive" && cfg(s, "refreshToken").is_empty() {
        s.google_sign_in(tx);
        return;
    }
    if s.settings().sync.encrypt && s.settings().sync.pass.chars().count() < 12 {
        s.sync_status = SyncStatus::Error { msg: l.t("ui.the_passphrase_needs_at_least_12_characters").into(), missing: Vec::new() };
        return;
    }
    s.start_test();
}

/// Asks for the folder a backup writes into, in place of the one Mark found.
fn choose_folder(s: &mut App, tx: &mut rune::Tx) {
    let title = s.lang().t("backup.choose_the_backup_folder").into();
    let start = crate::sync::Remote::folder_of(s).unwrap_or_else(crate::store::home_dir);
    let options = rune::FileDialogOptions { title, directory: Some(start), ..Default::default() };
    tx.open_folder(options, |s: &mut App, result, _| {
        if let Ok(Some(path)) = result {
            set_cfg(s, "root", path.to_string_lossy().into_owned());
        }
    });
}

/// What a provider's card says under its name.
fn card_note(v: V, id: &str) -> (String, bool) {
    let l = v.lang();
    match clouds::provider(id).via {
        Via::None => (l.t("backup.already_backed_up").into(), false),
        Via::WebDav | Via::Google => (l.t("backup.sign_in_in_the_browser").into(), false),
        Via::Sftp => (l.t("backup.ssh_key").into(), false),
        Via::Folder if id == "samba" => (l.t("backup.network_share").into(), false),
        Via::Folder => match clouds::detect(id) {
            Some(_) => (l.t("backup.found_on_this_computer").into(), true),
            None => (l.t("backup.not_installed").into(), false),
        },
    }
}

/// The places as cards, and the form of the one picked.
pub fn provider_picker(v: V, w: f32) -> El {
    let p = v.p;
    let s = v.s;
    let l = v.lang();
    let pid = s.settings().sync.provider.clone();
    let cols = (((w + 8.0) / 158.0).floor() as usize).clamp(1, 4);
    let card_w = (w - 8.0 * (cols as f32 - 1.0)) / cols as f32;
    let mut grid = col().key("providers").w_full().gap(8.0);
    let mut line = row().key("prow-0").w_full().gap(8.0);
    for (i, pv) in PROVIDERS.iter().enumerate() {
        if i > 0 && i % cols == 0 {
            grid = grid.child(line);
            line = row().key(format!("prow-{}", i / cols)).w_full().gap(8.0);
        }
        let on = pv.id == pid;
        let id = pv.id;
        let name = if id == "none" { l.t("backup.no_backup") } else { pv.name };
        let (note, found) = card_note(v, id);
        let mut card = col()
            .key(format!("pv-{id}"))
            .w(card_w)
            .gap(3.0)
            .py(10.0)
            .px(12.0)
            .radius(9.0)
            .fill(p.bg)
            .border(1.0, if on { p.acc } else { p.line })
            .border_layout()
            .role("radio")
            .checked(on)
            .label(name)
            .on_press(move |s: &mut App| choose_provider(s, id))
            .child(text(name).font(sans(13.0, 500.0)).color(p.ink).truncate().max_w(card_w - 26.0))
            .child(text(note).font(mono(10.5, 400.0)).color(if on || found { p.acc } else { p.mute }).truncate().max_w(card_w - 26.0));
        if on {
            card = card.box_shadow(rune::Shadow { x: 0.0, y: 0.0, blur: 0.0, spread: 1.0, color: p.acc, inset: false });
        }
        line = line.child(card);
    }
    grid = grid.child(line);
    let mut c = col().key("picker").w_full().gap(16.0).child(grid);
    if let Some(form) = provider_form(v, w) {
        c = c.child(form);
    }
    c
}

/// A labelled field: a text box, or anything else.
fn field(v: V, key: &str, title: &str, hint: &str, control: El) -> El {
    let p = v.p;
    let head = row()
        .key("head")
        .w_full()
        .gap(8.0)
        .justify_between()
        .child(label(title, sans(12.5, 500.0), p.ink2))
        .child(text(hint).font(sans(11.5, 400.0)).color(p.mute).truncate().shrink().min_w(0.0).mt(super::baseline_shift(sans(12.5, 500.0), sans(11.5, 400.0))));
    col().key(format!("f-{key}")).gap(6.0).min_w(0.0).child(head).child(control)
}

/// A text field of the current provider's settings.
fn input(v: V, key: &'static str, title: &str, hint: &str, ph: &'static str, secret: bool) -> El {
    let s = v.s;
    let bad = matches!(&s.sync_status, SyncStatus::Error { missing, .. } if missing.iter().any(|m| m == key));
    let fk = field_key(s, key);
    field(v, key, title, hint, text_box(v, &fk, cfg(s, key), ph, secret, bad, f32::INFINITY, move |s, t| set_cfg(s, key, t)))
}

/// The form of the picked place. None for "No backup".
fn provider_form(v: V, w: f32) -> Option<El> {
    let p = v.p;
    let s = v.s;
    let l = v.lang();
    let pid = s.settings().sync.provider.clone();
    let pv = clouds::provider(&pid);
    let half = (w - 12.0) / 2.0;
    let pair = |a: El, b: El| row().w_full().gap(12.0).child(a.w(half)).child(b.w(half));
    let vault = s.vault.as_ref().map_or(String::new(), |x| x.name.clone());
    let place = if pid == "none" { String::new() } else { pv.name.to_string() };
    let prefix = || input(v, "prefix", l.t("backup.remote_folder"), &l.t("backup.inside_place").replace("{place}", &place), "Mark/Notes/", false).w_full();
    let mut form = col().key("provider-form").w_full().gap(14.0);
    match pv.via {
        Via::None => {
            let held = s.vault.as_ref().and_then(|x| clouds::cloud_holding(&x.path));
            let msg = match held {
                Some(cloud) => l.t("backup.this_folder_is_already_in").replace("{place}", cloud),
                None => l.t("backup.no_backup_desc").to_string(),
            };
            return Some(text(msg).font(sans(12.5, 400.0).lh(12.5 * 1.5)).color(p.mute).wrap().w_full().key("none-note"));
        }
        Via::Folder => {
            if pid == "samba" {
                let addr = input(v, "address", l.t("backup.share"), "", "smb://nas.local/Backups", false).grow(1.0).min_w(0.0);
                let connect = outline_button(p, "samba-mount", l.t("backup.connect"), 32.0, |s, _| {
                    let a = cfg(s, "address");
                    if let Err(msg) = clouds::mount_samba(&a) {
                        s.sync_status = SyncStatus::Error { msg, missing: vec!["address".into()] };
                    }
                })
                .px(14.0);
                form = form.child(row().w_full().gap(10.0).items_end().child(addr).child(connect));
            }
            let chosen = !cfg(s, "root").is_empty();
            let found = crate::sync::Remote::folder_of(s);
            let shown = match &found {
                Some(f) if f.is_dir() => crate::store::tilde(f),
                Some(f) => format!("{} — {}", crate::store::tilde(f), l.t("backup.not_there_yet")),
                None => l.t("backup.not_found_on_this_computer").to_string(),
            };
            let mut where_ = row()
                .key("location")
                .w_full()
                .gap(8.0)
                .center_y()
                .child(text(shown).font(mono(12.0, 400.0)).color(p.ink2).wrap().wrap_anywhere().grow(1.0).shrink().min_w(0.0).py(7.0).px(10.0).radius(7.0).fill(p.code))
                .child(outline_button(p, "choose-folder", l.t("backup.choose"), 32.0, choose_folder).px(12.0));
            if chosen && pid != "samba" {
                where_ = where_.child(outline_button(p, "auto-folder", l.t("backup.find_it"), 32.0, |s, _| set_cfg(s, "root", String::new())).px(12.0));
            }
            form = form.child(field(v, "root", l.t("backup.folder"), "", where_));
            if found.as_ref().is_none_or(|f| !f.is_dir()) && pid != "samba" {
                form = form.child(desc_text(v, &l.t("backup.install_the_app").replace("{place}", pv.name)));
            }
            form = form.child(prefix());
        }
        Via::WebDav => {
            form = form.child(input(v, "server", l.t("backup.server"), "", "cloud.example.com", false).w_full());
            let user = cfg(s, "user");
            let signed = !user.is_empty() && !cfg(s, "appPassword").is_empty();
            let mut r = row().key("nc-account").w_full().gap(10.0).center_y();
            if s.sync.signing_in() {
                r = r.child(outline_button(p, "nc-cancel", l.t("ui.cancel"), 32.0, |s, _| s.cancel_sign_in()).px(14.0));
            } else if signed {
                r = r
                    .child(text(l.t("backup.signed_in_as").replace("{user}", &user)).font(sans(12.5, 400.0)).color(p.ink2).grow(1.0).shrink().min_w(0.0).truncate())
                    .child(outline_button(p, "nc-out", l.t("backup.sign_out"), 32.0, |s, _| s.nextcloud_sign_out()).px(14.0));
            } else {
                r = r.child(primary_button(p, "nc-in", l.t("backup.sign_in_with_the_browser"), 32.0, 14.0, 13.0, |s, _| s.nextcloud_sign_in()));
            }
            form = form.child(r).child(prefix());
        }
        Via::Google => {
            let account = cfg(s, "account");
            let signed = !cfg(s, "refreshToken").is_empty();
            let mut r = row().key("g-account").w_full().gap(10.0).center_y();
            if s.sync.signing_in() {
                r = r.child(outline_button(p, "g-cancel", l.t("ui.cancel"), 32.0, |s, _| s.cancel_sign_in()).px(14.0));
            } else if signed {
                let who = if account.is_empty() { l.t("backup.signed_in").to_string() } else { l.t("backup.signed_in_as").replace("{user}", &account) };
                r = r
                    .child(text(who).font(sans(12.5, 400.0)).color(p.ink2).grow(1.0).shrink().min_w(0.0).truncate())
                    .child(outline_button(p, "g-out", l.t("backup.sign_out"), 32.0, |s, _| s.google_sign_out()).px(14.0));
            } else {
                r = r.child(primary_button(p, "g-in", l.t("backup.sign_in_with_google"), 32.0, 14.0, 13.0, |s, tx| s.google_sign_in(tx)));
            }
            // A build without its own OAuth client asks for one.
            if crate::sync::google::Client::built_in().is_none() {
                form = form
                    .child(desc_text(v, l.t("backup.google_client_desc")))
                    .child(input(v, "clientId", l.t("backup.client_id"), "", "….apps.googleusercontent.com", false).w_full())
                    .child(input(v, "clientSecret", l.t("backup.client_secret"), "", "GOCSPX-…", true).w_full());
            }
            form = form.child(r).child(prefix()).child(desc_text(v, l.t("backup.google_scope_desc")));
        }
        Via::Sftp => {
            form = form
                .child(input(v, "host", l.t("backup.host"), "", "server.example.com", false).w_full())
                .child(pair(input(v, "user", l.t("backup.user"), "", "anna", false), input(v, "port", l.t("backup.port"), "", "22", false)))
                .child(input(v, "keyFile", l.t("backup.key_file"), l.t("backup.optional"), "~/.ssh/id_ed25519", false).w_full())
                .child(input(v, "dir", l.t("backup.server_folder"), l.t("backup.optional"), "backups/", false).w_full())
                .child(prefix())
                .child(desc_text(v, l.t("backup.sftp_desc")));
        }
    }
    let _ = vault;
    Some(form)
}

/// The test's outcome, or the state of the connection.
pub fn status_line(v: V) -> (String, Color) {
    let p = v.p;
    let s = v.s;
    let l = v.lang();
    let sy = &s.settings().sync;
    let (msg, color) = match &s.sync_status {
        SyncStatus::Idle if sy.connected && s.sync.error.is_some() => {
            let err = s.sync.error.clone().unwrap_or_default();
            let text = match l {
                crate::i18n::Lang::En => format!("The last sync failed. {err}"),
                crate::i18n::Lang::It => format!("L'ultima sincronizzazione non è riuscita. {err}"),
            };
            (text, p.err)
        }
        SyncStatus::Idle if sy.connected => (
            match sy.last_sync {
                Some(t) => {
                    let ago = crate::sync::app::ago_lang(t, l);
                    match l {
                        crate::i18n::Lang::En => format!("Connected. Last synced {ago}."),
                        crate::i18n::Lang::It => format!("Connesso. Ultima sincronizzazione {ago}."),
                    }
                }
                None => l.t("ui.connected_not_synced_yet").to_string(),
            },
            p.mute,
        ),
        SyncStatus::Idle => (l.t("ui.not_connected_yet").to_string(), p.mute),
        SyncStatus::Testing { msg } => (msg.clone(), p.mute),
        SyncStatus::Error { msg, .. } => (msg.clone(), p.err),
        SyncStatus::Ok { msg } => (msg.clone(), p.ink2),
    };
    if s.sync_held() && matches!(s.sync_status, SyncStatus::Idle | SyncStatus::Ok { .. }) {
        return (l.t("ui.sync_is_off_for_this_folder_because_mark_opened_it_to_show_a_file").to_string(), p.ink2);
    }
    (msg, color)
}

pub fn sync(v: V) -> El {
    let p = v.p;
    let s = v.s;
    let l = v.lang();
    let sy = &s.settings().sync;
    let pid = sy.provider.clone();
    let w = body_width(v);
    let mut c = col().key("sync-set").w_full().child(
        block(v, "backend", l.t("backup.where_the_backup_goes"), Some(l.t("backup.where_desc"))).child(provider_picker(v, w).mt(14.0)),
    );
    if pid == "none" {
        return c;
    }
    let when = |id: &'static str, lbl: &str| seg(lbl, sy.when == id, move |s, _| s.settings_mut().sync.when = id.into());
    c = c.child(row_(
        v,
        "when",
        l.t("ui.when_to_sync"),
        Some(l.t("ui.on_save_uploads_a_note_a_moment_after_you_stop_typing")),
        settings_seg(p, "when-seg", vec![when("save", l.t("ui.on_save")), when("interval", l.t("ui.every_5_min")), when("manual", l.t("ui.manually"))]),
    ));
    let enc = sy.encrypt;
    let enc_lbl = l.t("ui.encrypt_before_upload");
    c = c.child(row_(
        v,
        "encrypt",
        enc_lbl,
        Some(l.t("ui.notes_are_encrypted_on_this_computer_so_the_provider_only_stores_ciphertext")),
        switch(p, "enc-switch", enc, enc_lbl, |s, _| {
            let e = s.settings().sync.encrypt;
            s.settings_mut().sync.encrypt = !e;
            s.sync_changed();
        }),
    ));
    if enc {
        let pass = sy.pass.clone();
        c = c.child(
            col()
                .key("pass")
                .w_full()
                .gap(6.0)
                .pb(16.0)
                .child(label("Passphrase", sans(12.5, 500.0), p.ink2))
                .child(text_box(v, "pass", pass, l.t("ui.at_least_12_characters"), true, false, 320.0, |s, t| {
                    s.settings_mut().sync.pass = t;
                    s.sync_changed();
                }))
                .child(label(l.t("ui.if_you_lose_this_passphrase_the_remote_copy_can_t_be_recovered"), sans(12.0, 400.0), p.mute)),
        );
    }
    let (msg, color) = status_line(v);
    let held = s.sync_held();
    let working = s.sync.testing() || s.sync.busy() || s.sync.signing_in();
    c = c.child(
        row()
            .key("sync-actions")
            .w_full()
            .flex_wrap()
            .gap(10.0)
            .pt(16.0)
            .pb(4.0)
            .center_y()
            .border_sides([1.0, 0.0, 0.0, 0.0], p.line)
            .border_layout()
            .child(primary_button(p, "test", if working { l.t("ui.working") } else { l.t("ui.test_connection") }, 32.0, 14.0, 13.0, |s, tx| {
                if !s.sync.testing() && !s.sync.signing_in() {
                    test_sync(s, tx);
                }
            }))
            .children(if held {
                vec![outline_button(p, "sync-allow", l.t("ui.sync_this_folder"), 32.0, |s, _| s.allow_sync()).px(14.0)]
            } else if sy.connected && !working {
                vec![outline_button(p, "sync-now", l.t("ui.sync_now"), 32.0, |s, _| s.sync_now()).px(14.0)]
            } else {
                Vec::new()
            })
            .child(text(msg).font(sans(12.5, 400.0).lh(12.5 * 1.45)).color(color).wrap().grow(1.0).min_w(180.0)),
    );
    c.child(label(l.t("backup.keys_are_saved"), mono(11.0, 400.0).lh(16.5), p.mute).pt(14.0).wrap())
}

/// A 32-point single-line field with an optional show and hide button for secrets.
pub fn text_box(v: V, fk: &str, value: String, ph: &'static str, secret: bool, bad: bool, max_w: f32, set: impl Fn(&mut App, String) + 'static) -> El {
    let p = v.p;
    let s = v.s;
    let revealed = s.reveal.contains(fk);
    let mut edit = s.fields.get(fk).cloned().unwrap_or_else(|| TextEdit::new(value.clone()));
    if secret && !revealed {
        edit = edit.secure();
    }
    let fk_edit = fk.to_string();
    let fk_change = fk.to_string();
    let init = value.clone();
    let mut b = row()
        .key(format!("box-{fk}"))
        .w_full()
        .h(32.0)
        .center_y()
        .radius(7.0)
        .fill(p.bg)
        .border(1.0, if bad { p.err } else { p.line })
        .border_layout()
        .clip_rounded(7.0)
        .child(
            text_input(&edit, mono(12.5, 400.0))
                .key(fk.to_string())
                .single_line()
                .grow(1.0)
                .min_w(0.0)
                .px(10.0)
                .color(p.ink)
                .placeholder(ph, theme::hex("#9a9184"))
                .caret(p.ink, p.sel)
                .on_edit(move |s: &mut App| s.field(&fk_edit, || init.clone()))
                .on_input_change(move |s: &mut App, _| {
                    let t = s.fields.get(&fk_change).map(|e| e.text.clone()).unwrap_or_default();
                    set(s, t);
                }),
        );
    if max_w.is_finite() {
        b = b.max_w(max_w);
    }
    if secret {
        let rk = fk.to_string();
        b = b.child(
            row()
                .key("reveal")
                .h_full()
                .px(10.0)
                .center()
                .border_sides([0.0, 0.0, 0.0, 1.0], p.line)
                .border_layout()
                .hover_group()
                .role("button")
                .on_press(move |s: &mut App| {
                    if !s.reveal.remove(&rk) {
                        s.reveal.insert(rk.clone());
                    }
                    if let Some(e) = s.fields.get_mut(&rk) {
                        e.set_secure(!s.reveal.contains(&rk));
                    }
                })
                .child(label(if revealed { v.lang().t("ui.hide") } else { v.lang().t("ui.show") }, mono(11.0, 400.0), p.mute).group_color(p.ink)),
        );
    }
    b
}
