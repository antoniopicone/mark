//! The editor body: sidebar, the sheet with the note, the outline and the status bar.
//!
//! Source mode works as the design does: highlighted lines draw underneath, and a text field
//! with transparent text lies over them and takes the typing. Both lay out the same text in the
//! same font at the same width, so the caret and selection land on the drawn glyphs.

use rune::{Color, El, Key, KeyEvent, ScrollFade, ScrollSpec, Span, TextEdit, TextStyle, Tx, col, el, icon, rich, row, text, text_input};

use super::widgets::label;
use super::{V, outline, preview, sidebar};
use crate::app::{App, Mode};
use crate::keys::k;
use crate::md::{self, Tok};
use crate::theme::{self, Pal, mono, sans};

pub fn body(v: V) -> El {
    let p = v.p;
    let focus = v.focus();
    let left = v.left_visible();
    // Under an active first tab the corner is square, so the tab's left border runs straight
    // down into the sheet's.
    let first = v.s.tabs.iter().find(|t| v.s.files().contains_key(*t));
    let round = left && (focus || first.is_none() || first != v.s.active.as_ref());
    let corner = if round { [10.0, 0.0, 0.0, 0.0] } else { [0.0; 4] };
    let mut sheet = col().key("sheet").grow(1.0).min_w(0.0).min_h(0.0).fill(p.bg).clip_corners(corner).corners(corner);
    if v.has_doc() {
        // Image files dropped on the note link at the caret. Wayland gives no file drops yet,
        // so there a copied file or image goes in with paste.
        sheet = sheet
            .on_drop_files(|s: &mut App, files, tx| {
                s.drop_over = false;
                s.insert_images(files, tx);
            })
            .accepts_extensions(&md::IMAGE_EXT)
            .on_drop_hover(|s: &mut App, over, _| s.drop_over = over);
        if v.s.drop_over {
            sheet = sheet.box_shadow(rune::Shadow { x: 0.0, y: 0.0, blur: 0.0, spread: 2.0, color: p.acc, inset: true });
        }
    }
    let top = if focus { 0.0 } else { 1.0 };
    let side = if left { 1.0 } else { 0.0 };
    if top + side > 0.0 {
        sheet = sheet.border_sides([top, 0.0, 0.0, side], p.line).border_layout();
    }
    let mut area = col().key("doc-area").grow(1.0).min_w(0.0).min_h(0.0).h_full().child(doc_scroll(v));
    if shows_toolbar(v) {
        area = area.child(toolbar_dock(v));
    }
    let mut inner = row().key("sheet-row").grow(1.0).min_h(0.0).w_full().child(area);
    if v.right_visible() {
        inner = inner.child(outline::outline(v));
    }
    sheet = sheet.child(inner);
    if v.has_doc() && !focus {
        sheet = sheet.child(outline::status(v));
    }
    if focus {
        sheet = sheet.child(focus_hint(v));
    }
    let mut r = row().key("body").grow(1.0).min_h(0.0).w_full();
    if left {
        r = r.child(sidebar::sidebar(v));
    }
    r.child(sheet)
}

/// The editor font at the configured size, with the design's 1.75 line height.
pub fn ed_style(v: V) -> TextStyle {
    let set = v.s.settings();
    let size = set.size as f32;
    TextStyle::new(size, 400.0).family(theme::editor_font(&set.font).family).lh(size * 1.75).features("'liga' 0, 'clig' 0, 'calt' 0")
}

fn clamp(lo: f32, x: f32, hi: f32) -> f32 {
    x.max(lo).min(hi)
}

fn doc_scroll(v: V) -> El {
    let s = v.s;
    let focus = v.focus();
    let mut content = col().key("doc-content").w_full().items_center();
    if v.has_doc() {
        let size = s.settings().size as f32;
        let pad_x = if focus { clamp(20.0, v.vw * 0.06, 64.0) } else { clamp(20.0, v.vw * 0.05, 56.0) };
        let (pad_t, pad_b) = if focus { (v.vh * 0.16, v.vh * 0.48) } else { (34.0, v.vh * 0.38) };
        let ch = if focus { 68.0 } else { 72.0 };
        let mut column = col()
            .key("doc-col")
            .w_full()
            .pt(pad_t)
            .pb(pad_b)
            .px(pad_x)
            .on_press_tx(|s: &mut App, tx| {
                // A click below the text puts the caret at the end, as the design's column does.
                if s.mode == Mode::Source {
                    let e = s.cur_edit();
                    let n = e.text.len();
                    e.set_selection(n, n);
                    s.focus_editor(tx);
                }
            });
        if s.settings().width == "readable" {
            column = column.max_w(size * 0.6 * ch + 2.0 * pad_x);
        }
        if !focus {
            column = column.child(crumb(v));
        }
        let locked = s.active.as_deref().is_some_and(|a| s.note_locked(a));
        column = column.child(if locked {
            super::lock::panel(v)
        } else if s.mode == Mode::Source {
            source(v)
        } else {
            preview::preview(v)
        });
        content = content.child(column);
    } else if s.files().is_empty() {
        content = content.min_h(v.vh - 42.0 - 1.0).justify_center().padding(40.0).child(empty_vault(v));
    } else {
        content = content.min_h(v.vh - 42.0 - 1.0).justify_center().padding(40.0).child(no_tab(v));
    }
    // A scroll viewport is a column: in a row its content would stretch to the viewport's
    // height and leave nothing to scroll.
    let mut scroll = col().key("doc-scroll").grow(1.0).min_w(0.0).min_h(0.0).w_full().scroll(ScrollSpec { stick_bottom: false });
    if shows_toolbar(v) {
        // Text fades out at the bottom, so the toolbar floats on a clear band. The caret stays
        // above the toolbar while you type.
        let band = TOOLBAR_BOTTOM + TOOLBAR_H;
        scroll = scroll.scroll_fade(ScrollFade::strength(band + 12.0).end_only()).scroll_margin(band + 16.0);
    }
    scroll.child(content)
}

/// The space under the floating toolbar, above the status bar.
const TOOLBAR_BOTTOM: f32 = 16.0;
/// The height of the floating toolbar.
const TOOLBAR_H: f32 = 36.0;

/// Whether the formatting toolbar shows: source mode, the setting on, a note open and not
/// locked, and not in focus mode.
fn shows_toolbar(v: V) -> bool {
    let s = v.s;
    let locked = s.active.as_deref().is_some_and(|a| s.note_locked(a));
    v.has_doc() && !v.focus() && s.mode == Mode::Source && s.settings().toolbar && !locked
}

/// The toolbar's lock: a plain note gets a password, and an unlocked note locks again. The
/// accent marks a note that is locked and open now.
fn lock_button(v: V) -> El {
    use super::widgets::LOCK;
    let p = v.p;
    let l = v.lang();
    let open = v.s.active.as_deref().is_some_and(|a| v.s.note_unlocked(a));
    let help = if open {
        l.t("ui.lock_now_the_note_needs_its_password_again")
    } else {
        l.t("ui.lock_with_a_password")
    };
    row()
        .key("fmt-lock")
        .size(28.0, 28.0)
        .center()
        .radius(6.0)
        .hover(p.hover)
        .hover_group()
        .role("button")
        .label(help)
        .help(help)
        .on_press_tx(|s: &mut App, tx| s.ask_lock(tx))
        .child(icon(&LOCK, 16.0).color(if open { p.acc } else { p.mute }).group_color(if open { p.acc } else { p.ink }))
}

/// The toolbar's pin: it pins the note to the top of the tree, or unpins it. The accent marks a
/// pinned note.
fn pin_button(v: V) -> El {
    use super::widgets::PIN;
    let p = v.p;
    let l = v.lang();
    let on = v.s.active.as_deref().is_some_and(|a| v.s.is_pinned(a));
    let help = if on {
        l.t("ui.unpin")
    } else {
        l.t("ui.pin_to_the_top_of_the_tree")
    };
    row()
        .key("fmt-pin")
        .size(28.0, 28.0)
        .center()
        .radius(6.0)
        .hover(p.hover)
        .hover_group()
        .role("button")
        .label(help)
        .help(help)
        .on_press(|s: &mut App| {
            if let Some(a) = s.active.clone() {
                s.toggle_pin(&a);
            }
        })
        .child(icon(&PIN, 16.0).color(if on { p.acc } else { p.mute }).group_color(if on { p.acc } else { p.ink }))
}

/// The formatting toolbar's place: a band across the bottom of the note that centres the
/// toolbar. The band takes no presses, so a click beside the toolbar reaches the text under it.
fn toolbar_dock(v: V) -> El {
    row().key("toolbar-dock").pin(Some(0.0), None, Some(0.0), Some(TOOLBAR_BOTTOM)).justify_center().child(toolbar(v))
}

/// The formatting toolbar: a pill that floats over the bottom of the note. The note scrolls
/// under it.
fn toolbar(v: V) -> El {
    use super::widgets::{BOLD, BULLETS, CODE, HEADING, IMAGE, ITALIC, LINK, MATH, MIC, NUMBERS, QUOTE, STRIKE, TASK, WIKI, icon_button};
    use crate::format::Fmt;
    let p = v.p;
    let l = v.lang();
    let k = crate::keys::k;
    let btn = |key: &str, glyph: &'static rune::Icon, help: String, f: Fmt| icon_button(p, key, glyph, 16.0, &help).on_press_tx(move |s: &mut App, tx| s.format(f, tx));
    let sep = |key: &str| el().key(key).w(1.0).h(16.0).mx(5.0).fill(p.line);
    // No border: a shadow lifts the toolbar off the page. On a dark page a shadow hardly shows,
    // so the toolbar is a little lighter than the page there.
    let (fill, near, far) = if p.dark { (p.bg.mix(p.ink, 0.05), 0.45, 0.55) } else { (p.bg, 0.08, 0.14) };
    let bar = row()
        .key("toolbar")
        .h(TOOLBAR_H)
        .px(4.0)
        .gap(2.0)
        .center_y()
        .radius(12.0)
        .fill(fill.alpha(0.92))
        .backdrop_blur(12.0)
        .box_shadow(rune::Shadow { x: 0.0, y: 1.0, blur: 3.0, spread: 0.0, color: Color::BLACK.alpha(near), inset: false })
        .box_shadow(rune::Shadow { x: 0.0, y: 8.0, blur: 28.0, spread: -6.0, color: Color::BLACK.alpha(far), inset: false })
        // A press between the buttons stays on the toolbar. The column under it would move
        // the caret to the end of the note.
        .on_press(|_: &mut App| {})
        .role("toolbar")
        .label(l.t("ui.formatting"))
        .child(btn("fmt-bold", &BOLD, format!("{} ({})", l.t("ui.bold"), k(&["Mod", "B"])), Fmt::Bold))
        .child(btn("fmt-italic", &ITALIC, format!("{} ({})", l.t("ui.italic"), k(&["Mod", "I"])), Fmt::Italic))
        .child(btn("fmt-strike", &STRIKE, l.t("ui.strikethrough").into(), Fmt::Strike))
        .child(btn("fmt-heading", &HEADING, l.t("ui.heading").into(), Fmt::Heading))
        .child(sep("sep-1"))
        .child(btn("fmt-link", &LINK, format!("{} ({})", l.t("ui.link"), k(&["Mod", "K"])), Fmt::Link))
        .child(btn("fmt-wiki", &WIKI, l.t("ui.note_link").into(), Fmt::Wiki))
        .child(sep("sep-2"))
        .child(btn("fmt-bullets", &BULLETS, l.t("ui.bulleted_list").into(), Fmt::Bullet))
        .child(btn("fmt-numbers", &NUMBERS, l.t("ui.numbered_list").into(), Fmt::Number))
        .child(btn("fmt-task", &TASK, l.t("ui.task").into(), Fmt::Task))
        .child(btn("fmt-quote", &QUOTE, l.t("ui.quote").into(), Fmt::Quote))
        .child(btn("fmt-code", &CODE, l.t("ui.code").into(), Fmt::Code))
        .child(btn("fmt-math", &MATH, format!("{} ({})", l.t("ui.latex_math"), k(&["Mod", "Shift", "M"])), Fmt::Math))
        .child(sep("sep-3"))
        .child(icon_button(p, "fmt-image", &IMAGE, 16.0, &format!("{} ({})", l.t("ui.insert_an_image"), k(&["Mod", "Shift", "I"]))).on_press_tx(|s: &mut App, tx| s.pick_image(tx)));
    // Only macOS and Omarchy have dictation that the button can start.
    let bar = match v.s.dictation.kind {
        Some(kind) => bar.child(icon_button(p, "fmt-dictate", &MIC, 16.0, kind.help(l)).on_press_tx(|s: &mut App, tx| s.dictate(tx))),
        None => bar,
    };
    bar.child(sep("sep-4")).child(pin_button(v)).child(lock_button(v))
}

fn crumb(v: V) -> El {
    let p = v.p;
    let s = v.s;
    let active = s.active.clone().unwrap_or_default();
    let dir = md::dir(&active).to_string();
    let style = mono(12.0, 400.0);
    let mut r = row().key("crumb").h(24.0).mb(30.0).gap(6.0).center_y();
    if !dir.is_empty() {
        r = r.child(label(dir, style, p.mute)).child(label("/", style, p.mark));
    }
    match &s.renaming {
        None => r.child(
            row()
                .key("crumb-file")
                .px(5.0)
                .py(2.0)
                .mx(-5.0)
                .radius(5.0)
                .hover(p.hover)
                .role("button")
                .label(v.lang().t("ui.rename_note"))
                .help(v.lang().t("ui.rename_note"))
                .cursor(rune::Cursor::Text)
                .on_press_tx(|s: &mut App, tx| s.start_rename(tx))
                .child(label(md::base(&active), style, p.ink2))
                .child(label(".md", style, p.mark)),
        ),
        Some(edit) => {
            let w = (edit.text.chars().count() as f32 + 1.0).max(8.0) * 12.0 * 0.6 + 10.0;
            r.child(
                row()
                    .key("rename-row")
                    .center_y()
                    .child(
                        el().key("rename-box").w(w).px(5.0).py(2.0).mx(-5.0).radius(5.0).fill(p.soft).child(
                            text_input(edit, style)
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
                    .child(label(".md", style, p.mark).ml(5.0)),
            )
        }
    }
}

fn source(v: V) -> El {
    let p = v.p;
    let s = v.s;
    let doc = s.active_text();
    let style = ed_style(v);
    let edit = s.active.as_ref().and_then(|a| s.edits.get(a));
    // What an input method is composing (dictation, a dead key) is not in the note yet. The
    // text field above is see-through, so the mirror draws it, spliced in at the caret.
    let composed = edit.filter(|e| e.preedit().is_some() && e.text == doc).map(|e| e.display());
    let (doc, composing) = match &composed {
        Some((text, range)) => (text.as_str(), *range),
        None => (doc, None),
    };
    let caret = composing.map_or_else(|| edit.map_or(0, |e| e.focus.min(doc.len())), |(_, end)| end);
    let dim = if v.focus() && s.settings().dim_focus { Some(md::para_range(doc, caret)) } else { None };

    let mut mirror = col().key("hl").w_full().a11y_hidden();
    let mut fence = false;
    let mut math_fence = false;
    // Each line is cached: typing inside a line builds only that line again.
    let theme_id = (v.dark, s.settings().font.clone(), s.settings().size, s.names_gen);
    // A line is a table row only with the lines around it, so the table parts come first.
    let info = s.memo.doc(doc);
    let tables = info.tables();
    // A line of code takes its colours from its whole block, as a comment can span lines.
    let code_lines = info.code();
    let mut start = 0;
    for (i, ln) in doc.split('\n').enumerate() {
        // The part of this line that is being composed.
        let marked = composing.and_then(|(a, b)| {
            let (a, b) = (a.max(start), b.min(start + ln.len()));
            (a < b).then(|| (a - start, b - start))
        });
        start += ln.len() + 1;
        let is_f = !math_fence && md::is_fence(ln);
        let in_code = is_f || fence;
        let is_mf = !in_code && md::is_math_fence(ln);
        let single_math = !in_code && !math_fence && md::single_line_math_block(ln).is_some();
        let in_math = !in_code && (is_mf || math_fence || single_math);
        let opacity = dim.map(|(a, b)| if i < a || i > b { 0.28f32 } else { 1.0 });
        let table = tables.get(i).copied().flatten();
        let code_toks = code_lines.get(&i);
        let version = (ln, code_toks, in_code, is_f, in_math, is_mf, single_math, table, opacity.map(f32::to_bits), marked, &theme_id);
        let names = &s.names;
        mirror = mirror.child(rune::memo(format!("ln-{i}"), version, || {
            let mut line_el;
            if in_code {
                let spans = match code_toks {
                    _ if is_f => vec![Span { color: Some(p.mark), ..Span::new(0, ln.len()) }],
                    Some(toks) => crate::highlight::spans(p, toks),
                    None => Vec::new(),
                };
                line_el = rich(if ln.is_empty() { " ".to_string() } else { ln.to_string() }, underlined(spans, marked, p.ink2)).fill(p.code).color(p.ink2);
            } else if in_math {
                let mut spans = Vec::new();
                if is_mf {
                    spans.push(Span { color: Some(p.mark), ..Span::new(0, ln.len()) });
                } else if single_math {
                    let a = ln.find("$$").unwrap_or(0);
                    let b = ln.rfind("$$").unwrap_or(ln.len());
                    spans.push(Span { color: Some(p.mark), ..Span::new(a, a + 2) });
                    hl_math_inner(p, &ln[a + 2..b], a + 2, None, &mut spans);
                    spans.push(Span { color: Some(p.mark), ..Span::new(b, b + 2) });
                } else {
                    hl_math_inner(p, ln, 0, None, &mut spans);
                }
                line_el = rich(if ln.is_empty() { " ".to_string() } else { ln.to_string() }, underlined(spans, marked, p.ink2)).fill(p.code).color(p.ink2);
            } else {
                let (spans, strikes) = match table {
                    Some(t) => hl_table(p, ln, t, names),
                    None => hl_line(p, ln, names),
                };
                line_el = rich(if ln.is_empty() { " ".to_string() } else { ln.to_string() }, underlined(spans, marked, p.ink)).color(p.ink).span_radius(3.0);
                for (a, b, c) in strikes {
                    line_el = line_el.strike(a, b, Some(c));
                }
            }
            line_el = line_el.font(style).wrap().w_full();
            if let Some(o) = opacity {
                line_el = line_el.opacity(o).opacity_motion(rune::Spring::new(0.2, 0.0));
            }
            line_el
        }));
        if is_f {
            fence = !fence;
        }
        if is_mf {
            math_fence = !math_fence;
        }
    }

    let empty = TextEdit::new("");
    let l = v.lang();
    let input = text_input(edit.unwrap_or(&empty), style)
        .key("editor")
        .pin(Some(0.0), Some(0.0), Some(0.0), Some(0.0))
        .color(Color::TRANSPARENT)
        .caret(p.acc, p.sel_editor)
        .placeholder(l.t("ui.start_writing"), theme::hex("#9a9184"))
        .spellcheck(s.settings().spellcheck)
        .label(l.t("ui.note"))
        .on_edit(|s: &mut App| s.cur_edit())
        .on_input_change(|s: &mut App, tx: &mut Tx| {
            s.after_edit();
            typewriter(s, tx);
        })
        .on_input_paste(|s: &mut App, content, tx| s.paste_content(content, tx))
        .on_input_key(on_editor_key);
    el().key("source").w_full().child(mirror).child(input)
}

/// `spans` with the composed bytes `marked` underlined. A span that crosses an end of them is
/// cut there, so each part keeps its own style.
fn underlined(spans: Vec<Span>, marked: Option<(usize, usize)>, color: Color) -> Vec<Span> {
    let Some((a, b)) = marked else { return spans };
    let (a, b) = (a as u32, b as u32);
    let mut out = Vec::new();
    // The composed bytes that no span styles.
    let mut bare = a;
    let mut sorted = spans;
    sorted.sort_by_key(|s| s.start);
    for span in sorted {
        let cuts = [span.start, a.clamp(span.start, span.end), b.clamp(span.start, span.end), span.end];
        for w in cuts.windows(2).filter(|w| w[0] < w[1]) {
            let mut part = span.clone();
            (part.start, part.end) = (w[0], w[1]);
            if w[0] >= a && w[1] <= b {
                if bare < w[0] {
                    out.push(Span { underline: Some(color), ..Span::new(bare as usize, w[0] as usize) });
                }
                bare = bare.max(w[1]);
                part.underline = Some(color);
            }
            out.push(part);
        }
    }
    if bare < b {
        out.push(Span { underline: Some(color), ..Span::new(bare as usize, b as usize) });
    }
    out.sort_by_key(|s| s.start);
    out
}

/// Numbers the ordered list at the caret again. The caret stays after its item's marker.
fn renumber_at_caret(e: &mut TextEdit) {
    let caret = e.focus;
    let edits = md::renumber(&e.text, e.line_of_byte(caret));
    let shift: isize = edits.iter().filter(|(r, _)| r.start < caret).map(|(r, n)| n.len() as isize - r.len() as isize).sum();
    for (r, n) in edits.into_iter().rev() {
        e.set_selection(r.start, r.end);
        e.insert(&n);
    }
    let c = caret.saturating_add_signed(shift);
    e.set_selection(c, c);
}

/// In focus mode, keeps the line being typed near the middle of the window.
fn typewriter(s: &mut App, tx: &mut Tx) {
    if !(s.focus && s.settings().typewriter) {
        return;
    }
    let text = s.active_text().to_string();
    let caret = s.cur_edit().focus.min(text.len());
    let (line, _) = md::line_col(&text, caret);
    let lh = s.settings().size as f32 * 1.75;
    let vh = s.view_h.get();
    tx.scroll_key_to(format!("ln-{line}"), (vh * 0.42 - lh / 2.0).max(0.0));
}

/// The `[[link]]` around the caret, if any.
pub fn link_at_caret(text: &str, caret: usize) -> Option<String> {
    let (_, ls) = md::line_col(text, caret);
    let le = text[ls..].find('\n').map_or(text.len(), |n| ls + n);
    let line = &text[ls..le];
    let col = caret - ls;
    for (t, r) in md::inline_tokens(line) {
        // `[[cat.png]]` names an image, not a note, so there is no note to open or make.
        if t == Tok::Wiki && col >= r.start && col <= r.end && !md::is_image(&md::link_target(&line[r.start + 2..r.end - 2])) {
            return Some(md::link_target(&line[r.start + 2..r.end - 2]).to_string());
        }
    }
    None
}

pub fn follow_link_at_caret(s: &mut App, tx: &mut Tx) {
    let text = s.active_text().to_string();
    let caret = s.cur_edit().focus.min(text.len());
    if let Some(t) = link_at_caret(&text, caret) {
        s.open_link(&t, tx);
    }
}

/// Keeps the caret's line in view: centred in focus/typewriter mode, or revealed above the
/// floating toolbar otherwise.
fn reveal_caret_line(s: &mut App, tx: &mut Tx) {
    let text = s.active_text().to_string();
    let caret = s.cur_edit().focus.min(text.len());
    let (line, _) = md::line_col(&text, caret);
    if s.focus && s.settings().typewriter {
        let lh = s.settings().size as f32 * 1.75;
        let vh = s.view_h.get();
        tx.scroll_key_to(format!("ln-{line}"), (vh * 0.42 - lh / 2.0).max(0.0));
    } else {
        tx.scroll_into_view_in("hl", format!("ln-{line}"));
    }
}

fn on_editor_key(s: &mut App, ev: &KeyEvent, tx: &mut Tx) -> bool {
    // A caret move that follows a key is not a click (see `App::check_link_click`).
    s.key_moved = true;
    let m = ev.mods;
    match &ev.key {
        // The field would keep Escape, so focus mode and open menus take it here.
        Key::Escape => s.escape(tx),
        Key::Command(c) if (*c == 'b' || *c == 'i') && !m.shift && !m.alt => {
            tx.instant();
            let mk = if *c == 'b' { "**" } else { "*" };
            let e = s.cur_edit();
            let (a, b) = (e.anchor.min(e.focus), e.anchor.max(e.focus));
            let sel = e.text[a..b].to_string();
            e.insert(&format!("{mk}{sel}{mk}"));
            e.set_selection(a + mk.len(), a + mk.len() + sel.len());
            s.after_edit();
            true
        }
        Key::Enter if m.cmd => {
            follow_link_at_caret(s, tx);
            true
        }
        Key::Tab if !m.cmd && !m.alt => {
            if !m.shift {
                tx.instant();
                s.cur_edit().insert("  ");
                s.after_edit();
            }
            true
        }
        Key::Enter if !m.shift && !m.alt => {
            tx.instant();
            let cont = s.settings().continue_lists;
            let e = s.cur_edit();
            if e.anchor == e.focus && cont {
                let pos = e.focus;
                let ls = e.text[..pos].rfind('\n').map_or(0, |i| i + 1);
                let le = e.text[pos..].find('\n').map_or(e.text.len(), |i| pos + i);
                let line = e.text[ls..le].to_string();
                if let Some(l) = md::list_line(&line) {
                    let text_at = match &l.task {
                        Some(t) => t.end + line[t.end..].len() - line[t.end..].trim_start().len(),
                        None => l.after,
                    };
                    if pos - ls >= text_at {
                        if line[text_at..].trim().is_empty() {
                            e.set_selection(ls, le);
                            e.insert("");
                        } else {
                            let mk = match l.number {
                                Some((n, d)) => format!("{}{d}", n + 1),
                                None => line[l.marker.clone()].to_string(),
                            };
                            let spaces = &line[l.marker.end..l.after];
                            let task = if l.task.is_some() { "[ ] " } else { "" };
                            let ins = format!("\n{}{mk}{spaces}{task}", &line[..l.indent]);
                            // The items under the new one move down a number, in the same undo step.
                            e.undo_group(|e| {
                                e.insert(&ins);
                                if l.number.is_some() {
                                    renumber_at_caret(e);
                                }
                            });
                        }
                        s.after_edit();
                        reveal_caret_line(s, tx);
                        return true;
                    }
                }
            }
            s.cur_edit().insert("\n");
            s.after_edit();
            reveal_caret_line(s, tx);
            true
        }
        _ => false,
    }
}

/// Source highlighting for a table line: the pipes and the delimiter row in the marker colour,
/// the header cells bold, and inline Markdown in each cell.
pub fn hl_table(p: &Pal, ln: &str, part: md::TableLine, names: &md::Names) -> (Vec<Span>, Vec<(usize, usize, Color)>) {
    let mut spans = Vec::new();
    let mut strikes = Vec::new();
    if part == md::TableLine::Delim {
        spans.push(Span { color: Some(p.mark), ..Span::new(0, ln.len()) });
        return (spans, strikes);
    }
    for i in md::table_pipes(ln) {
        spans.push(Span { color: Some(p.mark), weight: Some(400.0), ..Span::new(i, i + 1) });
    }
    let base = if part == md::TableLine::Head { Base { weight: Some(600.0), color: Some(p.ink), italic: false, strike: false } } else { Base::default() };
    for r in md::table_cells(ln) {
        hl_inline(p, ln, r, base, names, &mut spans, &mut strikes);
    }
    (spans, strikes)
}

/// Source highlighting for one line: spans and strikethrough ranges, as the design's `hlLine`.
pub fn hl_line(p: &Pal, ln: &str, names: &md::Names) -> (Vec<Span>, Vec<(usize, usize, Color)>) {
    let mut spans = Vec::new();
    let mut strikes = Vec::new();
    let mk = |a: usize, b: usize| Span { color: Some(p.mark), weight: Some(400.0), ..Span::new(a, b) };
    if let Some((_, start)) = md::heading_line(ln) {
        spans.push(Span { color: Some(p.acc.alpha(0.6)), ..Span::new(0, start) });
        let base = Base { weight: Some(600.0), color: Some(p.ink), italic: false, strike: false };
        hl_inline(p, ln, start..ln.len(), base, names, &mut spans, &mut strikes);
        return (spans, strikes);
    }
    if md::is_hr(ln) {
        spans.push(mk(0, ln.len()));
        return (spans, strikes);
    }
    if let Some(q) = md::quote_prefix(ln) {
        spans.push(Span { color: Some(p.acc), ..Span::new(0, q) });
        hl_inline(p, ln, q..ln.len(), Base { weight: None, color: Some(p.ink2), italic: true, strike: false }, names, &mut spans, &mut strikes);
        return (spans, strikes);
    }
    if let Some(l) = md::list_line(ln) {
        spans.push(Span { color: Some(p.acc), ..Span::new(l.marker.start, l.after) });
        let mut base = Base::default();
        let from = match &l.task {
            Some(t) => {
                // The design's box match takes exactly one whitespace character after `]`.
                spans.push(Span { color: Some(if l.done { p.mute } else { p.acc }), ..Span::new(t.start, t.end) });
                if l.done {
                    base = Base { weight: None, color: Some(p.mute), italic: false, strike: true };
                }
                t.end
            }
            None => l.after,
        };
        hl_inline(p, ln, from..ln.len(), base, names, &mut spans, &mut strikes);
        return (spans, strikes);
    }
    hl_inline(p, ln, 0..ln.len(), Base::default(), names, &mut spans, &mut strikes);
    (spans, strikes)
}

#[derive(Clone, Copy, Default)]
struct Base {
    weight: Option<f32>,
    color: Option<Color>,
    italic: bool,
    strike: bool,
}

/// Inline highlighting for the bytes `range` of a line.
fn hl_inline(p: &Pal, ln: &str, range: std::ops::Range<usize>, base: Base, names: &md::Names, spans: &mut Vec<Span>, strikes: &mut Vec<(usize, usize, Color)>) {
    let from = range.start;
    let s = &ln[range];
    let plain = |a: usize, b: usize, spans: &mut Vec<Span>, strikes: &mut Vec<(usize, usize, Color)>| {
        if a >= b {
            return;
        }
        spans.push(Span { weight: base.weight, color: base.color, italic: base.italic, ..Span::new(from + a, from + b) });
        if base.strike {
            strikes.push((from + a, from + b, p.mark));
        }
    };
    let styled = |a: usize, b: usize, sp: Span, spans: &mut Vec<Span>, strikes: &mut Vec<(usize, usize, Color)>| {
        if a >= b {
            return;
        }
        let mut x = Span { start: (from + a) as u32, end: (from + b) as u32, ..sp };
        if x.weight.is_none() {
            x.weight = base.weight;
        }
        if x.color.is_none() {
            x.color = base.color;
        }
        x.italic = x.italic || base.italic;
        spans.push(x);
        if base.strike {
            strikes.push((from + a, from + b, p.mark));
        }
    };
    let mk = |a: usize, b: usize, spans: &mut Vec<Span>| {
        if a < b {
            spans.push(Span { color: Some(p.mark), weight: Some(400.0), ..Span::new(from + a, from + b) });
        }
    };
    let mut last = 0;
    for (t, r) in md::inline_tokens(s) {
        plain(last, r.start, spans, strikes);
        let (a, b) = (r.start, r.end);
        match t {
            Tok::Code => {
                mk(a, a + 1, spans);
                styled(a + 1, b - 1, Span { bg: Some(p.code), color: Some(p.ink2), ..Span::default() }, spans, strikes);
                mk(b - 1, b, spans);
            }
            Tok::Math => {
                let d = if s[a..b].starts_with("$$") { 2 } else { 1 };
                mk(a, a + d, spans);
                hl_math_inner(p, &s[a + d..b - d], from + a + d, Some(p.code), spans);
                mk(b - d, b, spans);
            }
            Tok::Wiki => {
                let inner = &s[a + 2..b - 2];
                let image = md::is_image(&md::link_target(inner));
                let ok = names.resolve(&md::link_target(inner)).is_some();
                mk(a, a + 2, spans);
                // An image embed is no note link: it gets the second ink and no underline.
                let sp = if image {
                    Span { color: Some(p.ink2), ..Span::default() }
                } else {
                    Span { color: Some(if ok { p.acc } else { p.mute }), underline: Some(if ok { p.link_line } else { p.mark }), ..Span::default() }
                };
                styled(a + 2, b - 2, sp, spans, strikes);
                mk(b - 2, b, spans);
            }
            Tok::Bold => {
                mk(a, a + 2, spans);
                styled(a + 2, b - 2, Span { weight: Some(600.0), color: Some(p.ink), ..Span::default() }, spans, strikes);
                mk(b - 2, b, spans);
            }
            Tok::Italic => {
                mk(a, a + 1, spans);
                styled(a + 1, b - 1, Span { italic: true, ..Span::default() }, spans, strikes);
                mk(b - 1, b, spans);
            }
            Tok::Strike => {
                mk(a, a + 2, spans);
                styled(a + 2, b - 2, Span { color: Some(p.mute), ..Span::default() }, spans, strikes);
                strikes.push((from + a + 2, from + b - 2, p.mute));
                mk(b - 2, b, spans);
            }
            Tok::Link => {
                let j = s[a..b].find("](").map_or(b, |j| a + j);
                mk(a, a + 1, spans);
                styled(a + 1, j, Span { color: Some(p.acc), ..Span::default() }, spans, strikes);
                mk(j, b, spans);
            }
            Tok::Tag => {
                styled(a, b, Span { color: Some(p.acc), bg: Some(p.soft), ..Span::default() }, spans, strikes);
            }
        }
        last = b;
    }
    plain(last, s.len(), spans, strikes);
}

/// Highlights LaTeX source inside `$...$` or `$$...$$`: `\commands` in the accent colour,
/// structural punctuation (`{`, `}`, `^`, `_`, `&`) in the marker colour, and the rest in ink2.
fn hl_math_inner(p: &Pal, s: &str, from: usize, bg: Option<Color>, spans: &mut Vec<Span>) {
    let b = s.as_bytes();
    let mut i = 0;
    let mut plain_start = 0;
    let flush = |a: usize, z: usize, spans: &mut Vec<Span>| {
        if a < z {
            spans.push(Span { bg, color: Some(p.ink2), ..Span::new(from + a, from + z) });
        }
    };
    while i < b.len() {
        match b[i] {
            b'\\' => {
                flush(plain_start, i, spans);
                let mut j = i + 1;
                if j < b.len() && b[j].is_ascii_alphabetic() {
                    while j < b.len() && b[j].is_ascii_alphabetic() {
                        j += 1;
                    }
                } else if j < b.len() {
                    j += s[j..].chars().next().map_or(1, char::len_utf8);
                }
                spans.push(Span { bg, color: Some(p.acc), ..Span::new(from + i, from + j) });
                i = j;
                plain_start = j;
            }
            b'{' | b'}' | b'^' | b'_' | b'&' => {
                flush(plain_start, i, spans);
                spans.push(Span { bg, color: Some(p.mark), ..Span::new(from + i, from + i + 1) });
                i += 1;
                plain_start = i;
            }
            _ => {
                i += s[i..].chars().next().map_or(1, char::len_utf8);
            }
        }
    }
    flush(plain_start, s.len(), spans);
}

fn focus_hint(v: V) -> El {
    let p = v.p;
    let wc = v.s.memo.doc(v.s.active_text()).words();
    row()
        .key("focus-hint")
        .pin(Some(0.0), None, Some(0.0), Some(14.0))
        .justify_center()
        .inert()
        .child(super::widgets::padded(v.lang().focus_hint(wc), mono(11.5, 400.0), p.mute, 10.0, 4.0, 0.0).radius(6.0).fill(p.bg))
}

fn no_tab(v: V) -> El {
    let p = v.p;
    let l = v.lang();
    let hints: [(&str, &[&str], fn(&mut App, &mut Tx)); 4] = [
        (l.t("ui.open_a_note"), &["Mod", "O"], |s, tx| s.open_palette(crate::app::PalMode::Files, tx)),
        (l.t("ui.new_note"), &["Mod", "N"], |s, tx| s.new_note(None, tx)),
        (l.t("ui.all_commands"), &["Mod", "P"], |s, tx| s.open_palette(crate::app::PalMode::Commands, tx)),
        (l.t("ui.search"), &["Mod", "Shift", "F"], |s, tx| s.open_search(tx)),
    ];
    let mut c = col().key("hints").w(260.0).gap(12.0);
    for (i, (lbl, keys, run)) in hints.into_iter().enumerate() {
        c = c.child(
            row()
                .key(format!("hint-{i}"))
                .gap(24.0)
                .justify_between()
                .hover_group()
                .role("button")
                .on_press_tx(move |s: &mut App, tx| run(s, tx))
                .child(label(lbl, mono(12.5, 400.0), p.ink2).group_color(p.acc))
                .child(label(k(keys), mono(12.5, 400.0), p.mute)),
        );
    }
    c
}

fn empty_vault(v: V) -> El {
    let p = v.p;
    let l = v.lang();
    let path = v.s.vault.as_ref().map_or(String::new(), |x| crate::store::tilde(&x.path));
    let desc = match l {
        crate::i18n::Lang::En => format!("Notes you write here are saved as plain .md files in {path}."),
        crate::i18n::Lang::It => format!("Le note che scrivi qui vengono salvate come semplici file .md in {path}."),
    };
    col()
        .key("empty-vault")
        .max_w(380.0)
        .gap(14.0)
        .items_start()
        .child(label(l.t("ui.nothing_here_yet"), theme::serif(32.0, 400.0).lh(32.0 * 1.15), p.ink))
        .child(text(md::pretty(&desc)).font(sans(14.0, 400.0).lh(14.0 * 1.6)).color(p.ink2).wrap())
        .child(
            row()
                .key("first-note")
                .h(34.0)
                .mt(6.0)
                .px(14.0)
                .gap(12.0)
                .center_y()
                .radius(8.0)
                .fill(p.button)
                .hover(p.button_hover)
                .role("button")
                .on_press_tx(|s: &mut App, tx| s.new_note(None, tx))
                .child(label(l.t("ui.create_your_first_note"), sans(13.5, 500.0), p.on_acc))
                .child(label(k(&["Mod", "N"]), mono(11.0, 400.0), p.on_acc.alpha(0.8))),
        )
}

#[cfg(test)]
mod tests {
    use rune::{Env, Ime, Key, KeyEvent, Mods, Runtime};

    /// Enter after an item of a numbered list moves the items under it down a number, and one
    /// undo takes the new item and the new numbers back.
    #[test]
    fn enter_numbers_the_list_again() {
        let _env = crate::scroll_tests::ENV.lock().unwrap_or_else(|e| e.into_inner());
        let dir = std::env::temp_dir().join(format!("mark-enter-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        // SAFETY: the ENV lock keeps other tests that read these variables out.
        unsafe {
            std::env::set_var("HOME", &dir);
            std::env::set_var("XDG_CONFIG_HOME", dir.join("cfg"));
            std::env::set_var("XDG_DATA_HOME", dir.join("data"));
        }
        let mut rt = Runtime::new(crate::app::init_sample(), crate::ui::view, (1280.0, 800.0), Env { system_dark: false, scale: 1.0 });
        rt.frame(1.0 / 60.0);
        rt.update(|s, tx| {
            s.mode = crate::app::Mode::Source;
            let a = s.active.clone().unwrap();
            let start = "1. a\n2. b\n3. c\n2. d";
            s.set_text(&a, start.into());
            let e = s.cur_edit();
            e.set_selection(4, 4);
            let enter = KeyEvent { key: Key::Enter, mods: Mods::default() };
            assert!(super::on_editor_key(s, &enter, tx));
            s.cur_edit().insert("x");
            s.after_edit();
            assert_eq!(s.active_text(), "1. a\n2. x\n3. b\n4. c\n5. d");
            // The caret sits after the typed text.
            assert_eq!(s.cur_edit().focus, "1. a\n2. x".len());
            let e = s.cur_edit();
            e.undo();
            assert_eq!(e.text, "1. a\n2. \n3. b\n4. c\n5. d");
            e.undo();
            assert_eq!(e.text, start, "one undo takes the item and the numbers back");
        });
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// Splitting a wrapped paragraph with Enter snaps every mirror line (`ln-*`) to its new Y
    /// immediately on the first frame, without springing or overlapping neighboring lines.
    #[test]
    fn enter_snaps_wrapped_lines_without_overlap() {
        let _env = crate::scroll_tests::ENV.lock().unwrap_or_else(|e| e.into_inner());
        let dir = std::env::temp_dir().join(format!("mark-enter-snap-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        // SAFETY: the ENV lock keeps other tests that read these variables out.
        unsafe {
            std::env::set_var("HOME", &dir);
            std::env::set_var("XDG_CONFIG_HOME", dir.join("cfg"));
            std::env::set_var("XDG_DATA_HOME", dir.join("data"));
        }
        let mut rt = Runtime::new(crate::app::init_sample(), crate::ui::view, (1280.0, 800.0), Env { system_dark: false, scale: 1.0 });
        rt.update(|s, tx| {
            s.mode = crate::app::Mode::Source;
            let a = s.active.clone().unwrap();
            let para = "Software stays fast when it does less, and the simplest way to do less is to keep your work in a format that needs no software at all. A Markdown file is readable in any editor written in the last forty years, and it will be readable in the next forty.\n\n> The best file format is one you could parse with a pencil.";
            s.set_text(&a, para.into());
            let split_at = "Software stays fast ".len();
            s.cur_edit().set_selection(split_at, split_at);
            s.focus_editor(tx);
        });
        for _ in 0..5 {
            rt.frame(1.0 / 60.0);
        }
        rt.key(KeyEvent { key: Key::Enter, mods: Mods::default() });
        rt.frame(1.0 / 60.0);
        let p0 = rt.presented("ln-0").expect("ln-0").0;
        let p1 = rt.presented("ln-1").expect("ln-1").0;
        let p2 = rt.presented("ln-2").expect("ln-2").0;
        let p3 = rt.presented("ln-3").expect("ln-3").0;
        assert!((p1[1] - (p0[1] + p0[3])).abs() < 1.0, "ln-1 sits right under ln-0 on frame 1: p0={p0:?} p1={p1:?}");
        assert!(p2[1] >= p1[1] + p1[3] - 1.0, "ln-1 does not overlap ln-2: p1={p1:?} p2={p2:?}");
        assert!(p3[1] >= p2[1] + p2[3] - 1.0, "ln-2 does not overlap ln-3: p2={p2:?} p3={p3:?}");
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// What the input method composes shows in the mirror before it is in the note.
    #[test]
    fn composition_shows_before_it_is_committed() {
        let _env = crate::scroll_tests::ENV.lock().unwrap_or_else(|e| e.into_inner());
        let dir = std::env::temp_dir().join(format!("mark-preedit-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        // SAFETY: the ENV lock keeps other tests that read these variables out.
        unsafe {
            std::env::set_var("HOME", &dir);
            std::env::set_var("XDG_CONFIG_HOME", dir.join("cfg"));
            std::env::set_var("XDG_DATA_HOME", dir.join("data"));
        }
        let mut rt = Runtime::new(crate::app::init_sample(), crate::ui::view, (1280.0, 800.0), Env { system_dark: false, scale: 1.0 });
        rt.update(|s, tx| {
            s.mode = crate::app::Mode::Source;
            let a = s.active.clone().unwrap();
            s.set_text(&a, "one\n**two** end".into());
            let at = "one\n**two** ".len();
            s.cur_edit().set_selection(at, at);
            s.focus_editor(tx);
        });
        for _ in 0..5 {
            rt.frame(1.0 / 60.0);
        }
        let line = |rt: &Runtime<crate::app::App>| rt.elements().into_iter().find(|e| e.key.as_deref() == Some("ln-1")).and_then(|e| e.text);
        rt.ime(Ime::Preedit("città ".into(), None));
        rt.frame(1.0 / 60.0);
        assert_eq!(line(&rt).as_deref(), Some("**two** città end"));
        rt.update(|s, _| assert_eq!(s.active_text(), "one\n**two** end", "the note waits for the commit"));
        rt.ime(Ime::Preedit(String::new(), None));
        rt.ime(Ime::Commit("città ".into()));
        rt.frame(1.0 / 60.0);
        assert_eq!(line(&rt).as_deref(), Some("**two** città end"));
        rt.update(|s, _| assert_eq!(s.active_text(), "one\n**two** città end"));
        let _ = std::fs::remove_dir_all(&dir);
    }
}
