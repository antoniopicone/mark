//! Locked notes on screen: the panel that asks for the password, and the dialog that sets one.

use rune::{El, TextEdit, Tx, col, el, icon, row, text_input};

use super::V;
use super::widgets::{LOCK, label, outline_button, primary_button};
use crate::app::App;
use crate::theme::{self, mono, sans};

/// A password field kept in `App::fields`. Enter runs `submit`.
fn password(v: V, key: &'static str, ph: &'static str, bad: bool, submit: fn(&mut App, &mut Tx)) -> El {
    let p = v.p;
    let edit = v.s.fields.get(key).cloned().unwrap_or_else(|| TextEdit::new("")).secure();
    row()
        .key(format!("box-{key}"))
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
                .key(key)
                .single_line()
                .grow(1.0)
                .min_w(0.0)
                .px(10.0)
                .color(p.ink)
                .placeholder(ph, theme::hex("#9a9184"))
                .caret(p.ink, p.sel)
                .label(ph)
                .on_edit(move |s: &mut App| s.field(key, String::new))
                .on_submit(submit),
        )
}

/// In place of a locked note's text: the password field, optional Touch ID PQ unlock, and Unlock button.
pub fn panel(v: V) -> El {
    let p = v.p;
    let l = v.lang();
    let err = v.s.unlock_error.clone();
    let lock_info = v
        .s
        .active
        .as_deref()
        .and_then(|a| v.s.files().get(a))
        .and_then(|t| crate::lock::inspect(t));
    let pq = lock_info.as_ref().is_some_and(|i| i.is_post_quantum);
    let has_vault_slot = cfg!(target_os = "macos") && lock_info.as_ref().is_some_and(|i| i.vault_key_id.is_some());
    let badge = if pq {
        l.t("ui.pq_badge")
    } else {
        l.t("ui.legacy_lock_badge")
    };
    let mut c = col()
        .key("lock-panel")
        .w_full()
        .max_w(380.0)
        .mt(56.0)
        .gap(10.0)
        .child(icon(&LOCK, 28.0).color(p.mute).mb(4.0))
        .child(label(l.t("ui.this_note_is_locked"), sans(17.0, 600.0), p.ink))
        .child(
            row()
                .key("lock-badge")
                .px(8.0)
                .py(3.0)
                .radius(6.0)
                .fill(p.soft)
                .child(label(badge, mono(11.0, 500.0), if pq { p.acc } else { p.mute })),
        )
        .child(label(l.t("ui.enter_the_password_to_read_and_edit_it"), sans(13.0, 400.0).lh(13.0 * 1.45), p.mute).wrap())
        .child(
            row()
                .w_full()
                .gap(8.0)
                .mt(6.0)
                .center_y()
                .child(el().grow(1.0).min_w(0.0).child(password(v, "unlock-pass", "Password", err.is_some(), |s, tx| s.unlock(tx))))
                .child(primary_button(p, "unlock", l.t("ui.unlock"), 32.0, 14.0, 13.0, |s, tx| s.unlock(tx))),
        );
    if has_vault_slot {
        let bio_lbl = if v.s.bio_unlock.is_some() {
            l.t("ui.authenticating")
        } else {
            l.t("ui.unlock_with_touch_id")
        };
        c = c.child(
            row()
                .key("bio-unlock-row")
                .mt(2.0)
                .child(outline_button(p, "unlock-bio", bio_lbl, 32.0, |s, _| s.unlock_with_biometrics())),
        );
    }
    if let Some(e) = err {
        c = c.child(label(e, sans(12.5, 400.0), p.err).wrap());
    }
    // The column of the note is wider than the panel; the panel sits at its left edge.
    row().key("lock-wrap").w_full().child(c)
}

/// The dialog that locks the active note with a new password.
pub fn dialog(v: V) -> El {
    let p = v.p;
    let l = v.lang();
    let err = v.s.lock_dialog.clone().filter(|e| !e.is_empty());
    let field = |key: &'static str, title: &str, ph: &'static str| {
        col().w_full().gap(6.0).child(label(title, sans(12.5, 500.0), p.ink2)).child(password(v, key, ph, err.is_some(), |s, tx| s.lock_note(tx)))
    };
    let count = v.s.lock_targets.len();
    let title = if count > 1 {
        match l {
            crate::i18n::Lang::It => format!("Proteggi {count} note"),
            crate::i18n::Lang::En => format!("Protect {count} notes"),
        }
    } else {
        l.t("ui.lock_this_note").to_string()
    };
    let mut panel = col()
        .key("lock-dialog")
        .w(400.0)
        .padding(24.0)
        .gap(16.0)
        .radius(12.0)
        .fill(p.bg)
        .box_shadow(theme::settings_shadows()[0])
        .box_shadow(theme::settings_shadows()[1])
        .role("dialog")
        .label(title.clone())
        .modal(true, |s: &mut App| {
            s.lock_dialog = None;
            s.lock_targets.clear();
        })
        .child(
            col()
                .gap(6.0)
                // The same styles as a settings row, so the dialog matches the rest of the app.
                .child(label(title, sans(14.0, 500.0), p.ink))
                .child(
                    row()
                        .key("pq-dialog-badge")
                        .px(8.0)
                        .py(3.0)
                        .radius(6.0)
                        .fill(p.soft)
                        .child(label(l.t("ui.pq_badge"), mono(10.5, 500.0), p.acc)),
                )
                .child(
                    label(
                        l.t("ui.mark_encrypts_the_note_with_this_password_if_you_forget_it_nobody_can_open_the_n"),
                        sans(12.5, 400.0).lh(12.5 * 1.45),
                        p.mute,
                    )
                    .wrap(),
                ),
        )
        .child(field("lock-pass", "Password", l.t("ui.at_least_8_characters")))
        .child(field("lock-repeat", l.t("ui.repeat_password"), l.t("ui.the_same_password_again")));
    if let Some(e) = err {
        panel = panel.child(label(e, sans(12.5, 400.0), p.err).wrap());
    }
    panel = panel.child(
        row()
            .w_full()
            .gap(8.0)
            .mt(4.0)
            .child(el().grow(1.0))
            .child(outline_button(p, "lock-cancel", l.t("ui.cancel"), 32.0, |s, _| {
                s.lock_dialog = None;
                s.lock_targets.clear();
            }))
            .child(primary_button(p, "lock-ok", l.t("ui.lock"), 32.0, 14.0, 13.0, |s, tx| s.lock_note(tx))),
    );
    el().key("lock-layer").pin(Some(0.0), Some(0.0), Some(0.0), Some(0.0)).paint_order(60).fill(p.scrim_settings).center().child(panel)
}

/// The dialog that removes protection from one or more locked notes (via password or Touch ID).
pub fn unprotect_dialog(v: V) -> El {
    let p = v.p;
    let l = v.lang();
    let err = v.s.unprotect_dialog.clone().filter(|e| !e.is_empty());
    let count = v.s.unprotect_targets.len();
    let has_vault_slot = cfg!(target_os = "macos")
        && v.s.unprotect_targets.iter().any(|path| {
            v.s.files()
                .get(path)
                .and_then(|t| crate::lock::inspect(t))
                .is_some_and(|i| i.vault_key_id.is_some())
        });
    let title = if count > 1 {
        match l {
            crate::i18n::Lang::It => format!("Rimuovi protezione da {count} note"),
            crate::i18n::Lang::En => format!("Remove protection from {count} notes"),
        }
    } else {
        l.t("ui.remove_protection").to_string()
    };
    let mut panel = col()
        .key("unprotect-dialog")
        .w(420.0)
        .padding(24.0)
        .gap(16.0)
        .radius(12.0)
        .fill(p.bg)
        .box_shadow(theme::settings_shadows()[0])
        .box_shadow(theme::settings_shadows()[1])
        .role("dialog")
        .label(title.clone())
        .modal(true, |s: &mut App| {
            s.unprotect_dialog = None;
            s.unprotect_targets.clear();
        })
        .child(
            col()
                .gap(6.0)
                .child(label(title, sans(14.0, 500.0), p.ink))
                .child(label(l.t("ui.remove_protection_desc"), sans(12.5, 400.0).lh(12.5 * 1.45), p.mute).wrap()),
        )
        .child(
            col()
                .w_full()
                .gap(6.0)
                .child(label("Password", sans(12.5, 500.0), p.ink2))
                .child(password(v, "unprotect-pass", "Password", err.is_some(), |s, tx| s.unprotect_notes_with_password(tx))),
        );
    if let Some(e) = err {
        panel = panel.child(label(e, sans(12.5, 400.0), p.err).wrap());
    }
    let mut actions = row().w_full().gap(8.0).mt(4.0).center_y();
    if has_vault_slot {
        let bio_lbl = if v.s.bio_unprotect.is_some() {
            l.t("ui.authenticating")
        } else {
            l.t("ui.remove_with_touch_id")
        };
        actions = actions.child(outline_button(p, "unprotect-bio", bio_lbl, 32.0, |s, _| s.unprotect_with_biometrics()));
    }
    actions = actions
        .child(el().grow(1.0))
        .child(outline_button(p, "unprotect-cancel", l.t("ui.cancel"), 32.0, |s, _| {
            s.unprotect_dialog = None;
            s.unprotect_targets.clear();
        }))
        .child(primary_button(p, "unprotect-ok", l.t("ui.remove_protection"), 32.0, 14.0, 12.5, |s, tx| {
            s.unprotect_notes_with_password(tx);
        }));
    panel = panel.child(actions);
    el().key("unprotect-layer")
        .pin(Some(0.0), Some(0.0), Some(0.0), Some(0.0))
        .paint_order(60)
        .fill(p.scrim_settings)
        .center()
        .child(panel)
}
