//! The left sidebar: the search field, the files, and the tags that filter them.

use std::collections::BTreeMap;

use rune::{Color, El, ScrollSpec, Span, col, el, icon, rich, row, text, text_input};

use super::V;
use super::widgets::{BROOM, CHECK, CHEVRON_RIGHT, CLOSE, FOLDER, FOLDER_OPEN, FOLDER_PLUS, GEAR, LOCK, PIN, PLUS, SEARCH, label, outline_button};
use crate::folders::{MenuOn, row_key};
use crate::app::{App, Sel};
use crate::keys::k;
use crate::md;
use crate::theme::{self, mono, sans};

pub fn sidebar(v: V) -> El {
    let p = v.p;
    let s = v.s;
    let l = v.lang();
    let searching = !s.query.text.trim().is_empty();
    let nf_lbl = l.t("ui.new_folder");
    let cl_lbl = l.t("cleanup.button_help");
    let mut top = row()
        .key("side-top")
        .w_full()
        .pt(4.0)
        .px(12.0)
        .pb(10.0)
        .gap(4.0)
        .center_y()
        .child(search_box(v).grow(1.0).min_w(0.0))
        .child(
            row()
                .key("new-folder-button")
                .size(28.0, 28.0)
                .center()
                .radius(6.0)
                .hover(p.hover)
                .hover_group()
                .role("button")
                .label(nf_lbl)
                .help(nf_lbl)
                .on_press_tx(|s: &mut App, tx| s.start_new_folder("", tx))
                .child(icon(&FOLDER_PLUS, 15.0).color(p.mute).group_color(p.ink)),
        );
    if !searching {
        top = top.child(
            row()
                .key("cleanup-button")
                .size(28.0, 28.0)
                .center()
                .radius(6.0)
                .hover(p.hover)
                .hover_group()
                .role("button")
                .label(cl_lbl)
                .help(cl_lbl)
                .on_press(|s: &mut App| s.open_cleanup())
                .child(icon(&BROOM, 15.0).color(p.mute).group_color(p.ink)),
        );
    }
    let body = if searching { search_results(v) } else { col().key("browse").w_full().child(files_panel(v)).child(tags_section(v)) };
    let list = col().key("side-scroll").grow(1.0).min_h(0.0).w_full().scroll(ScrollSpec { stick_bottom: false }).child(col().key("side-list").w_full().pb(12.0).child(body));
    let mut bar = col().key("sidebar").w(248.0).h_full().min_h(0.0).child(top);
    if !searching && !s.selected_existing().is_empty() {
        bar = bar.child(selection_bar(v));
    }
    let settings_lbl = l.t("sidebar.settings");
    let footer = row()
        .key("sidebar-footer")
        .w_full()
        .px(12.0)
        .pb(10.0)
        .child(
            row()
                .key("foot-settings")
                .size(28.0, 28.0)
                .center()
                .radius(6.0)
                .hover(p.hover)
                .hover_group()
                .role("button")
                .label(settings_lbl)
                .help(settings_lbl)
                .on_press(|s: &mut App| s.open_settings())
                .child(icon(&GEAR, 15.0).color(p.mute).group_color(p.ink)),
        );
    bar.child(list).child(footer)
}

/// Compact action bar shown at the top of the file list while multiple notes are selected.
fn selection_bar(v: V) -> El {
    let p = v.p;
    let s = v.s;
    let l = v.lang();
    let sel = s.selected_existing();
    let count = sel.len();
    let all_pinned = !sel.is_empty() && sel.iter().all(|path| s.is_pinned(path));
    let has_nested = sel.iter().any(|path| !md::dir(path).is_empty());

    let count_lbl = match l {
        crate::i18n::Lang::It => format!("{count} {}", if count == 1 { "selezionata" } else { "selezionate" }),
        crate::i18n::Lang::En => format!("{count} selected"),
    };
    let pin_lbl = if all_pinned { l.t("sidebar.multi_unpin_short") } else { l.t("sidebar.multi_pin_short") };

    let pill = |key: &str, txt: &str, color: Color, help: &str| {
        row()
            .key(key)
            .h(24.0)
            .px(8.0)
            .center()
            .radius(5.0)
            .fill(p.bg)
            .border(1.0, p.line)
            .border_layout()
            .hover(p.hover)
            .role("button")
            .label(help)
            .help(help)
            .child(label(txt, sans(11.5, 500.0), color))
    };

    let row1 = row()
        .key("sel-actions-1")
        .w_full()
        .gap(6.0)
        .child(
            pill("sel-pin", pin_lbl, p.ink2, if all_pinned { l.t("ui.unpin") } else { l.t("ui.pin") })
                .grow(1.0)
                .on_press(|s: &mut App| s.pin_selected()),
        )
        .child(
            pill("sel-del", l.t("ui.delete"), p.err, l.t("ui.delete"))
                .grow(1.0)
                .on_press(|s: &mut App| s.ask_delete_selected()),
        );

    let mut box_ = col()
        .key("selection-bar")
        .mx(10.0)
        .mb(8.0)
        .px(8.0)
        .py(7.0)
        .gap(6.0)
        .radius(8.0)
        .fill(p.soft)
        .border(1.0, p.acc.alpha(0.35))
        .border_layout()
        .child(
            row()
                .w_full()
                .center_y()
                .justify_between()
                .child(label(count_lbl, mono(11.0, 500.0), p.acc))
                .child(
                    row()
                        .key("sel-clear")
                        .size(18.0, 18.0)
                        .center()
                        .radius(4.0)
                        .hover(p.hover)
                        .role("button")
                        .label(l.t("sidebar.clear_selection"))
                        .help(l.t("sidebar.clear_selection"))
                        .on_press(|s: &mut App| s.clear_selection())
                        .child(icon(&CLOSE, 8.0).color(p.mute)),
                ),
        )
        .child(row1);
    if has_nested {
        box_ = box_.child(
            pill("sel-root", l.t("ui.move_to_folder_root"), p.ink2, l.t("ui.move_to_folder_root"))
                .w_full()
                .on_press_tx(|s: &mut App, tx| s.move_selected_to_root(tx)),
        );
    }
    box_
}

struct Node {
    folders: BTreeMap<String, Node>,
    files: Vec<String>,
    path: String,
}

impl Node {
    fn new(path: String) -> Node {
        Node { folders: BTreeMap::new(), files: Vec::new(), path }
    }
    fn add(&mut self, path: &str) -> &mut Node {
        let mut n = self;
        for part in path.split('/') {
            let child = if n.path.is_empty() { part.to_string() } else { format!("{}/{part}", n.path) };
            n = n.folders.entry(part.to_string()).or_insert_with(|| Node::new(child));
        }
        n
    }
}

fn natural(a: &str, b: &str) -> std::cmp::Ordering {
    a.to_lowercase().cmp(&b.to_lowercase()).then_with(|| a.cmp(b))
}

fn files_panel(v: V) -> El {
    let p = v.p;
    let s = v.s;
    let Some(vault) = &s.vault else { return col() };
    let mut root = Node::new(String::new());
    for f in &vault.folders {
        root.add(f);
    }
    let filtering = !s.tag_filter.is_empty();
    let tagged = filtering.then(|| s.memo.tagged(&vault.files, &s.tag_filter, s.files_gen));
    let shown = |f: &String| tagged.as_ref().is_none_or(|t| t.contains(f));
    if filtering {
        root = Node::new(String::new());
    }
    let mut pinned = s.pinned_notes();
    pinned.retain(|f| shown(f));
    for f in vault.files.keys().filter(|f| !pinned.contains(f) && shown(f)) {
        let d = md::dir(f);
        let n = if d.is_empty() { &mut root } else { root.add(d) };
        n.files.push(f.clone());
    }
    let mut rows = Vec::new();
    if !pinned.is_empty() {
        rows.push(pins_group(v, &pinned));
    }
    walk(v, &root, 0, &mut rows);
    let root_target = s.dragging.as_ref().is_some_and(|d| d.active && d.target.as_deref() == Some(""));
    let mut c = col()
        .key("tree")
        .w_full()
        .role("tree")
        .on_secondary_press(|s: &mut App, at, _| s.open_tree_menu(MenuOn::Root, at.x, at.y));
    if root_target {
        c = c.fill(p.soft.alpha(0.5)).radius(6.0);
    }
    if vault.files.is_empty() && s.new_folder.is_none() {
        c = c.child(label(v.lang().t("ui.no_notes_yet"), sans(13.0, 400.0), p.mute).py(6.0).px(22.0));
    } else if filtering && rows.is_empty() {
        c = c.child(label(v.lang().t("sidebar.no_notes_with_these_tags"), sans(13.0, 400.0), p.mute).py(6.0).px(22.0).wrap());
    }
    c.children(rows)
}

fn walk(v: V, n: &Node, depth: usize, rows: &mut Vec<El>) {
    let s = v.s;
    if let Some(nf) = &s.new_folder {
        if nf.parent == n.path {
            rows.push(new_folder_row(v, depth, &nf.edit));
        }
    }
    let mut names: Vec<&String> = n.folders.keys().collect();
    names.sort_by(|a, b| natural(a, b));
    for name in names {
        let f = &n.folders[name];
        let open = !s.tag_filter.is_empty() || s.expanded.contains(&f.path);
        let path = f.path.clone();
        let menu_path = f.path.clone();
        let add_path = f.path.clone();
        let l = v.lang();
        let add = row()
            .key("add")
            .size(20.0, 20.0)
            .center()
            .radius(5.0)
            .hover(v.p.hover)
            .label(l.t("ui.new_note_in_this_folder"))
            .help(l.t("ui.new_note_here"))
            .group_opacity(0.0, 1.0)
            .on_press_tx(move |s: &mut App, tx| s.new_note_in(Some(&add_path), None, tx))
            .child(icon(&PLUS, 10.0).color(v.p.mute));
        rows.push(
            tree_row(v, &row_key("dir", &f.path), name, depth, true, open, false, None)
                .help(full_path(v, &f.path))
                .on_press(move |s: &mut App| s.toggle_folder(&path))
                .on_secondary_press(move |s: &mut App, at, _| s.open_tree_menu(MenuOn::Folder(menu_path.clone()), at.x, at.y))
                .child(add),
        );
        if open {
            walk(v, f, depth + 1, rows);
        }
    }
    let mut files: Vec<&String> = n.files.iter().collect();
    files.sort_by(|a, b| natural(md::base(a), md::base(b)));
    for f in files {
        rows.push(note_row(v, f, depth));
    }
}

/// The full filesystem path of a vault-relative file or folder, shown on hover.
fn full_path(v: V, rel: &str) -> String {
    v.s.vault
        .as_ref()
        .map(|vt| vt.path.join(rel).to_string_lossy().into_owned())
        .unwrap_or_else(|| rel.to_string())
}

/// A note's row: a press opens it (or Cmd/Shift-click multi-selects), a drag moves it,
/// and a right-click opens its menu (or the multi-selection menu when selected).
fn note_row(v: V, f: &str, depth: usize) -> El {
    let on = v.s.active.as_deref() == Some(f);
    let selected = v.s.selected_notes.contains(f);
    let multi_mode = !v.s.selected_notes.is_empty();
    let lock_color = if v.s.note_unlocked(f) {
        Some(v.p.acc)
    } else if v.s.note_locked(f) {
        Some(v.p.mute)
    } else {
        None
    };
    let (path, drag_path, menu_path) = (f.to_string(), f.to_string(), f.to_string());
    tree_row_full(v, &row_key("file", f), md::base(f), depth, false, false, on, selected, multi_mode, Some(f), lock_color, None)
        .help(full_path(v, f))
        .on_press_tx(move |s: &mut App, tx| s.select_note_click(&path, tx))
        .on_drag(move |s: &mut App, d: &mut rune::Drag, tx| s.drag_note(&drag_path, d, tx))
        .on_secondary_press(move |s: &mut App, at, _| {
            if s.selected_notes.contains(&menu_path) {
                s.open_tree_menu(MenuOn::Multi, at.x, at.y);
            } else {
                s.open_tree_menu(MenuOn::Note(menu_path.clone()), at.x, at.y);
            }
        })
}

/// The Pinned group at the top of the tree: a row with a pin in place of the folder icon, and
/// the pinned notes under it. A note from a folder shows the folder name at the right. A note
/// dropped on the group gets a pin.
fn pins_group(v: V, pinned: &[String]) -> El {
    let p = v.p;
    let s = v.s;
    let l = v.lang();
    let open = s.pins_open;
    let target = s.dragging.as_ref().is_some_and(|d| d.active && d.pin);
    let mut head = tree_row(v, "pins-head", l.t("ui.pinned"), 0, true, open, false, Some(&PIN))
        .help(l.pinned_count(pinned.len()))
        .on_press(|s: &mut App| s.toggle_pins_open());
    if target {
        head = head.fill(p.soft).border(1.0, p.acc.alpha(0.45));
    }
    let mut c = col().key(crate::pins::GROUP).w_full().child(head);
    if open {
        for f in pinned {
            c = c.child(note_row(v, f, 1));
        }
    }
    c
}

/// A row of the tree. `glyph` takes the place of the folder icon, as the Pinned group's pin does.
#[allow(clippy::too_many_arguments)]
fn tree_row(v: V, key: &str, name: &str, depth: usize, folder: bool, open: bool, on: bool, glyph: Option<&'static rune::Icon>) -> El {
    tree_row_full(v, key, name, depth, folder, open, on, false, false, None, None, glyph)
}

#[allow(clippy::too_many_arguments)]
fn tree_row_full(
    v: V,
    key: &str,
    name: &str,
    depth: usize,
    folder: bool,
    open: bool,
    on: bool,
    selected: bool,
    multi_mode: bool,
    toggle_rel: Option<&str>,
    lock_color: Option<Color>,
    glyph: Option<&'static rune::Icon>,
) -> El {
    let p = v.p;
    let color = if folder || (!on && !selected) { p.ink2 } else { p.ink };
    let weight = if folder || on || selected { 500.0 } else { 400.0 };
    let lead = if !folder && multi_mode {
        let rel = toggle_rel.unwrap_or_default().to_string();
        let mut box_ = row()
            .key("sel-chk")
            .size(14.0, 14.0)
            .center()
            .radius(4.0)
            .fill(if selected { p.button } else { Color::TRANSPARENT })
            .border(1.0, if selected { p.button } else { p.mark })
            .border_layout()
            .on_press(move |s: &mut App| s.toggle_note_selected(&rel));
        if selected {
            box_ = box_.child(icon(&CHECK, 9.0));
        }
        box_
    } else {
        el().key("chev")
            .w(12.0)
            .h(12.0)
            .center()
            .opacity(if folder { 1.0 } else { 0.0 })
            .child(icon(&CHEVRON_RIGHT, 8.0).color(p.mute).rotate(if open { std::f32::consts::FRAC_PI_2 } else { 0.0 }).rotate_motion(rune::Spring::new(0.12, 0.0)))
    };
    let dragged = v.s.dragging.as_ref().is_some_and(|d| d.active && key == row_key("file", &d.path));
    let target = folder && v.s.dragging.as_ref().is_some_and(|d| d.active && d.target.as_ref().is_some_and(|t| key == row_key("dir", t)));
    let mut r = row()
        .key(key)
        .h(28.0)
        .mx(8.0)
        .pl(8.0 + depth as f32 * 20.0)
        .pr(if folder { 4.0 } else { 8.0 })
        .gap(6.0)
        .center_y()
        .radius(6.0)
        .hover(p.hover)
        .hover_group()
        .role("treeitem")
        .label(name.to_string())
        .child(lead);
    if selected {
        r = r.fill(p.soft).border(1.0, p.acc.alpha(0.45)).border_layout();
    } else if on {
        r = r.fill(p.act);
    }
    if target {
        r = r.fill(p.soft).border(1.0, p.acc.alpha(0.45));
    }
    if dragged {
        r = r.opacity(0.5);
    }
    if folder {
        let glyph = glyph.unwrap_or(if open { &FOLDER_OPEN } else { &FOLDER });
        r = r.expanded(open).child(el().key("ficon").size(15.0, 15.0).center().child(icon(glyph, 15.0).color(p.mute)));
    } else if let Some(lc) = lock_color {
        r = r.child(el().key("lock-icon").size(13.0, 13.0).center().child(icon(&LOCK, 13.0).color(lc)));
    }
    r.child(text(name).font(sans(13.5, weight)).color(color).truncate().grow(1.0).shrink().min_w(0.0))
}

/// The row where a new folder gets its name.
fn new_folder_row(v: V, depth: usize, edit: &rune::TextEdit) -> El {
    let p = v.p;
    row()
        .key("new-folder-row")
        .h(28.0)
        .mx(8.0)
        .pl(8.0 + depth as f32 * 20.0)
        .pr(8.0)
        .gap(6.0)
        .center_y()
        .radius(6.0)
        .child(el().w(12.0).h(12.0))
        .child(el().size(15.0, 15.0).center().child(icon(&FOLDER, 15.0).color(p.mute)))
        .child(
            el().key("new-folder-box").grow(1.0).min_w(0.0).px(4.0).py(1.0).radius(5.0).fill(p.soft).child(
                text_input(edit, sans(13.5, 500.0))
                    .key("new-folder")
                    .single_line()
                    .w_full()
                    .color(p.ink)
                    .placeholder(v.lang().t("ui.folder_name"), theme::hex("#9a9184"))
                    .caret(p.ink, p.sel)
                    .label(v.lang().t("ui.new_folder_name"))
                    .on_edit(|s: &mut App| &mut s.new_folder.get_or_insert_with(|| crate::folders::NewFolder { parent: String::new(), edit: rune::TextEdit::new("") }).edit)
                    .on_submit(|s: &mut App, _| s.commit_new_folder())
                    .on_input_key(|s: &mut App, ev: &rune::KeyEvent, _| {
                        if ev.key == rune::Key::Escape {
                            s.new_folder = None;
                            return true;
                        }
                        false
                    }),
            ),
        )
}

/// The tree's menu, at the pointer: new notes and folders, rename or delete for a note, and
/// delete for a folder.
pub fn tree_menu(v: V) -> El {
    let p = v.p;
    let l = v.lang();
    let Some(m) = &v.s.tree_menu else { return el() };
    if let (MenuOn::Folder(f), true) = (&m.on, m.confirm) {
        return confirm_delete_folder(v, f, m.x, m.y);
    }
    type Run = Box<dyn Fn(&mut App, &mut rune::Tx)>;
    let mut items: Vec<(String, Run)> = Vec::new();
    match m.on.clone() {
        MenuOn::Folder(f) => {
            let (f2, f3) = (f.clone(), f.clone());
            let (mx, my) = (m.x, m.y);
            items.push((l.t("ui.new_note_here").into(), Box::new(move |s, tx| s.new_note_in(Some(&f), None, tx))));
            items.push((l.t("ui.new_folder_here").into(), Box::new(move |s, tx| s.start_new_folder(&f2, tx))));
            #[cfg(target_os = "macos")]
            {
                let f_reveal = f3.clone();
                items.push((l.t("ui.reveal_in_finder").into(), Box::new(move |s, _| {
                    s.tree_menu = None;
                    s.reveal_in_finder(&f_reveal);
                })));
            }
            items.push((l.t("ui.delete_folder").into(), Box::new(move |s, _| s.ask_delete_folder(&f3, mx, my))));
        }
        MenuOn::Note(n) => {
            let (n1, n2, n3, n4) = (n.clone(), n.clone(), n.clone(), n.clone());
            let pin = if v.s.is_pinned(&n) {
                l.t("ui.unpin")
            } else {
                l.t("ui.pin")
            };
            items.push((pin.into(), Box::new(move |s, _| s.toggle_pin(&n4))));
            items.push((l.t("ui.new_note_here").into(), Box::new(move |s, tx| s.new_note_in(Some(md::dir(&n1)), None, tx))));
            items.push((l.t("ui.rename").into(), Box::new(move |s, tx| {
                s.tree_menu = None;
                s.open_file(&n2, None, tx);
                s.start_rename(tx);
            })));
            if !md::dir(&n).is_empty() {
                items.push((l.t("ui.move_to_folder_root").into(), Box::new(move |s, tx| {
                    s.tree_menu = None;
                    s.move_note(&n3, "", tx);
                })));
            }
            if v.s.note_unlocked(&n) {
                let n_lock = n.clone();
                let n_unp = n.clone();
                items.push((l.t("ui.lock_note_now").into(), Box::new(move |s, _| {
                    s.tree_menu = None;
                    s.relock_path(&n_lock);
                })));
                items.push((l.t("ui.remove_protection").into(), Box::new(move |s, tx| {
                    s.ask_unprotect_paths(vec![n_unp.clone()], tx);
                })));
            } else if v.s.note_locked(&n) {
                let n_unp = n.clone();
                items.push((l.t("ui.remove_protection_dots").into(), Box::new(move |s, tx| {
                    s.ask_unprotect_paths(vec![n_unp.clone()], tx);
                })));
            } else {
                let n_lock = n.clone();
                items.push((l.t("ui.protect_note").into(), Box::new(move |s, tx| {
                    s.ask_lock_paths(vec![n_lock.clone()], tx);
                })));
            }
            #[cfg(target_os = "macos")]
            {
                let n_reveal = n.clone();
                items.push((l.t("ui.reveal_in_finder").into(), Box::new(move |s, _| {
                    s.tree_menu = None;
                    s.reveal_in_finder(&n_reveal);
                })));
            }
            items.push((l.t("ui.delete_note").into(), Box::new(move |s, _| {
                s.ask_delete_notes(vec![n.clone()]);
            })));
        }
        MenuOn::Multi => {
            let sel = v.s.selected_existing();
            let n = sel.len();
            let all_pinned = !sel.is_empty() && sel.iter().all(|p| v.s.is_pinned(p));
            let has_nested = sel.iter().any(|p| !md::dir(p).is_empty());
            let protectable: Vec<String> = sel
                .iter()
                .filter(|p| !v.s.note_locked(p) && !v.s.note_unlocked(p))
                .cloned()
                .collect();
            let protected: Vec<String> = sel
                .iter()
                .filter(|p| v.s.note_locked(p) || v.s.note_unlocked(p))
                .cloned()
                .collect();
            let pin_lbl = if all_pinned { l.t("ui.unpin") } else { l.t("ui.pin") };
            items.push((pin_lbl.into(), Box::new(|s, _| s.pin_selected())));
            if !protectable.is_empty() {
                let p_count = protectable.len();
                let protect_lbl = if p_count == 1 {
                    l.t("ui.protect_note").to_string()
                } else {
                    match l {
                        crate::i18n::Lang::It => format!("Proteggi {p_count} note…"),
                        crate::i18n::Lang::En => format!("Protect {p_count} notes…"),
                    }
                };
                items.push((protect_lbl, Box::new(move |s, tx| {
                    s.ask_lock_paths(protectable.clone(), tx);
                })));
            }
            if !protected.is_empty() {
                let u_count = protected.len();
                let unp_lbl = if u_count == 1 {
                    l.t("ui.remove_protection_dots").to_string()
                } else {
                    match l {
                        crate::i18n::Lang::It => format!("Rimuovi protezione ({u_count})…"),
                        crate::i18n::Lang::En => format!("Remove protection ({u_count})…"),
                    }
                };
                items.push((unp_lbl, Box::new(move |s, tx| {
                    s.ask_unprotect_paths(protected.clone(), tx);
                })));
            }
            if has_nested {
                items.push((l.t("ui.move_to_folder_root").into(), Box::new(|s, tx| s.move_selected_to_root(tx))));
            }
            let del_lbl = match l {
                crate::i18n::Lang::It => format!("Elimina {n} {}", if n == 1 { "nota" } else { "note" }),
                crate::i18n::Lang::En => format!("Delete {n} {}", if n == 1 { "note" } else { "notes" }),
            };
            items.push((del_lbl, Box::new(|s, _| s.ask_delete_selected())));
            items.push((l.t("sidebar.clear_selection").into(), Box::new(|s, _| s.clear_selection())));
        }
        MenuOn::Root => {
            items.push((l.t("ui.new_note").into(), Box::new(|s, tx| s.new_note_in(Some(""), None, tx))));
            items.push((l.t("ui.new_folder").into(), Box::new(|s, tx| s.start_new_folder("", tx))));
        }
    }
    let w = 220.0;
    let h = 10.0 + 30.0 * items.len() as f32;
    let x = m.x.min(v.vw - w - 8.0).max(8.0);
    let y = m.y.min(v.vh - h - 8.0).max(8.0);
    let [a, b] = theme::menu_shadows();
    let mut panel = col().key("tree-menu").absolute(x, y).w(w).padding(5.0).radius(9.0).fill(p.bg).box_shadow(a).box_shadow(b).role("menu").modal(true, |s: &mut App| s.tree_menu = None);
    for (i, (t, run)) in items.into_iter().enumerate() {
        let lbl = t.clone();
        panel = panel.child(
            row()
                .key(format!("tm-{i}"))
                .w_full()
                .h(30.0)
                .px(10.0)
                .center_y()
                .radius(6.0)
                .hover(p.hover)
                .role("menuitem")
                .label(lbl)
                .on_press_tx(move |s: &mut App, tx| {
                    s.tree_menu = None;
                    run(s, tx);
                })
                .child(label(t, sans(13.0, 400.0), p.ink)),
        );
    }
    el().key("tree-menu-layer").pin(Some(0.0), Some(0.0), Some(0.0), Some(0.0)).paint_order(55).child(panel)
}

/// The tree menu's second step for a folder with notes: what moves to the trash, and two buttons.
fn confirm_delete_folder(v: V, folder: &str, mx: f32, my: f32) -> El {
    let p = v.p;
    let l = v.lang();
    let n = v.s.notes_in(folder).len();
    let name = folder.rsplit('/').next().unwrap_or(folder);
    let msg = l.confirm_delete_folder(name, n);
    let w = 260.0;
    let h = 104.0;
    let x = mx.min(v.vw - w - 8.0).max(8.0);
    let y = my.min(v.vh - h - 8.0).max(8.0);
    let [a, b] = theme::menu_shadows();
    let f = folder.to_string();
    let button = |key: &str, t: &str, color: Color| {
        row().key(key).h(30.0).px(12.0).center_y().radius(6.0).hover(p.hover).role("button").label(t).child(label(t, sans(13.0, 500.0), color))
    };
    let panel = col()
        .key("tree-menu")
        .absolute(x, y)
        .w(w)
        .padding(12.0)
        .gap(10.0)
        .radius(9.0)
        .fill(p.bg)
        .box_shadow(a)
        .box_shadow(b)
        .role("alertdialog")
        .label(msg.clone())
        .modal(true, |s: &mut App| s.tree_menu = None)
        .child(label(msg, sans(13.0, 400.0).lh(19.0), p.ink).wrap())
        .child(
            row()
                .gap(4.0)
                .child(el().grow(1.0))
                .child(button("tm-cancel", l.t("ui.cancel"), p.ink2).on_press(|s: &mut App| s.tree_menu = None))
                .child(button("tm-delete", l.t("ui.delete"), p.err).on_press(move |s: &mut App| {
                    s.tree_menu = None;
                    s.delete_folder(&f);
                })),
        );
    el().key("tree-menu-layer").pin(Some(0.0), Some(0.0), Some(0.0), Some(0.0)).paint_order(55).child(panel)
}

/// Centered confirmation modal before moving one or more notes to `.trash`.
pub fn delete_confirm_dialog(v: V) -> El {
    let p = v.p;
    let l = v.lang();
    let Some(targets) = &v.s.confirm_delete else { return el() };
    let n = targets.len();
    let title = if n == 1 {
        l.t("ui.delete_note").to_string()
    } else {
        match l {
            crate::i18n::Lang::It => format!("Elimina {n} note"),
            crate::i18n::Lang::En => format!("Delete {n} notes"),
        }
    };
    let desc = if n == 1 {
        let name = md::base(&targets[0]);
        match l {
            crate::i18n::Lang::It => format!("Vuoi spostare «{name}» nel cestino?"),
            crate::i18n::Lang::En => format!("Move “{name}” to the trash?"),
        }
    } else {
        match l {
            crate::i18n::Lang::It => format!("Vuoi spostare queste {n} note nel cestino?"),
            crate::i18n::Lang::En => format!("Move these {n} notes to the trash?"),
        }
    };
    let mut panel = col()
        .key("delete-confirm-dialog")
        .w(400.0)
        .padding(24.0)
        .gap(14.0)
        .radius(12.0)
        .fill(p.bg)
        .box_shadow(theme::settings_shadows()[0])
        .box_shadow(theme::settings_shadows()[1])
        .role("dialog")
        .label(title.clone())
        .modal(true, |s: &mut App| s.cancel_delete_notes())
        .child(
            col()
                .gap(6.0)
                .child(label(title, sans(15.0, 600.0), p.ink))
                .child(text(desc).font(sans(13.0, 400.0).lh(13.0 * 1.45)).color(p.ink2).wrap()),
        );
    if n > 1 {
        let mut list = col().key("del-preview-list").w_full().gap(4.0);
        for (i, path) in targets.iter().enumerate() {
            let dir = md::dir(path);
            let line = if dir.is_empty() {
                md::base(path).to_string()
            } else {
                format!("{} · {dir}", md::base(path))
            };
            list = list.child(
                row()
                    .key(format!("del-item-{i}"))
                    .w_full()
                    .px(10.0)
                    .py(5.0)
                    .radius(6.0)
                    .fill(p.code)
                    .child(text(line).font(sans(12.0, 400.0)).color(p.ink2).truncate().grow(1.0).shrink().min_w(0.0)),
            );
        }
        panel = panel.child(
            col()
                .key("del-preview-scroll")
                .w_full()
                .max_h(150.0)
                .scroll(ScrollSpec { stick_bottom: false })
                .child(list),
        );
    }
    let del_btn = row()
        .key("confirm-delete-ok")
        .h(32.0)
        .px(14.0)
        .center()
        .radius(7.0)
        .fill(p.err)
        .hover(p.err.alpha(0.85))
        .role("button")
        .label(l.t("ui.delete"))
        .on_press(|s: &mut App| s.confirm_delete_notes())
        .child(label(l.t("ui.delete"), sans(13.0, 500.0), p.on_acc));
    panel = panel.child(
        row()
            .w_full()
            .gap(8.0)
            .mt(4.0)
            .child(el().grow(1.0))
            .child(outline_button(p, "confirm-delete-cancel", l.t("ui.cancel"), 32.0, |s, _| s.cancel_delete_notes()))
            .child(del_btn),
    );
    el().key("delete-confirm-layer")
        .pin(Some(0.0), Some(0.0), Some(0.0), Some(0.0))
        .paint_order(65)
        .fill(p.scrim_settings)
        .center()
        .child(panel)
}

/// The note under the pointer while it is dragged to a folder.
pub fn drag_ghost(v: V) -> El {
    let p = v.p;
    let l = v.lang();
    let Some(d) = v.s.dragging.as_ref().filter(|d| d.active) else { return el() };
    let [a, b] = theme::menu_shadows();
    let hint = match &d.target {
        _ if d.pin => l.t("ui.to_pinned").to_string(),
        Some(t) if t.is_empty() => l.t("ui.to_the_folder_root").to_string(),
        Some(t) => match l {
            crate::i18n::Lang::En => format!("to {t}/"),
            crate::i18n::Lang::It => format!("in {t}/"),
        },
        None => String::new(),
    };
    let mut r = row()
        .key("drag-ghost")
        .absolute(d.x + 14.0, d.y + 10.0)
        .gap(8.0)
        .px(10.0)
        .h(28.0)
        .center_y()
        .radius(7.0)
        .fill(p.bg)
        .box_shadow(a)
        .box_shadow(b)
        .paint_order(70)
        .inert()
        .child(label(md::base(&d.path), sans(13.0, 500.0), p.ink));
    if !hint.is_empty() {
        r = r.child(label(hint, mono(11.0, 400.0), p.acc));
    }
    r
}

/// The search field at the top of the sidebar. While it holds text, the sidebar lists the
/// matches in place of the files.
fn search_box(v: V) -> El {
    let p = v.p;
    let s = v.s;
    let l = v.lang();
    let mut box_ = row()
        .key("search-box")
        .h(30.0)
        .pl(10.0)
        .pr(6.0)
        .gap(8.0)
        .center_y()
        .border(1.0, p.line)
        .border_layout()
        .radius(7.0)
        .fill(p.bg)
        .child(icon(&SEARCH, 13.0).color(p.mute))
        .child(
            text_input(&s.query, sans(13.0, 400.0))
                .key("search")
                .single_line()
                .px(2.0)
                .py(1.0)
                .grow(1.0)
                .min_w(0.0)
                .color(p.ink)
                .placeholder(format!("{} ({})", l.t("ui.search"), k(&["Mod", "Shift", "F"])), theme::hex("#9a9184"))
                .caret(p.ink, p.sel)
                .label(l.t("ui.search_notes"))
                .on_edit(|s: &mut App| &mut s.query)
                .on_input_key(|s: &mut App, ev: &rune::KeyEvent, tx| {
                    if ev.key == rune::Key::Escape && !s.query.text.is_empty() {
                        s.query = rune::TextEdit::new("");
                        tx.focus("search", false);
                        return true;
                    }
                    false
                }),
        );
    if !s.query.text.is_empty() {
        let clr = l.t("ui.clear");
        box_ = box_.child(
            row()
                .key("search-clear")
                .size(20.0, 20.0)
                .center()
                .radius(5.0)
                .hover(p.hover)
                .label(clr)
                .help(clr)
                .on_press_tx(|s: &mut App, tx| {
                    s.query = rune::TextEdit::new("");
                    tx.focus("search", false);
                })
                .child(icon(&CLOSE, 8.0).color(p.mute)),
        );
    }
    box_
}

fn search_results(v: V) -> El {
    let p = v.p;
    let s = v.s;
    let l = v.lang();
    let q = s.query.text.trim().to_string();
    let results = if q.is_empty() { Default::default() } else { s.memo.search(s.files(), &q, s.files_gen) };
    let total: usize = results.iter().map(|r| r.hits.len()).sum();
    let summary = if q.is_empty() {
        l.t("ui.searches_every_note_in_this_folder").to_string()
    } else if results.is_empty() {
        l.t("ui.no_matches").to_string()
    } else {
        l.search_matches(total, results.len())
    };
    let mut c = col().key("search-panel").w_full().child(text(summary).font(mono(11.0, 400.0)).color(p.mute).px(14.0).pb(4.0));
    let ql = q.len();
    for (ri, r) in results.iter().enumerate() {
        let lines: Vec<&str> = s.files().get(&r.path).map(|t| t.split('\n').collect()).unwrap_or_default();
        let first = r.hits.first().map(|h| Sel { start: h.pos, end: h.pos + ql, line: Some(h.line), force_source: true });
        let path = r.path.clone();
        let name_style = sans(13.0, 600.0);
        let small = mono(11.0, 400.0);
        let shift = super::baseline_shift(name_style, small);
        let mut block = col().key(format!("res-{ri}")).py(6.0).child(
            row()
                .key("res-head")
                .gap(8.0)
                .mx(8.0)
                .px(12.0)
                .py(4.0)
                .radius(6.0)
                .hover(p.hover)
                .role("button")
                .help(full_path(v, &r.path))
                .on_press_tx(move |s: &mut App, tx| s.open_file(&path, first, tx))
                .child(text(md::base(&r.path)).font(name_style).color(p.ink).truncate().shrink())
                .child(text(md::dir(&r.path)).font(small).color(p.mute).truncate().grow(1.0).shrink().mt(shift))
                .child(label(if r.hits.is_empty() { String::new() } else { r.hits.len().to_string() }, small, p.mute).mt(shift)),
        );
        for (hi, h) in r.hits.iter().take(4).enumerate() {
            let ln = lines.get(h.line).copied().unwrap_or("");
            let a0 = floor_char(ln, h.col.saturating_sub(28));
            let b0 = (h.col + ql).min(ln.len());
            let c1 = floor_char(ln, (b0 + 90).min(ln.len()));
            let pre = format!("{}{}", if a0 > 0 { "…" } else { "" }, ln[a0..h.col].trim_start());
            // `<mark>` has 1 px of padding on each side: a mono space 1 px wide takes it.
            let text_ = format!("{pre} {} {}", &ln[h.col..b0], &ln[b0..c1]);
            let (m0, m1) = (pre.len(), pre.len() + 1 + (b0 - h.col) + 1);
            let pad = Span { mono: true, size: Some(1.0 / 0.6), bg: Some(p.soft), ..Span::default() };
            let spans = vec![
                Span { start: m0 as u32, end: (m0 + 1) as u32, ..pad },
                Span { bg: Some(p.soft), color: Some(p.ink), ..Span::new(m0 + 1, m1 - 1) },
                Span { start: (m1 - 1) as u32, end: m1 as u32, ..pad },
            ];
            let path = r.path.clone();
            let sel = Sel { start: h.pos, end: h.pos + ql, line: Some(h.line), force_source: true };
            block = block.child(
                el().key(format!("hit-{hi}")).my(1.0).mx(8.0).px(12.0).py(4.0).radius(6.0).hover(p.hover).role("button").on_press_tx(move |s: &mut App, tx| s.open_file(&path, Some(sel), tx)).child(
                    rich(text_, spans).font(sans(12.5, 400.0).lh(12.5 * 1.45)).color(p.ink2).wrap().wrap_anywhere().w_full(),
                ),
            );
        }
        if r.hits.len() > 4 {
            let more = r.hits.len() - 4;
            let lbl = match l {
                crate::i18n::Lang::En => format!("+ {more} more"),
                crate::i18n::Lang::It => format!("+ altri {more}"),
            };
            block = block.child(text(lbl).font(mono(11.0, 400.0)).color(p.mute).py(2.0).px(20.0));
        }
        c = c.child(block);
    }
    c
}

fn floor_char(s: &str, mut i: usize) -> usize {
    while i > 0 && !s.is_char_boundary(i) {
        i -= 1;
    }
    i
}

/// The tags of the folder, under the files. A tag picked shows only the notes that have it;
/// with more than one picked, the notes that have them all.
fn tags_section(v: V) -> El {
    let p = v.p;
    let s = v.s;
    let l = v.lang();
    let tags = s.memo.tags(s.files(), s.files_gen);
    let mut head = row()
        .key("tags-head")
        .w_full()
        .h(24.0)
        .px(18.0)
        .mt(18.0)
        .mb(4.0)
        .center_y()
        .justify_between()
        .child(label(l.t("ui.tags"), mono(11.0, 400.0), p.mute));
    if !s.tag_filter.is_empty() {
        let clr = l.t("sidebar.show_all_notes");
        head = head.child(
            row()
                .key("tags-clear")
                .h(22.0)
                .px(6.0)
                .center()
                .radius(5.0)
                .hover(p.hover)
                .hover_group()
                .role("button")
                .label(clr)
                .on_press(|s: &mut App| s.tag_filter.clear())
                .child(label(clr, mono(11.0, 400.0), p.acc)),
        );
    }
    let c = col().key("tags").w_full().child(head);
    if tags.is_empty() {
        return c.child(label(l.t("ui.no_tags_yet_write_something_in_a_note"), sans(12.5, 400.0), p.mute).px(18.0).wrap());
    }
    let mut chips = row().key("tag-chips").w_full().px(14.0).gap(4.0).flex_wrap();
    for (tag, n) in tags.iter() {
        let on = s.tag_filter.contains(tag);
        let t = tag.clone();
        chips = chips.child(
            row()
                .key(format!("tag-{tag}"))
                .h(24.0)
                .px(8.0)
                .gap(6.0)
                .center_y()
                .radius(6.0)
                .fill(if on { p.soft } else { Color::TRANSPARENT })
                .border(1.0, if on { p.acc.alpha(0.45) } else { Color::TRANSPARENT })
                .border_layout()
                .hover(if on { p.soft } else { p.hover })
                .role("checkbox")
                .checked(on)
                .label(format!("#{tag}"))
                .on_press(move |s: &mut App| s.toggle_tag_filter(&t))
                .child(label(format!("#{tag}"), mono(12.0, 400.0), p.acc))
                .child(label(n.to_string(), mono(10.5, 400.0), p.mute)),
        );
    }
    c.child(chips)
}
