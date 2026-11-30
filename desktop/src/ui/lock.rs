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

/// In place of a locked note's text: the password field and the Unlock button.
pub fn panel(v: V) -> El {
    let p = v.p;
    let l = v.lang();
    let err = v.s.unlock_error.clone();
    let mut c = col()
        .key("lock-panel")
        .w_full()
        .max_w(360.0)
        .mt(56.0)
        .gap(10.0)
        .child(icon(&LOCK, 28.0).color(p.mute).mb(6.0))
        .child(label(l.pick("This note is locked.", "Questa nota è bloccata."), sans(17.0, 600.0), p.ink))
        .child(label(l.pick("Enter the password to read and edit it.", "Inserisci la password per leggerla e modificarla."), sans(13.0, 400.0).lh(13.0 * 1.45), p.mute).wrap())
        .child(
            row()
                .w_full()
                .gap(8.0)
                .mt(8.0)
                .center_y()
                .child(el().grow(1.0).min_w(0.0).child(password(v, "unlock-pass", "Password", err.is_some(), |s, tx| s.unlock(tx))))
                .child(primary_button(p, "unlock", l.pick("Unlock", "Sblocca"), 32.0, 14.0, 13.0, |s, tx| s.unlock(tx))),
        );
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
    let title = l.pick("Lock this note", "Blocca questa nota");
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
        .label(title)
        .modal(true, |s: &mut App| s.lock_dialog = None)
        .child(
            col()
                .gap(6.0)
                // The same styles as a settings row, so the dialog matches the rest of the app.
                .child(label(title, sans(14.0, 500.0), p.ink))
                .child(
                    label(
                        l.pick(
                            "Mark encrypts the note with this password. If you forget it, nobody can open the note.",
                            "Mark cifra la nota con questa password. Se la dimentichi, nessuno potrà aprirla.",
                        ),
                        sans(12.5, 400.0).lh(12.5 * 1.45),
                        p.mute,
                    )
                    .wrap(),
                ),
        )
        .child(field("lock-pass", "Password", l.pick("At least 8 characters", "Almeno 8 caratteri")))
        .child(field("lock-repeat", l.pick("Repeat password", "Ripeti password"), l.pick("The same password again", "Inserisci di nuovo la password")));
    if let Some(e) = err {
        panel = panel.child(label(e, sans(12.5, 400.0), p.err).wrap());
    }
    panel = panel.child(
        row()
            .w_full()
            .gap(8.0)
            .mt(4.0)
            .child(el().grow(1.0))
            .child(outline_button(p, "lock-cancel", l.pick("Cancel", "Annulla"), 32.0, |s, _| s.lock_dialog = None))
            .child(primary_button(p, "lock-ok", l.pick("Lock", "Blocca"), 32.0, 14.0, 13.0, |s, tx| s.lock_note(tx))),
    );
    el().key("lock-layer").pin(Some(0.0), Some(0.0), Some(0.0), Some(0.0)).paint_order(60).fill(p.scrim_settings).center().child(panel)
}
