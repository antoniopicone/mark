//! The vault window's top band: window dots, sidebar toggle, tabs and view toggles.

use rune::{Color, El, Key, KeyEvent, PointerButton, TextEdit, Tx, el, icon, row, text, text_input};

use super::V;
use super::widgets::{CLOSE, CODE, EYE, FOCUS, PLUS, SIDEBAR_LEFT, SIDEBAR_RIGHT, dots, icon_button, label};
use crate::app::{App, Mode};
use crate::md;
use crate::theme::{mono, sans};

pub fn titlebar(v: V) -> El {
    if v.focus() { focus_bar(v) } else { bar(v) }
}

fn bar(v: V) -> El {
    let p = v.p;
    let s = v.s;
    let l = v.lang();
    let left_visible = v.left_visible();
    // The 38-point tabs sit on the bar's bottom edge, one point low, so their labels are centred
    // 24 points down, near the middle of the 42-point bar. The icons on both sides centre on the
    // same line.
    let mut left = row().key("left-zone").h(42.0).pt(6.5).pl(14.0).pr(8.0).gap(10.0).center_y();
    if left_visible {
        left = left.w(248.0);
    }
    left = left
        .child(dots(p))
        .child(el().grow(1.0))
        .child(icon_button(p, "toggle-left", &SIDEBAR_LEFT, 16.0, l.t("ui.toggle_sidebar")).on_press(|s: &mut App| s.toggle_left()));

    // With the sidebar open, the first tab's left border sits on the line where the content starts.
    let mut tabs = row().key("tabs").grow(1.0).min_w(0.0).h(42.0).items_end().gap(2.0).pl(if left_visible { 0.0 } else { 6.0 }).pr(4.0).clip_rounded(0.0).offset(0.0, 1.0);
    for p_ in s.tabs.iter().filter(|t| s.files().contains_key(*t)) {
        tabs = tabs.child(tab(v, p_));
    }
    tabs = tabs.child(icon_button(p, "new-tab", &PLUS, 12.0, l.t("ui.new_note")).mb(4.75).ml(2.0).on_press_tx(|s: &mut App, tx| s.new_note(None, tx)));

    let mut right = row().key("right-zone").h(42.0).pt(6.5).pl(6.0).pr(10.0).gap(6.0).center_y();
    if let Some(rel) = &s.update.available {
        right = right.child(update_button(v, &rel.version));
    }
    if v.has_doc() {
        // One button flips between source and preview. Its icon shows where it goes.
        let (glyph, help) = if s.mode == Mode::Source {
            (&EYE, format!("{} ({})", l.t("ui.show_preview"), crate::keys::k(&["Mod", "E"])))
        } else {
            (&CODE, format!("{} ({})", l.t("ui.show_source"), crate::keys::k(&["Mod", "E"])))
        };
        right = right.child(icon_button(p, "mode", glyph, 16.0, &help).role("switch").checked(s.mode == Mode::Preview).on_press_tx(|s: &mut App, tx| s.toggle_mode(tx)));
        let help = format!("{} ({})", l.t("ui.focus_mode"), crate::keys::k(&["Mod", "."]));
        right = right.child(icon_button(p, "focus", &FOCUS, 16.0, &help).on_press_tx(|s: &mut App, tx| s.toggle_focus(tx)));
    }
    right = right.child(icon_button(p, "toggle-right", &SIDEBAR_RIGHT, 16.0, l.t("ui.toggle_outline")).on_press(|s: &mut App| s.toggle_right()));

    row()
        .key("titlebar")
        .h(42.0)
        .w_full()
        .window_drag()
        .paint_order(3)
        .child(left)
        .child(tabs)
        .child(right)
        .child(el().w(v.trailing))
}

/// The Update button: a newer release is out. A press installs it and restarts Mark.
fn update_button(v: V, version: &str) -> El {
    let p = v.p;
    let l = v.lang();
    let busy = v.s.update.applying();
    let help = match l {
        crate::i18n::Lang::En => format!("Mark {version} is out. Select to update."),
        crate::i18n::Lang::It => format!("È disponibile Mark {version}. Seleziona per aggiornare."),
    };
    let mut b = row()
        .key("update")
        .h(24.0)
        .px(10.0)
        .mr(4.0)
        .center_y()
        .radius(12.0)
        .fill(p.button)
        .role("button")
        .label(help.clone())
        .help(help)
        .child(label(
            if busy { l.t("ui.updating") } else { l.t("ui.update") },
            sans(12.5, 500.0),
            p.on_acc,
        ));
    if !busy {
        b = b.hover(p.button_hover).on_press_tx(|s: &mut App, tx| s.start_update(tx));
    }
    b
}

fn tab(v: V, path: &str) -> El {
    let p = v.p;
    let on = v.s.active.as_deref() == Some(path);
    let renaming = on.then(|| v.s.renaming.as_ref()).flatten();
    let open_path = path.to_string();
    let close_path = path.to_string();
    let mid_path = path.to_string();
    let key = format!("tab:{path}");
    let tab_w = match renaming {
        Some(edit) => ((edit.text.chars().count() as f32 + 4.0) * 8.0 + 54.0).clamp(190.0, 320.0),
        None => 190.0,
    };
    let mut t = row()
        .key(key)
        .h(38.0)
        .w(tab_w)
        .shrink()
        .min_w(72.0)
        .pl(14.0)
        .pr(6.0)
        .gap(6.0)
        .center_y()
        .corners([9.0, 9.0, 0.0, 0.0])
        .fill(if on { p.bg } else { Color::TRANSPARENT })
        .hover_group()
        .role("tab")
        .label(md::base(path).to_string())
        .help(if on { v.lang().t("ui.rename_note").to_string() } else { path.to_string() })
        .pointer_buttons([PointerButton::Primary, PointerButton::Middle])
        .no_window_drag()
        .on_press_tx(move |s: &mut App, tx| {
            if tx.button() == PointerButton::Middle {
                s.close_tab(&open_path);
            } else if s.active.as_deref() != Some(open_path.as_str()) {
                s.open_file(&open_path, None, tx);
            }
        });
    // Every tab has a 1 px border that takes room, transparent unless active, as in CSS.
    t = t.border_sides([1.0, 1.0, 0.0, 1.0], if on { p.line } else { Color::TRANSPARENT }).border_layout();
    let name_style = sans(13.0, 400.0);
    let name = if let Some(edit) = renaming {
        row()
            .key("rename-row")
            .grow(1.0)
            .shrink()
            .min_w(0.0)
            .center_y()
            .child(
                el().key("rename-box").grow(1.0).shrink().min_w(0.0).px(5.0).py(2.0).mx(-5.0).radius(5.0).fill(p.soft).child(
                    text_input(edit, name_style)
                        .key("rename")
                        .single_line()
                        .w_full()
                        .color(p.ink)
                        .caret(p.ink, p.sel)
                        .on_edit(|s: &mut App| s.renaming.get_or_insert_with(|| TextEdit::new("")))
                        .on_submit(|s: &mut App, tx| s.commit_rename(tx))
                        .on_input_key(|s: &mut App, ev: &KeyEvent, tx: &mut Tx| {
                            if ev.key == Key::Escape {
                                s.cancel_rename(tx);
                                return true;
                            }
                            false
                        })
                        .on_window_focus(|_s: &mut App, _f, _tx| {}),
                ),
            )
            .child(label(".md", name_style, p.mark).ml(5.0))
    } else if on {
        row()
            .key("tab-rename")
            .grow(1.0)
            .shrink()
            .min_w(0.0)
            .center_y()
            .px(5.0)
            .py(2.0)
            .mx(-5.0)
            .radius(5.0)
            .cursor(rune::Cursor::Text)
            .role("button")
            .label(v.lang().t("ui.rename_note"))
            .pointer_buttons([PointerButton::Primary, PointerButton::Middle])
            .on_press_tx(move |s: &mut App, tx| {
                if tx.button() == PointerButton::Middle {
                    s.close_tab(&mid_path);
                } else {
                    s.start_rename(tx);
                }
            })
            .child(
                el().key("tab-rename-bg")
                    .pin(Some(0.0), Some(0.0), Some(0.0), Some(0.0))
                    .radius(5.0)
                    .fill(p.hover)
                    .group_opacity(0.0, 1.0),
            )
            .child(text(md::base(path)).font(name_style).color(p.ink).truncate().shrink().min_w(0.0))
            .child(label(".md", name_style, p.mark).group_opacity(0.0, 1.0))
    } else {
        text(md::base(path)).font(name_style).color(p.mute).group_color(p.ink).truncate().grow(1.0).shrink().min_w(0.0)
    };
    let close_lbl = v.lang().t("ui.close");
    let close = row()
        .key("x")
        .size(20.0, 20.0)
        .center()
        .radius(5.0)
        .hover(p.hover)
        .hover_group()
        .label(close_lbl)
        .help(close_lbl)
        .on_press(move |s: &mut App| s.close_tab(&close_path))
        .child(icon(&CLOSE, 8.0).color(p.mute).group_opacity(if on { 1.0 } else { 0.55 }, 1.0));
    t.child(name).child(close)
}

fn focus_bar(v: V) -> El {
    let p = v.p;
    let inner = row()
        .key("focus-inner")
        .h(42.0)
        .w_full()
        .pl(14.0)
        .gap(8.0)
        .center_y()
        .fill(p.bg)
        .group_opacity(0.0, 1.0)
        .child(dots(p))
        .child(el().grow(1.0))
        .child(
            row()
                .key("leave-focus")
                .h(26.0)
                .px(10.0)
                .mr(10.0)
                .center()
                .radius(6.0)
                .hover(p.hover)
                .hover_group()
                .role("button")
                .on_press_tx(|s: &mut App, tx| s.toggle_focus(tx))
                .child(label(v.lang().t("ui.leave_focus_esc"), mono(11.5, 400.0), p.mute).group_color(p.ink)),
        )
        .child(el().w(v.trailing));
    el().key("titlebar").h(42.0).w_full().window_drag().hover_group().hover_motion(rune::Spring::new(0.25, 0.0), rune::Spring::new(0.25, 0.0)).child(inner)
}
