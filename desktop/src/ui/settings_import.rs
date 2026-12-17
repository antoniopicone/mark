//! Settings: Import notes (currently Apple Notes on macOS).

use rune::{El, col};

use super::V;
#[cfg(target_os = "macos")]
use crate::app::App;

#[cfg(target_os = "macos")]
use rune::{TextEdit, row, text, text_input};
#[cfg(target_os = "macos")]
use super::settings::{block, desc_text, row_};
#[cfg(target_os = "macos")]
use super::widgets::{label, primary_button, switch};
#[cfg(target_os = "macos")]
use crate::import_notes::{IMPORT_FOLDER, ImportStatus};
#[cfg(target_os = "macos")]
use crate::theme::{self, mono, sans};

/// Password input for optionally sealing imported password-protected Apple Notes in Mark.
#[cfg(target_os = "macos")]
fn password_field(v: V) -> El {
    let p = v.p;
    let l = v.lang();
    let edit = v.s.fields.get("import-lock-pass").cloned().unwrap_or_else(|| TextEdit::new("")).secure();
    row()
        .key("box-import-lock-pass")
        .w_full()
        .max_w(320.0)
        .h(32.0)
        .center_y()
        .radius(7.0)
        .fill(p.bg)
        .border(1.0, p.line)
        .border_layout()
        .clip_rounded(7.0)
        .child(
            text_input(&edit, mono(12.5, 400.0))
                .key("import-lock-pass")
                .single_line()
                .grow(1.0)
                .min_w(0.0)
                .px(10.0)
                .color(p.ink)
                .placeholder(l.t("import.lock_password_placeholder"), theme::hex("#9a9184"))
                .caret(p.ink, p.sel)
                .label(l.t("import.lock_password_label"))
                .on_edit(|s: &mut App| s.field("import-lock-pass", String::new))
                .on_submit(|s: &mut App, _| s.start_apple_notes_import()),
        )
}

pub fn import(v: V) -> El {
    #[cfg(not(target_os = "macos"))]
    {
        let c = col().key("import-set").w_full();
        return c.child(super::settings::block(v, "apple-notes", v.lang().t("import.apple_notes_title"), Some(v.lang().t("import.macos_only"))));
    }

    #[cfg(target_os = "macos")]
    {
        let p = v.p;
        let s = v.s;
        let l = v.lang();
        let busy = s.import.busy();
        let desc = l.t("import.apple_notes_desc").replace("{folder}", IMPORT_FOLDER);
        let mut c = col().key("import-set").w_full();
        let include_locked = s.import.include_locked;
        let folder_as_tag = s.import.folder_as_tag;

        let action_btn = if busy {
            row()
                .key("import-busy")
                .h(32.0)
                .px(14.0)
                .center()
                .radius(7.0)
                .fill(p.soft)
                .child(label(l.t("import.importing"), sans(13.0, 500.0), p.mute))
        } else {
            primary_button(p, "import-apple-notes", l.t("import.apple_notes_button"), 32.0, 14.0, 13.0, |s, _| {
                s.start_apple_notes_import();
            })
        };

        let mut head = block(v, "apple-notes", l.t("import.apple_notes_title"), Some(&desc)).child(
            row()
                .key("import-action-row")
                .w_full()
                .gap(12.0)
                .center_y()
                .child(action_btn),
        );

        match &s.import.status {
            ImportStatus::Idle => {}
            ImportStatus::Running => {
                head = head.child(text(l.t("import.reading_notes")).font(sans(12.5, 400.0)).color(p.mute).wrap().mt(10.0));
            }
            ImportStatus::Done(msg) => {
                head = head.child(text(msg.clone()).font(sans(12.5, 400.0).lh(12.5 * 1.45)).color(p.ink2).wrap().mt(10.0));
            }
            ImportStatus::Error(err) => {
                head = head.child(text(err.clone()).font(sans(12.5, 400.0).lh(12.5 * 1.45)).color(p.err).wrap().mt(10.0));
            }
        }

        c = c
            .child(head)
            .child(row_(
                v,
                "import-folder-tags",
                l.t("import.folder_as_tag"),
                Some(l.t("import.folder_as_tag_desc")),
                switch(p, "import-folder-tags-switch", folder_as_tag, l.t("import.folder_as_tag"), |s, _| {
                    s.import.folder_as_tag = !s.import.folder_as_tag;
                }),
            ))
            .child(row_(
                v,
                "import-locked",
                l.t("import.include_locked"),
                Some(l.t("import.include_locked_desc")),
                switch(p, "import-locked-switch", include_locked, l.t("import.include_locked"), |s, _| {
                    s.import.include_locked = !s.import.include_locked;
                }),
            ));

        if include_locked {
            c = c.child(
                block(v, "import-lock-pass-block", l.t("import.lock_password_label"), Some(l.t("import.lock_password_desc")))
                    .child(password_field(v))
                    .child(desc_text(v, l.t("import.locked_hint")).mt(8.0)),
            );
        }

        c
    }
}
