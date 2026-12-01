//! The preview: a note drawn as a page, as the design's `renderPreview` draws it.

use rune::{Color, El, Family, Link, Span, TextStyle, Tx, col, el, icon, rich, row, text};

use super::V;
use super::widgets::{CHECK, label};
use crate::app::App;
use crate::md::{self, Block, Tok};
use crate::theme::{self, Pal};

struct Look {
    serif: bool,
    size: f32,
    lh: f32,
    family: Family,
    mono: Family,
    /// The mono font's advance, in em.
    mono_w: f32,
    asc: f32,
    desc: f32,
}

impl Look {
    fn body(&self) -> TextStyle {
        TextStyle::new(self.size, 400.0).family(self.family).lh(self.size * self.lh)
    }
    /// Baseline below the top of a line box of this body text.
    fn baseline(&self, size: f32, lh: f32, asc: f32, desc: f32) -> f32 {
        (lh - (asc + desc) * size) / 2.0 + asc * size
    }
}

/// The spans that draw a formula's superscripts and subscripts in text of `size`.
fn script_spans(scripts: &[crate::latex::Script], size: f32) -> Vec<Span> {
    scripts.iter().map(|s| Span { size: Some(size * s.scale), shift: Some(size * s.rise), ..Span::new(s.start, s.end) }).collect()
}

/// Rich text for one block: its string, spans, struck ranges and links.
#[derive(Default)]
struct Rich {
    text: String,
    spans: Vec<Span>,
    strikes: Vec<(usize, usize, Option<Color>)>,
    links: Vec<(std::ops::Range<usize>, String)>,
    /// Superscripts and subscripts, sized once the block's text size is known.
    scripts: Vec<crate::latex::Script>,
    /// The spaces that pad inline code and tags. They show, and a copy leaves them out.
    pads: Vec<std::ops::Range<usize>>,
}

#[derive(Clone, Copy, Default)]
struct Ctx {
    bold: bool,
    italic: bool,
}

impl Rich {
    fn push(&mut self, s: &str, cx: Ctx, color: Option<Color>) {
        let a = self.text.len();
        self.text.push_str(s);
        let b = self.text.len();
        if a < b && (cx.bold || cx.italic || color.is_some()) {
            self.spans.push(Span { weight: cx.bold.then_some(600.0), italic: cx.italic, color, ..Span::new(a, b) });
        }
    }

    /// The design's `inl()`: inline Markdown to styled runs.
    fn inline(&mut self, s: &str, cx: Ctx, p: &Pal, look: &Look, names: &md::Names, base_color: Option<Color>) {
        let mut last = 0;
        for (t, r) in md::inline_tokens(s) {
            // `![alt](src)` inside a sentence shows its alt text. Lines of images are blocks.
            let image = t == Tok::Link && r.start > last && s[..r.start].ends_with('!');
            let pre_end = if image { r.start - 1 } else { r.start };
            if pre_end > last {
                self.push(&s[last..pre_end], cx, base_color);
            }
            let tok = &s[r.clone()];
            match t {
                Tok::Code => {
                    // `padding: .12em .38em` at .8em: the background grows by the vertical
                    // padding, and spaces sized to the rest of the horizontal padding take room.
                    let size = look.size * 0.8;
                    self.chip(&tok[1..tok.len() - 1], size, look.mono_w, 0.12 * size, 0.38 * size, base_color, p.code);
                }
                Tok::Math => {
                    let rendered = crate::latex::render(md::strip_math_delims(tok));
                    let a = self.text.len();
                    self.text.push_str(&rendered.text);
                    self.scripts.extend(rendered.scripts.iter().map(|s| crate::latex::Script { start: s.start + a, end: s.end + a, ..*s }));
                    let b = self.text.len();
                    if a < b {
                        self.spans.push(Span {
                            weight: cx.bold.then_some(600.0),
                            italic: true,
                            color: base_color.or(Some(p.ink)),
                            ..Span::new(a, b)
                        });
                    }
                }
                Tok::Wiki => {
                    let inner = &tok[2..tok.len() - 2];
                    let mut parts = inner.splitn(2, '|');
                    let target = parts.next().unwrap_or("").replace('\u{a0}', " ");
                    let alias = parts.next();
                    let shown = alias.unwrap_or(&target).trim().to_string();
                    let ok = names.resolve(&target).is_some();
                    let a = self.text.len();
                    self.text.push_str(&shown);
                    let b = self.text.len();
                    self.spans.push(Span {
                        weight: cx.bold.then_some(600.0),
                        italic: cx.italic,
                        color: Some(if ok { p.acc } else { p.mute }),
                        underline: Some(if ok { p.link_line } else { p.mark }),
                        ..Span::new(a, b)
                    });
                    self.links.push((a..b, format!("wiki:{}", target.trim())));
                }
                Tok::Bold => self.inline(&tok[2..tok.len() - 2], Ctx { bold: true, ..cx }, p, look, names, base_color),
                Tok::Italic => self.inline(&tok[1..tok.len() - 1], Ctx { italic: true, ..cx }, p, look, names, base_color),
                Tok::Strike => {
                    let a = self.text.len();
                    self.push(&tok[2..tok.len() - 2], cx, Some(p.mute));
                    let b = self.text.len();
                    self.strikes.push((a, b, Some(p.mute)));
                }
                Tok::Link if image => {
                    let j = tok.find("](").unwrap_or(tok.len());
                    let a = self.text.len();
                    self.text.push_str(if j > 1 { &tok[1..j] } else { "image" });
                    let b = self.text.len();
                    self.spans.push(Span { color: Some(p.mute), italic: true, ..Span::new(a, b) });
                }
                Tok::Link => {
                    let j = tok.find("](").unwrap_or(tok.len());
                    let url = tok[j + 2..tok.len() - 1].to_string();
                    let a = self.text.len();
                    self.text.push_str(&tok[1..j]);
                    let b = self.text.len();
                    self.spans.push(Span { color: Some(p.acc), underline: Some(p.acc), weight: cx.bold.then_some(600.0), italic: cx.italic, ..Span::new(a, b) });
                    self.links.push((a..b, format!("url:{url}")));
                }
                Tok::Tag => {
                    let size = look.size * 0.72;
                    let a = self.text.len();
                    self.chip(tok, size, look.mono_w, 0.18 * size, 0.45 * size, Some(p.acc), p.soft);
                    let b = self.text.len();
                    self.links.push((a..b, format!("tag:{}", &tok[1..])));
                }
            }
            last = r.end;
        }
        if last < s.len() {
            self.push(&s[last..], cx, base_color);
        }
    }

    /// A run with a padded background, as CSS draws inline code and tags.
    fn chip(&mut self, t: &str, size: f32, mono_w: f32, pad_y: f32, pad_x: f32, color: Option<Color>, bg: Color) {
        // A mono space is `mono_w` em wide, so a space at this size is exactly the padding left
        // over after the background's own outset.
        let side = (pad_x - pad_y).max(0.0);
        let space = side / mono_w;
        let a = self.text.len();
        self.text.push(' ');
        let b = self.text.len();
        self.text.push_str(t);
        let c = self.text.len();
        self.text.push(' ');
        let d = self.text.len();
        self.pads.extend([a..b, c..d]);
        if space > 0.5 {
            self.spans.push(Span { mono: true, size: Some(space), bg: Some(bg), bg_pad: pad_y, ..Span::new(a, b) });
            self.spans.push(Span { mono: true, size: Some(space), bg: Some(bg), bg_pad: pad_y, ..Span::new(c, d) });
        }
        self.spans.push(Span { mono: true, size: Some(size), color, bg: Some(bg), bg_pad: pad_y, ..Span::new(b, c) });
    }

    fn el(self, p: &Pal, style: TextStyle, color: Color) -> El {
        let mut spans = self.spans;
        spans.extend(script_spans(&self.scripts, style.size));
        let mut e = rich(if self.text.is_empty() { " ".to_string() } else { self.text }, spans).font(style).color(color).wrap().span_radius(4.0);
        for (a, b, c) in self.strikes {
            e = e.strike(a, b, c);
        }
        for (r, id) in self.links {
            e = e.link(Link::new(r, id));
        }
        for r in self.pads {
            e = e.uncopied(r);
        }
        selectable(p, e.on_link(on_link))
    }
}

/// Text of the preview that a drag selects and Mod+C copies. The preview is one selection
/// group, so a drag runs from one block into the next.
fn selectable(p: &Pal, e: El) -> El {
    e.selectable(true).selection_color(p.sel_editor)
}

fn on_link(s: &mut App, id: &str, tx: &mut Tx) {
    if let Some(t) = id.strip_prefix("wiki:") {
        s.open_link(t, tx);
    } else if let Some(t) = id.strip_prefix("tag:") {
        s.search_tag(t);
    } else if let Some(u) = id.strip_prefix("url:") {
        if let Err(e) = tx.open_url(u) {
            s.notice = Some(match s.lang() {
                crate::i18n::Lang::En => format!("Could not open {u}: {e}"),
                crate::i18n::Lang::It => format!("Impossibile aprire {u}: {e}"),
            });
        }
    }
}

pub fn preview(v: V) -> El {
    let p = v.p;
    let s = v.s;
    let set = s.settings();
    let serif = set.preview_font == "serif";
    let size = set.size as f32 + if serif { 3.0 } else { 1.0 };
    let look = Look {
        serif,
        size,
        lh: if serif { 1.62 } else { 1.65 },
        family: if serif { theme::SERIF } else { theme::SANS },
        mono: theme::editor_font(&set.font).family,
        mono_w: 0.6,
        asc: if serif { 0.735 } else { 0.97 },
        desc: if serif { 0.265 } else { 0.25 },
    };
    let em = size;
    let names = &s.names;
    let doc = s.memo.doc(s.active_text());
    // What a block's text looks like depends on these, besides the block itself. The window's
    // scale and appearance join each memo by themselves.
    let context = (v.p as *const Pal as usize, s.names_gen, set.size, set.font.as_str(), serif);
    // Collapsed top margin left after the breadcrumb's 30 px bottom margin.
    let mut prev_mb: f32 = if v.focus() { 0.0 } else { 30.0 };
    let mut first = true;
    let mut out = col()
        .key("preview")
        .w_full()
        .selection_group(true)
        // The no-break spaces that keep short words together on a line copy as plain spaces.
        .selection_copy(|sel| Some(sel.text().replace('\u{a0}', " ")));
    for b in doc.blocks() {
        let (mt, mb, el_) = match text_block_line(b) {
            // A block of text builds again only when it or its context changes: scrolling and
            // hovering reuse it as it was. Its margins are kept beside it.
            Some(line) => {
                let version = version_of(&(b, context));
                let el_ = rune::memo(format!("pv-{line}"), version, || {
                    let (mt, mb, e) = block(v, &look, names, b.clone());
                    s.memo.set_margins(version, (mt, mb));
                    e
                });
                let (mt, mb) = s.memo.margins(version).unwrap_or_else(|| {
                    let (mt, mb, _) = block(v, &look, names, b.clone());
                    (mt, mb)
                });
                (mt, mb, el_)
            }
            // Images, diagrams and tag lines read state that arrives later: they build each time.
            None => block(v, &look, names, b.clone()),
        };
        let gap = if first { (mt - prev_mb).max(0.0) } else { mt.max(prev_mb) };
        first = false;
        out = out.child(el_.mt(gap));
        prev_mb = mb;
    }
    let _ = (em, p);
    out
}

/// A hash of everything a memo depends on.
fn version_of(v: &impl std::hash::Hash) -> u64 {
    use std::hash::Hasher;
    let mut h = std::collections::hash_map::DefaultHasher::new();
    v.hash(&mut h);
    h.finish()
}

/// The line of a block whose look depends only on its text and the context, so it can be kept
/// between frames. None for blocks that show state loaded later, and for a rule, which is cheap.
fn text_block_line(b: &Block) -> Option<usize> {
    match b {
        Block::Pre { line, .. } | Block::Math { line, .. } | Block::Heading { line, .. } | Block::Quote { line, .. } | Block::List { line, .. } | Block::Table { line, .. } => Some(*line),
        Block::Para { line, text } if !is_tag_line(text) => Some(*line),
        Block::Para { .. } | Block::Image { .. } | Block::Mermaid { .. } | Block::Rule => None,
    }
}

/// One block with its CSS top and bottom margins (collapsed by the caller).
fn block(v: V, look: &Look, names: &md::Names, b: Block) -> (f32, f32, El) {
    let p = v.p;
    let em = look.size;
    let body = look.body();
    match b {
        Block::Image { line, images } => {
            let mut c = col().key(format!("pv-{line}")).w_full().gap(em * 0.6);
            for (i, img) in images.iter().enumerate() {
                c = c.child(picture(v, img, look).key(format!("img-{i}")));
            }
            (em * 0.4, em * 0.95, c)
        }
        Block::Pre { line, lang, text: t } => (em * 1.2, em * 1.3, source_block(p, look, &lang, t).key(format!("pv-{line}"))),
        Block::Mermaid { line, text: t } => (em * 1.2, em * 1.3, diagram(v, look, t).key(format!("pv-{line}"))),
        Block::Math { line, text: t } => {
            let rendered = crate::latex::render(&t);
            let size = (em * 1.12).round();
            let style = TextStyle::new(size, 400.0).family(theme::SERIF).lh(size * 1.55).italic();
            let mut inner = col().key("math-lines").items_center().py(14.0).px(20.0).gap(4.0);
            for ln in rendered.lines() {
                let spans = script_spans(&ln.scripts, size);
                let shown = if ln.text.is_empty() { " ".to_string() } else { ln.text };
                let t = if spans.is_empty() { text(shown) } else { rich(shown, spans) };
                inner = inner.child(selectable(p, t.font(style).color(p.ink)));
            }
            let e = col().key(format!("pv-{line}")).w_full().radius(8.0).fill(p.code).scroll_x().items_center().child(inner);
            (em * 1.1, em * 1.2, e)
        }
        Block::Heading { line, level, index, text: t } => {
            let (k, lh, w, mt, mb, track) = match level {
                1 => (1.72, 1.15, if look.serif { 500.0 } else { 600.0 }, 0.0, 0.7, -0.012),
                2 => (1.3, 1.25, 600.0, 1.7, 0.55, 0.0),
                _ => (1.08, 1.3, 600.0, 1.5, 0.45, 0.0),
            };
            let size = em * k;
            let style = TextStyle::new(size, w).family(look.family).lh(size * lh).tracking(size * track);
            let mut r = Rich::default();
            r.inline(&t, Ctx::default(), p, look, names, None);
            let e = r.el(p, style, p.ink).copy_breaks(2, 2).key(format!("pv-{line}")).w_full().role("heading").level(level as u32).label(t.clone());
            let _ = index;
            (size * mt, size * mb, e)
        }
        Block::Rule => (em * 2.2, em * 2.2, el().h(1.0).w_full().fill(p.line)),
        Block::Quote { line, text: t } => {
            let mut r = Rich::default();
            r.inline(&md::pretty(&t), Ctx { italic: true, bold: false }, p, look, names, None);
            let e = el()
                .key(format!("pv-{line}"))
                .w_full()
                .pt(em * 0.1)
                .pb(em * 0.1)
                .pl(em * 1.1 + 2.0)
                .border_sides([0.0, 0.0, 0.0, 2.0], p.mark)
                .child(r.el(p, body.italic(), p.ink2).copy_breaks(2, 2).w_full());
            (em * 1.3, em * 1.3, e)
        }
        Block::List { line, items } => {
            let mut c = col().key(format!("pv-{line}")).w_full().role("list");
            let gap = em * 0.25;
            let text_base = look.baseline(em, em * look.lh, look.asc, look.desc);
            let count = items.len();
            for (i, it) in items.into_iter().enumerate() {
                let prefix = {
                    let indent = " ".repeat(it.indent);
                    if it.task {
                        format!("{indent}- [{}] ", if it.done { 'x' } else { ' ' })
                    } else if it.marker.as_bytes()[0].is_ascii_digit() {
                        format!("{indent}{} ", it.marker)
                    } else {
                        format!("{indent}- ")
                    }
                };
                // A blank line sets the list apart, and its items follow one another.
                let breaks = (if i == 0 { 2 } else { 1 }, if i + 1 == count { 2 } else { 1 });
                let mut r = Rich::default();
                let base_color = if it.done { Some(p.mute) } else { None };
                r.inline(&md::pretty(&it.text), Ctx::default(), p, look, names, base_color);
                let n = r.text.len();
                let mut te = r.el(p, body, p.ink).copy_prefix(prefix).copy_breaks(breaks.0, breaks.1).grow(1.0).shrink().min_w(0.0);
                if it.done {
                    te = te.strike(0, n, Some(p.mark));
                }
                let marker = if it.task {
                    let sz = em * 0.85;
                    let top = text_base - sz + em * 0.1;
                    let line_no = it.line;
                    let mut bx = row()
                        .key("box")
                        .size(sz, sz)
                        .mt(top)
                        .center()
                        .radius(3.0)
                        .border(1.5, if it.done { p.acc } else { p.mark })
                        .role("checkbox")
                        .checked(it.done)
                        .cursor(rune::Cursor::Pointer)
                        .on_press(move |s: &mut App| s.toggle_task(line_no));
                    if it.done {
                        bx = bx.fill(p.acc).child(icon(&CHECK, 9.0).color(p.on_acc));
                    }
                    bx
                } else if it.marker.as_bytes()[0].is_ascii_digit() {
                    let ns = em * 0.78;
                    let nlh = ns * look.lh;
                    let shift = text_base - look.baseline(ns, nlh, 1.025, 0.275);
                    el().key("num").min_w(ns * 1.3).mt(shift).child(text(it.marker.clone()).font(TextStyle::new(ns, 400.0).family(look.mono).lh(nlh)).color(p.mute))
                } else {
                    row().key("bullet").w(em).justify_center().child(text("•").font(body).color(p.acc))
                };
                let li = row()
                    .key(format!("li-{}", it.line))
                    .w_full()
                    .gap(em * 0.65)
                    .ml((it.indent / 2) as f32 * 1.5 * em)
                    .mt(if i == 0 { 0.0 } else { gap })
                    .child(marker)
                    .child(te);
                c = c.child(li);
            }
            (gap, em, c)
        }
        Block::Table { line, align, head, rows } => (em * 1.2, em * 1.3, table(v, look, names, line, &align, &head, &rows)),
        Block::Para { line, text: t } if is_tag_line(&t) => (0.0, em * 0.95, tag_line(v, look, line, &t)),
        Block::Para { line, text: t } => {
            let mut r = Rich::default();
            r.inline(&md::pretty(&t), Ctx::default(), p, look, names, None);
            (0.0, em * 0.95, r.el(p, body, p.ink).copy_breaks(2, 2).key(format!("pv-{line}")).w_full())
        }
    }
}

/// A browser's automatic table layout: each column at its widest content when all of it fits,
/// between its narrowest and widest when only the narrowest fits, and at its narrowest otherwise.
fn auto_layout(natural: &[f32], fit: &[f32], avail: f32) -> Vec<f32> {
    let (widest, narrowest): (f32, f32) = (natural.iter().sum(), fit.iter().sum());
    if widest <= avail {
        return natural.to_vec();
    }
    if narrowest >= avail || widest <= narrowest {
        return fit.to_vec();
    }
    let k = (avail - narrowest) / (widest - narrowest);
    natural.iter().zip(fit).map(|(w, f)| f + (w - f).max(0.0) * k).collect()
}

/// A table: a rule under the header and between the rows, and no lines between the columns.
/// The columns share the text width as a browser shares it, and a table that is too wide
/// scrolls sideways.
fn table(v: V, look: &Look, names: &md::Names, line: usize, align: &[md::Align], head: &[String], rows: &[Vec<String>]) -> El {
    let p = v.p;
    let em = look.size;
    let size = em * 0.9;
    let body = TextStyle::new(size, 400.0).family(look.family).lh(size * 1.5).features("'tnum' 1");
    let bold = TextStyle { weight: 600.0, ..body };
    let n = align.len();
    let (pad_x, pad_y) = (em * 0.75, em * 0.45);
    // The first and last columns line up with the text above and below the table.
    let pl = |j: usize| if j == 0 { 0.0 } else { pad_x };
    let pr = |j: usize| if j + 1 == n { 0.0 } else { pad_x };
    let cell = |t: &str| {
        let mut r = Rich::default();
        r.inline(t, Ctx::default(), p, look, names, None);
        r
    };
    let head: Vec<Rich> = head.iter().map(|t| cell(t)).collect();
    let rows: Vec<Vec<Rich>> = rows.iter().map(|r| r.iter().map(|t| cell(t)).collect()).collect();
    // Each column's widest content on one line, and its longest word. A point more keeps a
    // cell at its widest from wrapping its last word.
    let mut natural: Vec<f32> = (0..n).map(|j| pl(j) + pr(j)).collect();
    let mut fit = natural.clone();
    for (cells, style) in std::iter::once((&head, bold)).chain(rows.iter().map(|r| (r, body))) {
        for (j, r) in cells.iter().enumerate().filter(|(_, r)| !r.text.is_empty()) {
            let (min, max) = rune::text::content_widths(&r.text, &r.spans, style);
            natural[j] = natural[j].max(max + 1.0 + pl(j) + pr(j));
            fit[j] = fit[j].max(min + 1.0 + pl(j) + pr(j));
        }
    }
    // The text width from the last layout. Before the first layout, the readable width.
    let key = format!("pv-{line}");
    let avail = rune::memo::layout_with(&key, |r| r[2].floor()).unwrap_or(em * 0.6 * 72.0);
    let widths = auto_layout(&natural, &fit, avail);
    let row_el = |key: String, cells: Vec<Rich>, style: TextStyle, color: Color, role: &'static str, breaks: (u8, u8)| {
        let mut r = row().key(key).role("row");
        for (j, c) in cells.into_iter().enumerate() {
            let a = match align[j] {
                md::Align::Left => rune::Align::Start,
                md::Align::Center => rune::Align::Center,
                md::Align::Right => rune::Align::End,
            };
            r = r.child(col().key(format!("c{j}")).w(widths[j]).pl(pl(j)).pr(pr(j)).py(pad_y).role(role).child(c.el(p, style, color).copy_breaks(breaks.0, breaks.1).align(a).w_full()));
        }
        r
    };
    let rule = |key: String, color: Color| el().key(key).h(1.0).w_full().fill(color).a11y_hidden();
    let last = rows.len();
    let head_breaks = (2, if last == 0 { 2 } else { 1 });
    let mut t = col().key("table").role("table").w(widths.iter().sum()).child(row_el("head".into(), head, bold, p.ink, "columnheader", head_breaks)).child(rule("rule-head".into(), p.mark));
    for (i, cells) in rows.into_iter().enumerate() {
        t = t.child(row_el(format!("r{i}"), cells, body, p.ink, "cell", (1, if i + 1 == last { 2 } else { 1 })));
        if i + 1 < last {
            t = t.child(rule(format!("rule-{i}"), p.line));
        }
    }
    // The right edge fades while columns are hidden past it.
    col().key(key).w_full().scroll_x().scroll_edge_fade(32.0).child(t)
}

/// The source of a code block, in the colours of its language. It scrolls sideways.
fn source_block(p: &Pal, look: &Look, lang: &str, t: String) -> El {
    let em = look.size;
    let style = TextStyle::new((em * 0.74).round(), 400.0).family(look.mono).lh((em * 0.74).round() * 1.65);
    let spans = crate::highlight::spans(p, &crate::highlight::tokens(lang, &t));
    let shown = if t.is_empty() { " ".into() } else { t };
    let code = if spans.is_empty() { text(shown) } else { rich(shown, spans) };
    let code = selectable(p, code.font(style).color(p.ink2)).copy_breaks(2, 2);
    el().w_full().radius(8.0).fill(p.code).scroll_x().child(el().py(14.0).px(18.0).child(code))
}

/// A Mermaid diagram at its own size, or narrower to fit the column. One that can't be drawn
/// shows why, above its source.
fn diagram(v: V, look: &Look, source: String) -> El {
    let p = v.p;
    let l = v.lang();
    let alt = l.t("ui.mermaid_diagram");
    match v.s.diagrams.get(&source, crate::mermaid::Colors::of(p), theme::scale()) {
        crate::mermaid::Diagram::Ready(image, [w, h]) => {
            // The box has the diagram's shape before its pixels arrive, so nothing below moves.
            let pic = el().pixels(image.pixels()).w_full().max_w(w).aspect_ratio(w / h).role("img").label(alt).help(source);
            row().w_full().justify_center().child(pic)
        }
        crate::mermaid::Diagram::Drawing => el().w_full().h(look.size * 8.0).radius(8.0).fill(p.code).role("img").label(alt),
        crate::mermaid::Diagram::Failed(e) => {
            let msg = match l {
                crate::i18n::Lang::En => format!("Could not draw the diagram: {e}"),
                crate::i18n::Lang::It => format!("Impossibile disegnare il diagramma: {e}"),
            };
            col()
                .w_full()
                .gap(8.0)
                .child(label(msg, theme::sans(look.size * 0.8, 400.0), p.err).wrap().w_full())
                .child(source_block(p, look, "", source))
        }
    }
}

/// One image at its own size, or narrower to fit the column. A box holds its place while it
/// loads, and a line says so when there is no file.
fn picture(v: V, img: &md::Img, look: &Look) -> El {
    let p = v.p;
    let s = v.s;
    let note = |msg: String| {
        row()
            .w_full()
            .px(14.0)
            .py(10.0)
            .radius(6.0)
            .fill(p.code)
            .child(label(msg, theme::sans(look.size * 0.8, 400.0), p.mute).wrap().grow(1.0).shrink())
    };
    let l = v.lang();
    let handle = match s.image_source(img) {
        crate::images::Source::File(path) => s.images.file(&path).map(Ok),
        crate::images::Source::Url(url) => match s.images.remote(&url) {
            crate::images::Remote::Ready(i) => Some(Ok(i)),
            crate::images::Remote::Loading => None,
            crate::images::Remote::Failed(e) => Some(Err(match l {
                crate::i18n::Lang::En => format!("Could not load {url}: {e}"),
                crate::i18n::Lang::It => format!("Impossibile caricare {url}: {e}"),
            })),
        },
        crate::images::Source::Missing(src) => Some(Err(match l {
            crate::i18n::Lang::En => format!("No image at {src}"),
            crate::i18n::Lang::It => format!("Nessuna immagine in {src}"),
        })),
    };
    let alt = if img.alt.is_empty() { l.t("ui.image").to_string() } else { img.alt.clone() };
    match handle {
        Some(Ok(i)) if i.error().is_some() => {
            let err = i.error().map_or("", |e| e.0.as_str());
            note(match l {
                crate::i18n::Lang::En => format!("Could not show {}: {err}", img.src),
                crate::i18n::Lang::It => format!("Impossibile mostrare {}: {err}", img.src),
            })
        }
        Some(Ok(i)) => {
            // A pending image paints when its pixels arrive. Its own width caps the picture.
            let mut pic = el().pixels(i.pixels()).w_full().radius(6.0).clip_rounded(6.0).role("img").label(alt.clone()).help(alt);
            if let Some([w, _]) = i.size() {
                pic = pic.max_w(w as f32);
            }
            row().w_full().child(pic)
        }
        Some(Err(msg)) => note(msg),
        _ => el().w_full().h(look.size * 6.0).radius(6.0).fill(p.code).role("img").label(alt),
    }
}

/// A paragraph of nothing but `#tags`.
fn is_tag_line(t: &str) -> bool {
    let words: Vec<&str> = t.split_whitespace().collect();
    !words.is_empty() && words.iter().all(|w| md::inline_tokens(w).first().is_some_and(|(k, r)| *k == Tok::Tag && r.start == 0 && r.end == w.len()))
}

/// Tags drawn as chips with CSS's exact padding, on the paragraph's baseline.
fn tag_line(v: V, look: &Look, line: usize, t: &str) -> El {
    let p = v.p;
    let em = look.size;
    let lh = em * look.lh;
    let (a, d) = (theme::px(look.asc * em), theme::px(look.desc * em));
    let base = (lh - a - d) / 2.0 + a;
    let size = em * 0.72;
    let (ma, md_) = theme::metrics(look.mono);
    let (ca, cd) = (theme::px(ma * size), theme::px(md_ * size));
    let pad_y = 0.18 * size;
    let space = em * 0.25;
    let mut r = row().key(format!("pv-{line}")).w_full().h(lh).flex_wrap().gap(space).items_start();
    for (i, w) in t.split_whitespace().enumerate() {
        let tag = w[1..].to_string();
        r = r.child(
            row()
                .key(format!("tag-{i}"))
                .mt(base - ca - pad_y)
                .py(pad_y)
                .px(0.45 * size)
                .radius(4.0)
                .fill(p.soft)
                .cursor(rune::Cursor::Pointer)
                .role("link")
                .label(w.to_string())
                .on_press(move |s: &mut App| s.search_tag(&tag))
                .child(selectable(p, text(w).font(TextStyle::new(size, 400.0).family(look.mono).lh(ca + cd)).color(p.acc))),
        );
    }
    r
}


