//! The first-run setup, in two steps: where the notes go (a new folder, or one that is there
//! already), then where their backup goes, or no backup, for a folder that something else
//! backs up already.

use rune::{Color, El, ScrollSpec, col, el, row, text, text_input};

use super::V;
use super::widgets::{MARK, MARK_ON_INK, dots, label, outline_button, primary_button};
use crate::app::{App, Setup, SyncStatus};
use crate::store::tilde;
use crate::sync::clouds;
use crate::theme::{mono, sans};

pub fn setup(v: V) -> El {
    let p = v.p;
    let s = v.s;
    let bar = row().key("setup-bar").h(42.0).w_full().pl(14.0).center_y().window_drag().child(dots(p)).child(el().grow(1.0)).child(el().w(v.trailing));
    let step = s.setup.unwrap_or(Setup::Folder);
    let inner_w = (v.vw - 48.0).min(560.0);
    let body = match step {
        Setup::Folder => folder_step(v),
        Setup::Backup => backup_step(v, inner_w),
    };
    let inner = col().key("setup-inner").w_full().max_w(560.0).gap(28.0).child(brand(v, step)).child(body);
    let content = col().key("setup-content").w_full().min_h((v.vh - 42.0).max(0.0)).pt(24.0).px(24.0).pb(72.0).center().child(inner);
    col()
        .key("setup")
        .grow(1.0)
        .min_h(0.0)
        .w_full()
        .fill(p.bg)
        .child(bar)
        .child(col().key("setup-scroll").grow(1.0).min_h(0.0).w_full().scroll(ScrollSpec { stick_bottom: false }).child(content))
}

/// The logo, the step and its question.
fn brand(v: V, step: Setup) -> El {
    let p = v.p;
    let l = v.lang();
    let lockup = row()
        .key("lockup")
        .gap(12.0)
        .center_y()
        .label("Mark")
        .child(rune::icon(if p.dark { &MARK_ON_INK } else { &MARK }, 34.0).a11y_hidden())
        .child(label("mark", sans(36.0, 600.0).lh(36.0).tracking(-0.045 * 36.0), p.ink).a11y_hidden());
    let (n, title, desc) = match step {
        Setup::Folder => ("1", l.t("setup.where_title"), l.t("setup.where_desc")),
        Setup::Backup => ("2", l.t("setup.backup_title"), l.t("setup.backup_desc")),
    };
    col()
        .key("brand")
        .gap(10.0)
        .child(lockup)
        .child(label(l.t("setup.step_of").replace("{n}", n), mono(11.5, 400.0), p.acc).pt(18.0))
        .child(text(title).font(sans(22.0, 600.0).lh(28.0)).color(p.ink).wrap().w_full().role("heading").level(1))
        .child(text(desc).font(sans(13.5, 400.0).lh(13.5 * 1.55)).color(p.ink2).wrap().w_full())
}

/// A card that runs `run` when pressed.
fn card(v: V, key: &str, title: &str, desc: &str, run: fn(&mut App, &mut rune::Tx)) -> El {
    let p = v.p;
    row()
        .key(key)
        .gap(16.0)
        .py(14.0)
        .px(16.0)
        .center_y()
        .border(1.0, p.line)
        .border_layout()
        .radius(10.0)
        .fill(p.bg)
        .hover_group()
        .role("button")
        .label(title)
        .on_press_tx(move |s: &mut App, tx| run(s, tx))
        .child(col().grow(1.0).shrink().min_w(0.0).gap(3.0).child(label(title, sans(14.5, 500.0), p.ink)).child(text(desc).font(sans(12.5, 400.0).lh(12.5 * 1.45)).color(p.mute).wrap().w_full()))
        .child(label("→", mono(15.0, 400.0), p.mute))
        .child(el().key("ring").pin(Some(0.0), Some(0.0), Some(0.0), Some(0.0)).radius(10.0).border(1.0, p.mark).fill(Color::TRANSPARENT).group_opacity(0.0, 1.0))
}

fn folder_step(v: V) -> El {
    let p = v.p;
    let s = v.s;
    let l = v.lang();
    let Some(edit) = &s.creating else {
        return col()
            .key("folder-choices")
            .gap(8.0)
            .child(card(v, "setup-create", l.t("ui.create_a_new_folder"), l.t("setup.create_desc"), |s, tx| {
                let mut e = rune::TextEdit::new(s.lang().t("setup.default_folder_name"));
                let n = e.text.len();
                e.set_selection(0, n);
                e.focused = true;
                s.creating = Some(e);
                tx.focus("new-vault", false);
            }))
            .child(card(v, "setup-open", l.t("ui.open_a_folder"), l.t("ui.use_any_folder_of_md_files_you_already_have"), |s, tx| s.open_folder_dialog(tx)))
            .child(
                row()
                    .key("setup-sample")
                    .pt(10.0)
                    .gap(6.0)
                    .center_y()
                    .hover_group()
                    .role("button")
                    .on_press_tx(|s: &mut App, tx| s.reset_sample(tx))
                    .child(label(l.t("setup.try_the_sample"), sans(12.5, 400.0), p.mute).group_color(p.acc)),
            );
    };
    // Where the new folder goes: the documents folder, iCloud Drive when it is here, or any.
    let docs = crate::store::documents_dir();
    let icloud = clouds::detect("icloud");
    let parent = s.new_parent.clone().unwrap_or_else(|| docs.clone());
    let place = |key: &str, title: String, on: bool, run: Box<dyn Fn(&mut App, &mut rune::Tx)>| {
        row()
            .key(key)
            .h(28.0)
            .px(10.0)
            .center()
            .radius(7.0)
            .border(1.0, if on { p.acc } else { p.line })
            .border_layout()
            .role("radio")
            .checked(on)
            .label(title.clone())
            .on_press_tx(move |s: &mut App, tx| run(s, tx))
            .child(label(title, mono(11.5, 400.0), if on { p.acc } else { p.ink2 }))
    };
    let mut places = row().key("places").w_full().flex_wrap().gap(6.0).child(place("in-docs", l.t("setup.documents").into(), parent == docs, Box::new(|s, _| s.new_parent = None)));
    if let Some(ic) = icloud.clone() {
        let on = parent == ic;
        places = places.child(place("in-icloud", "iCloud Drive".into(), on, Box::new(move |s, _| s.new_parent = Some(ic.clone()))));
    }
    let other = parent != docs && Some(&parent) != icloud.as_ref();
    places = places.child(place("in-other", l.t("setup.elsewhere").into(), other, Box::new(|s, tx| {
        let title = s.lang().t("setup.choose_where").into();
        let options = rune::FileDialogOptions { title, directory: Some(crate::store::documents_dir()), ..Default::default() };
        tx.open_folder(options, |s: &mut App, result, _| {
            if let Ok(Some(path)) = result {
                s.new_parent = Some(path);
            }
        });
    })));
    let path = tilde(&s.new_vault_path());
    col()
        .key("creating")
        .gap(12.0)
        .padding(16.0)
        .border(1.0, p.line)
        .border_layout()
        .radius(10.0)
        .child(label(l.t("ui.folder_name"), mono(11.0, 400.0), p.mute))
        .child(
            row().key("new-vault-box").h(38.0).px(12.0).center_y().border(1.0, p.line).border_layout().radius(8.0).fill(p.bg).child(
                text_input(edit, sans(14.0, 400.0))
                    .key("new-vault")
                    .single_line()
                    .grow(1.0)
                    .color(p.ink)
                    .placeholder(l.t("ui.my_notes"), crate::theme::hex("#9a9184"))
                    .caret(p.ink, p.sel)
                    .label(l.t("ui.folder_name"))
                    .on_edit(|s: &mut App| s.creating.get_or_insert_with(|| rune::TextEdit::new("")))
                    .on_submit(|s: &mut App, tx| s.create_vault(tx)),
            ),
        )
        .child(label(l.t("setup.inside"), mono(11.0, 400.0), p.mute).pt(4.0))
        .child(places)
        .child(text(path).font(mono(11.5, 400.0)).color(p.mute).wrap().wrap_anywhere().w_full())
        .child(
            row()
                .key("create-buttons")
                .gap(8.0)
                .justify_end()
                .child(outline_button(p, "cancel", l.t("ui.back"), 32.0, |s, _| s.creating = None).px(14.0))
                .child(primary_button(p, "create-go", l.t("ui.create"), 32.0, 16.0, 13.0, |s, tx| s.create_vault(tx))),
        )
}

fn backup_step(v: V, w: f32) -> El {
    let p = v.p;
    let s = v.s;
    let l = v.lang();
    let folder = s.vault.as_ref().map_or(String::new(), |x| tilde(&x.path));
    let mut c = col().key("backup-step").w_full().gap(16.0).child(
        row()
            .key("chosen")
            .w_full()
            .gap(8.0)
            .center_y()
            .child(label(l.t("setup.notes_in"), mono(11.0, 400.0), p.mute))
            .child(text(folder).font(mono(11.5, 400.0)).color(p.ink2).truncate().grow(1.0).shrink().min_w(0.0)),
    );
    if let Some(cloud) = s.vault.as_ref().and_then(|x| clouds::cloud_holding(&x.path)) {
        c = c.child(text(l.t("backup.this_folder_is_already_in").replace("{place}", cloud)).font(sans(13.0, 400.0).lh(19.0)).color(p.ink).wrap().w_full().py(10.0).px(12.0).radius(8.0).fill(p.soft));
    }
    c = c.child(super::settings_sync::provider_picker(v, w));
    let none = s.settings().sync.provider == "none";
    let working = s.sync.testing() || s.sync.signing_in();
    let (msg, color) = super::settings_sync::status_line(v);
    if !none && !matches!(s.sync_status, SyncStatus::Idle) {
        c = c.child(text(msg).font(sans(12.5, 400.0).lh(12.5 * 1.45)).color(color).wrap().w_full());
    }
    let go = if none {
        primary_button(p, "setup-done", l.t("setup.start_writing"), 34.0, 16.0, 13.5, |s, tx| s.finish_setup(tx))
    } else {
        primary_button(p, "setup-connect", if working { l.t("ui.working") } else { l.t("setup.connect_and_start") }, 34.0, 16.0, 13.5, |s, tx| {
            if s.settings().sync.connected {
                s.finish_setup(tx);
            } else if !s.sync.testing() && !s.sync.signing_in() {
                super::settings_sync::test_sync(s, tx);
            }
        })
    };
    let mut buttons = row().key("setup-buttons").w_full().gap(8.0).pt(8.0).center_y().child(outline_button(p, "setup-back", l.t("ui.back"), 34.0, |s, _| {
        if s.sync.signing_in() {
            s.cancel_sign_in();
        }
        s.setup = Some(Setup::Folder);
        s.creating = None;
    }).px(14.0));
    buttons = buttons.child(el().grow(1.0));
    if !none {
        buttons = buttons.child(
            row()
                .key("setup-skip")
                .h(34.0)
                .px(12.0)
                .center()
                .radius(8.0)
                .hover(p.hover)
                .role("button")
                .on_press_tx(|s: &mut App, tx| {
                    super::settings_sync::choose_provider(s, "none");
                    s.finish_setup(tx);
                })
                .child(label(l.t("setup.skip"), sans(13.0, 400.0), p.ink2)),
        );
    }
    c.child(buttons.child(go)).child(label(l.t("setup.change_later"), sans(12.0, 400.0), p.mute))
}
