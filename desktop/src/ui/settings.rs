//! The settings sheet.

use rune::{Color, El, ScrollSpec, Tx, col, el, icon, row, text};

use super::V;
use super::widgets::{CLOSE_THIN, label, outline_button, seg, settings_seg, switch};
use super::{settings_mcp, settings_sync};
use crate::app::{App, SECS, Sec};
use crate::keys::{k, mod_click_lang};
use crate::theme::{self, EDITOR_FONTS, mono, sans};

pub fn settings(v: V) -> El {
    let p = v.p;
    let s = v.s;
    let l = v.lang();
    let mut nav = col()
        .key("set-nav")
        .w(190.0)
        .h_full()
        .gap(2.0)
        .py(18.0)
        .px(10.0)
        .fill(p.side)
        .child(text(l.pick("settings", "impostazioni")).font(mono(11.0, 400.0)).color(p.mute).px(10.0).pb(10.0));
    for (id, key_lbl) in SECS {
        let on = s.set_sec == id;
        let lbl = l.section_label(id);
        let mut tab = row().key(format!("nav-{key_lbl}"));
        // The open section's tab takes the focus, so no text field shows a caret unasked.
        if on {
            tab = tab.focusable(true).autofocus();
        }
        nav = nav.child(
            tab
                .h(30.0)
                .px(10.0)
                .center_y()
                .radius(6.0)
                .fill(if on { p.act } else { Color::TRANSPARENT })
                .hover_group()
                .role("tab")
                .on_press(move |s: &mut App| s.set_sec = id)
                .child(label(lbl, sans(13.5, if on { 500.0 } else { 400.0 }), if on { p.ink } else { p.ink2 }).group_color(p.ink)),
        );
    }
    let key_title = SECS.iter().find(|x| x.0 == s.set_sec).map_or("", |x| x.1);
    let title = l.section_label(s.set_sec);
    let close_lbl = l.pick("Close", "Chiudi");
    let head = row()
        .key("set-head")
        .h(58.0)
        .w_full()
        .pl(32.0)
        .pr(16.0)
        .center_y()
        .justify_between()
        .child(label(title, sans(17.0, 600.0), p.ink))
        .child(
            row()
                .key("set-close")
                .size(28.0, 28.0)
                .center()
                .radius(6.0)
                .hover(p.hover)
                .hover_group()
                .label(close_lbl)
                .help(close_lbl)
                .on_press(|s: &mut App| s.settings_open = false)
                .child(icon(&CLOSE_THIN, 10.0).color(p.mute).group_color(p.ink)),
        );
    let body = match s.set_sec {
        Sec::Appearance => appearance(v),
        Sec::Editor => editor(v),
        Sec::Files => files(v),
        Sec::Sync => settings_sync::sync(v),
        Sec::Mcp => settings_mcp::mcp(v),
        Sec::Keys => keys(v),
    };
    let content = col()
        .key("set-content")
        .grow(1.0)
        .min_w(0.0)
        .h_full()
        .child(head)
        .child(col().key("set-scroll").grow(1.0).min_h(0.0).w_full().scroll(ScrollSpec { stick_bottom: false }).child(col().key(format!("set-body-{key_title}")).w_full().px(32.0).pb(28.0).child(body)));
    let [a, b] = theme::settings_shadows();
    // The shadow sits on an outer box: a rounded clip would cut it off.
    let panel = el()
        .key("settings-frame")
        .w_full()
        .max_w(780.0)
        .h(580.0f32.min(v.vh - 48.0))
        .radius(12.0)
        .fill(p.bg)
        .box_shadow(a)
        .box_shadow(b)
        .child(
            row()
                .key("settings")
                .w_full()
                .h_full()
                .radius(12.0)
                .clip_rounded(12.0)
                .role("dialog")
                .label(l.pick("Settings", "Impostazioni"))
                .modal(true, |s: &mut App| s.settings_open = false)
                .child(nav)
                .child(content),
        );
    col()
        .key("set-layer")
        .pin(Some(0.0), Some(0.0), Some(0.0), Some(0.0))
        .paint_order(40)
        .fill(p.scrim_settings)
        .padding(24.0)
        .center()
        .child(panel)
}

/// The width of the settings body, for grids that fit columns to it.
pub fn body_width(v: V) -> f32 {
    (v.vw - 48.0).min(780.0) - 190.0 - 64.0
}

/// A settings row: a title and description on the left, a control on the right.
pub fn row_(v: V, key: &str, title: &str, desc: Option<&str>, control: El) -> El {
    let p = v.p;
    let mut left = col().key("text").grow(1.0).shrink().min_w(0.0).child(label(title, sans(14.0, 500.0), p.ink));
    if let Some(d) = desc {
        left = left.child(desc_text(v, d));
    }
    row().key(key).w_full().gap(24.0).py(16.0).center_y().border_sides([1.0, 0.0, 0.0, 0.0], p.line).border_layout().child(left).child(control)
}

pub fn desc_text(v: V, d: &str) -> El {
    text(d).font(sans(12.5, 400.0).lh(12.5 * 1.45)).color(v.p.mute).wrap().mt(3.0).w_full()
}

/// A block with a title and description over its own content.
pub fn block(v: V, key: &str, title: &str, desc: Option<&str>) -> El {
    let p = v.p;
    let mut c = col().key(key).w_full().py(16.0).border_sides([1.0, 0.0, 0.0, 0.0], p.line).border_layout().child(label(title, sans(14.0, 500.0), p.ink));
    if let Some(d) = desc {
        c = c.child(desc_text(v, d));
    }
    c
}

fn appearance(v: V) -> El {
    let l = v.lang();
    let set = v.s.settings();
    let lang_cur = match set.language.as_str() {
        "en" => "en",
        "it" => "it",
        _ => "auto",
    };
    let lang_seg = |id: &'static str, lbl: &str| seg(lbl, lang_cur == id, move |s, _| s.settings_mut().language = id.into());
    let theme_seg = |id: &'static str, lbl: &str| seg(lbl, set.theme == id, move |s, _| s.set_theme(id));
    let prev = |id: &'static str, lbl: &str| seg(lbl, set.preview_font == id, move |s, _| s.settings_mut().preview_font = id.into());
    let mode_desc = if theme::omarchy().is_some() {
        l.pick(
            "Match system follows the light or dark mode of your Omarchy theme.",
            "Sistema segue la modalità chiara o scura del tuo tema Omarchy.",
        )
    } else {
        l.pick(
            "Match system follows the light or dark setting of your OS.",
            "Sistema segue l'impostazione chiara o scura del sistema operativo.",
        )
    };
    col()
        .key("appearance")
        .w_full()
        .child(row_(
            v,
            "language",
            l.pick("Language", "Lingua"),
            Some(l.pick("System uses your OS language.", "Sistema usa la lingua del sistema operativo.")),
            settings_seg(v.p, "lang-seg", vec![lang_seg("auto", l.pick("System", "Sistema")), lang_seg("en", "English"), lang_seg("it", "Italiano")]),
        ))
        .child(row_(
            v,
            "theme",
            l.pick("Mode", "Modalità"),
            Some(mode_desc),
            settings_seg(
                v.p,
                "theme-seg",
                vec![
                    theme_seg("light", l.pick("Light", "Chiaro")),
                    theme_seg("dark", l.pick("Dark", "Scuro")),
                    theme_seg("system", l.pick("Match system", "Sistema")),
                ],
            ),
        ))
        .child(theme_grid(v, false))
        .child(theme_grid(v, true))
        .child(accent_block(v))
        .child(row_(
            v,
            "prev-font",
            l.pick("Preview typeface", "Carattere anteprima"),
            Some(l.pick("Used when reading a note in preview.", "Usato durante la lettura di una nota in anteprima.")),
            settings_seg(v.p, "prev-seg", vec![prev("serif", "Serif"), prev("sans", "Sans")]),
        ))
}

/// The themes for light or dark mode as cards, each with a small picture of its colours.
fn theme_grid(v: V, dark: bool) -> El {
    let p = v.p;
    let s = v.s;
    let picked = s.theme_id(dark);
    let accent = s.settings().accent.clone();
    let mut items: Vec<(&'static str, &'static str)> = theme::THEMES.iter().filter(|t| t.dark == dark).map(|t| (t.id, t.name)).collect();
    if theme::omarchy().is_some() {
        items.push(("omarchy", "Omarchy"));
    }
    let cols = if body_width(v) >= 640.0 { 4 } else { 3 };
    let cw = ((body_width(v) - 10.0 * (cols as f32 - 1.0)) / cols as f32).floor();
    let slot = if dark { "dark" } else { "light" };
    let mut grid = col().key(format!("{slot}-themes")).w_full().gap(10.0).mt(14.0);
    for chunk in items.chunks(cols) {
        let mut r = row().w_full().gap(10.0);
        for &(id, name) in chunk {
            let tp = theme::themed(id, dark, &accent);
            let on = picked == id;
            let picture = row()
                .key("picture")
                .w_full()
                .h(54.0)
                .radius(6.0)
                .fill(tp.bg)
                .border(1.0, tp.line)
                .border_layout()
                .clip_rounded(6.0)
                .child(el().w(20.0).h_full().fill(tp.side))
                .child(
                    col()
                        .grow(1.0)
                        .min_w(0.0)
                        .px(10.0)
                        .pt(11.0)
                        .gap(6.0)
                        .child(el().w(44.0).h(5.0).radius(2.5).fill(tp.ink))
                        .child(el().w(62.0).h(4.0).radius(2.0).fill(tp.mute))
                        .child(row().gap(4.0).child(el().w(20.0).h(4.0).radius(2.0).fill(tp.acc)).child(el().w(28.0).h(4.0).radius(2.0).fill(tp.mark))),
                );
            let mut card = col()
                .key(format!("theme-{slot}-{id}"))
                .w(cw)
                .gap(8.0)
                .padding(6.0)
                .pb(8.0)
                .radius(9.0)
                .border(1.0, if on { p.acc } else { Color::TRANSPARENT })
                .border_layout()
                .hover(p.hover)
                .role("radio")
                .checked(on)
                .label(name)
                .on_press(move |s: &mut App| {
                    let set = s.settings_mut();
                    if dark {
                        set.dark_theme = Some(id.into());
                    } else {
                        set.light_theme = Some(id.into());
                    }
                    // A pick in the other mode's list switches to that mode, so the change shows.
                    if set.theme != "system" {
                        set.theme = if dark { "dark".into() } else { "light".into() };
                    }
                })
                .child(picture)
                .child(label(name, sans(12.5, if on { 500.0 } else { 400.0 }), if on { p.ink } else { p.ink2 }).truncate());
            if on {
                card = card.box_shadow(rune::Shadow { x: 0.0, y: 0.0, blur: 0.0, spread: 1.0, color: p.acc, inset: false });
            }
            r = r.child(card);
        }
        grid = grid.child(r);
    }
    let l = v.lang();
    let (title, desc) = if dark {
        (l.pick("Dark theme", "Tema scuro"), l.pick("Used in dark mode.", "Usato in modalità scura."))
    } else {
        (l.pick("Light theme", "Tema chiaro"), l.pick("Used in light mode.", "Usato in modalità chiara."))
    };
    block(v, &format!("{slot}-theme"), title, Some(desc)).child(grid)
}

/// The accent: the theme's own, a set of swatches, or any `#rrggbb` value.
fn accent_block(v: V) -> El {
    let p = v.p;
    let s = v.s;
    let l = v.lang();
    let current = s.settings().accent.trim().to_lowercase();
    let own = theme::theme_pal(&s.theme_id(v.dark), v.dark).acc;
    let set_accent = |s: &mut App, hex: &str| {
        s.settings_mut().accent = hex.to_string();
        if let Some(e) = s.fields.get_mut("accent-hex") {
            e.replace_text(hex.to_string());
            let n = hex.len();
            e.set_selection(n, n);
        }
    };
    let mut swatches = row().key("swatches").gap(8.0).center_y().wrap();
    for &(hex, name) in theme::ACCENTS {
        let on = current == hex;
        let loc_name = l.accent_name(name);
        if hex.is_empty() {
            swatches = swatches.child(
                row()
                    .key("accent-theme")
                    .h(28.0)
                    .pl(8.0)
                    .pr(11.0)
                    .gap(7.0)
                    .center_y()
                    .radius(14.0)
                    .border(1.0, if on { p.acc } else { p.line })
                    .border_layout()
                    .hover(p.hover)
                    .role("radio")
                    .checked(on)
                    .label(loc_name)
                    .help(loc_name)
                    .on_press(move |s: &mut App| set_accent(s, ""))
                    .child(el().size(14.0, 14.0).radius(7.0).fill(own))
                    .child(label(l.pick("Theme", "Tema"), sans(12.5, if on { 500.0 } else { 400.0 }), if on { p.ink } else { p.ink2 })),
            );
            continue;
        }
        let mut dot = el()
            .key(format!("accent-{}", name.to_lowercase()))
            .size(24.0, 24.0)
            .radius(12.0)
            .fill(theme::hex(hex))
            .role("radio")
            .checked(on)
            .label(loc_name)
            .help(format!("{loc_name} {hex}"))
            .on_press(move |s: &mut App| set_accent(s, hex));
        if on {
            dot = dot.box_shadow(rune::Shadow { x: 0.0, y: 0.0, blur: 0.0, spread: 4.0, color: p.ink2, inset: false }).box_shadow(rune::Shadow { x: 0.0, y: 0.0, blur: 0.0, spread: 2.0, color: p.bg, inset: false });
        }
        swatches = swatches.child(dot);
    }
    let typed = s.fields.get("accent-hex").map_or_else(|| current.clone(), |e| e.text.clone());
    let bad = !typed.trim().is_empty() && theme::parse_accent(&typed).is_none();
    let field = super::settings_sync::text_box(v, "accent-hex", current.clone(), "#7a4fba", false, bad, 120.0, |s, t| {
        let t = t.trim().to_lowercase();
        if t.is_empty() {
            s.settings_mut().accent = String::new();
        } else if theme::parse_accent(&t).is_some() {
            s.settings_mut().accent = if t.starts_with('#') { t } else { format!("#{t}") };
        }
    });
    let custom = row().key("accent-custom").gap(10.0).center_y().mt(12.0).child(label(l.pick("Custom", "Personalizzato"), sans(12.5, 400.0), p.ink2)).child(el().w(120.0).child(field));
    block(v, "accent", l.pick("Accent colour", "Colore d'accento"), Some(l.pick("Links, tags, buttons and the selection use it.", "Usato per link, tag, pulsanti e selezione.")))
        .child(swatches.mt(14.0))
        .child(custom)
}

fn editor(v: V) -> El {
    let p = v.p;
    let l = v.lang();
    let set = v.s.settings();
    let mut cards = row().key("font-cards").w_full().gap(10.0).mt(14.0);
    for f in &EDITOR_FONTS {
        let on = set.font == f.id;
        let id = f.id;
        let mut b = col()
            .key(format!("font-{id}"))
            .grow(1.0)
            .min_w(0.0)
            .gap(8.0)
            .pt(12.0)
            .px(14.0)
            .pb(14.0)
            .radius(9.0)
            .fill(p.bg)
            .border(1.0, if on { p.acc } else { p.line })
            .border_layout()
            .role("radio")
            .checked(on)
            .label(f.label)
            .on_press_tx(move |s: &mut App, tx: &mut Tx| {
                s.settings_mut().font = id.into();
                tx.set_font_families("Instrument Sans", theme::editor_font(id).name);
            })
            .child(label(f.label, sans(11.5, 400.0), if on { p.acc } else { p.mute }))
            .child(label(l.pick("## Field notes", "## Appunti"), rune::TextStyle::new(15.0, 400.0).family(f.family).lh(22.5), p.ink))
            .child(label(l.pick("Rain until 14:00.", "Pioggia fino alle 14:00."), rune::TextStyle::new(13.0, 400.0).family(f.family).lh(19.5), p.ink2));
        if on {
            b = b.box_shadow(rune::Shadow { x: 0.0, y: 0.0, blur: 0.0, spread: 1.0, color: p.acc, inset: false });
        }
        cards = cards.child(b);
    }
    let size = set.size;
    let step = |key: &str, t: &str, d: i32| {
        row()
            .key(key)
            .size(28.0, 26.0)
            .center()
            .radius(6.0)
            .hover(p.bg)
            .role("button")
            .label(if d < 0 { l.pick("Smaller", "Più piccolo") } else { l.pick("Larger", "Più grande") })
            .on_press(move |s: &mut App| {
                let n = (s.settings().size as i32 + d).clamp(12, 24) as u32;
                s.settings_mut().size = n;
            })
            .child(label(t, sans(15.0, 400.0), p.ink2))
    };
    let size_ctl = row()
        .key("size-ctl")
        .gap(2.0)
        .padding(2.0)
        .radius(8.0)
        .fill(p.side)
        .center_y()
        .child(step("size-down", "−", -1))
        .child(row().key("size-label").min_w(48.0).justify_center().child(label(format!("{size} px"), mono(12.0, 400.0), p.ink)))
        .child(step("size-up", "+", 1));
    let width = |id: &'static str, lbl: &str| seg(lbl, set.width == id, move |s, _| s.settings_mut().width = id.into());
    let mut c = col()
        .key("editor-set")
        .w_full()
        .child(block(v, "font", l.pick("Editor font", "Font dell'editor"), Some(l.pick("Monospaced, so Markdown syntax lines up as you type.", "A spaziatura fissa, così la sintassi Markdown resta allineata."))).child(cards))
        .child(row_(v, "size", l.pick("Font size", "Dimensione carattere"), None, size_ctl))
        .child(row_(
            v,
            "width",
            l.pick("Line width", "Larghezza riga"),
            Some(l.pick("Readable keeps lines to about 72 characters.", "Leggibile limita le righe a circa 72 caratteri.")),
            settings_seg(p, "width-seg", vec![width("readable", l.pick("Readable", "Leggibile")), width("full", l.pick("Full width", "Tutta larghezza"))]),
        ));
    type Get = fn(&crate::store::Settings) -> bool;
    type Set = fn(&mut crate::store::Settings);
    let toggles: [(&str, &str, &str, Get, Set); 5] = [
        ("toolbar", l.pick("Formatting toolbar", "Barra di formattazione"), l.pick("Buttons for bold, links, lists and images above the note.", "Pulsanti per grassetto, link, elenchi, formule e immagini."), |s| s.toolbar, |s| s.toolbar = !s.toolbar),
        ("spell", l.pick("Spell check", "Controllo ortografico"), l.pick("Underline misspelled words while you type.", "Sottolinea gli errori di ortografia mentre scrivi."), |s| s.spellcheck, |s| s.spellcheck = !s.spellcheck),
        ("lists", l.pick("Continue lists", "Continua elenchi"), l.pick("Pressing Enter in a list starts the next item.", "Premere Invio in un elenco crea la voce successiva."), |s| s.continue_lists, |s| s.continue_lists = !s.continue_lists),
        ("dim", l.pick("Dim other paragraphs in focus mode", "Attenua gli altri paragrafi in modalità concentrazione"), l.pick("Only the paragraph you are writing stays at full strength.", "Solo il paragrafo che stai scrivendo resta a pieno contrasto."), |s| s.dim_focus, |s| s.dim_focus = !s.dim_focus),
        ("typewriter", l.pick("Typewriter scrolling in focus mode", "Scorrimento macchina da scrivere"), l.pick("Keeps the line you are typing near the middle of the window.", "Mantiene la riga su cui scrivi al centro della finestra."), |s| s.typewriter, |s| s.typewriter = !s.typewriter),
    ];
    for (key, t, d, get, flip) in toggles {
        c = c.child(row_(v, key, t, Some(d), switch(p, &format!("{key}-switch"), get(set), t, move |s, _| flip(s.settings_mut()))));
    }
    c
}

fn files(v: V) -> El {
    let p = v.p;
    let s = v.s;
    let l = v.lang();
    let path = s.vault.as_ref().map_or(String::new(), |x| crate::store::tilde(&x.path));
    let loc = row()
        .key("location")
        .w_full()
        .gap(24.0)
        .py(16.0)
        .center_y()
        .border_sides([1.0, 0.0, 0.0, 0.0], p.line)
        .border_layout()
        .child(
            col()
                .key("text")
                .grow(1.0)
                .shrink()
                .min_w(0.0)
                .child(label(l.pick("Folder location", "Posizione cartella"), sans(14.0, 500.0), p.ink))
                .child(text(path).font(mono(12.0, 400.0)).color(p.mute).wrap().wrap_anywhere().mt(4.0).w_full()),
        )
        .child(outline_button(p, "switch", l.pick("Switch folder…", "Cambia cartella…"), 30.0, |s, tx| s.go_welcome(tx)));
    let cur = s.settings().new_folder.clone();
    let mut opts = row().key("folder-opts").w_full().flex_wrap().gap(6.0).mt(12.0);
    let mut list = vec![(String::new(), l.pick("Folder root", "Cartella principale").to_string())];
    list.extend(s.folder_list().into_iter().map(|f| (f.clone(), format!("{f}/"))));
    for (i, (val, lbl)) in list.into_iter().enumerate() {
        let on = cur == val;
        let mut b = row()
            .key(format!("nf-{i}"))
            .h(28.0)
            .px(12.0)
            .center()
            .radius(7.0)
            .border(1.0, p.line)
            .border_layout()
            .fill(if on { p.bg } else { Color::TRANSPARENT })
            .role("radio")
            .checked(on)
            .on_press(move |s: &mut App| s.settings_mut().new_folder = val.clone())
            .child(label(lbl, mono(12.0, 400.0), if on { p.ink } else { p.mute }));
        if on {
            for sh in theme::seg_shadows() {
                b = b.box_shadow(sh);
            }
        }
        opts = opts.child(b);
    }
    let upd = s.settings().update_links;
    let upd_lbl = l.pick("Update links when renaming", "Aggiorna i link alla rinomina");
    col()
        .key("files-set")
        .w_full()
        .child(loc)
        .child(block(v, "new-in", l.pick("New notes go in", "Destinazione nuove note"), Some(l.pick("Notes created from links and the switcher land here too.", "Anche le note create dai link e dal selettore rapido vanno qui."))).child(opts))
        .child(row_(
            v,
            "links",
            upd_lbl,
            Some(l.pick("Rewrites [[links]] in other notes so they still point to the renamed file.", "Riscrive i [[link]] nelle altre note affinché puntino al file rinominato.")),
            switch(p, "links-switch", upd, upd_lbl, |s, _| {
                let u = s.settings().update_links;
                s.settings_mut().update_links = !u;
            }),
        ))
        .child(row_(
            v,
            "sample",
            l.pick("Sample notes", "Note di esempio"),
            Some(l.pick("Put Field Notes back the way it started.", "Ripristina la cartella Field Notes allo stato iniziale.")),
            outline_button(p, "restore", l.pick("Restore", "Ripristina"), 30.0, |s, tx| s.reset_sample(tx)),
        ))
        .child(updates(v))
}

/// The update check: the version, "Check now" and the switch.
fn updates(v: V) -> El {
    let p = v.p;
    let s = v.s;
    let l = v.lang();
    let on = s.settings().check_updates;
    let ver = crate::update::CURRENT;
    let mut desc = match l {
        crate::i18n::Lang::En => format!("This is version {ver}. Mark asks GitHub for a new release when it starts and every 6 hours, and shows Update at the top right."),
        crate::i18n::Lang::It => format!("Versione {ver}. Mark controlla GitHub all'avvio e ogni 6 ore, mostrando Aggiorna in alto a destra."),
    };
    if let Some(m) = &s.update.message {
        desc = format!("{desc} {m}");
    }
    let now = if s.update.checking() {
        l.pick("Checking…", "Controllo…")
    } else {
        l.pick("Check now", "Controlla ora")
    };
    let chk_lbl = l.pick("Check for updates", "Controlla aggiornamenti");
    let control = row()
        .key("update-controls")
        .gap(12.0)
        .center_y()
        .child(outline_button(p, "check-now", now, 30.0, |s, _| s.check_updates_now()))
        .child(switch(p, "updates-switch", on, chk_lbl, |s, _| {
            let u = s.settings().check_updates;
            s.settings_mut().check_updates = !u;
        }));
    row_(v, "updates", chk_lbl, Some(&desc), control)
}

fn keys(v: V) -> El {
    let p = v.p;
    let l = v.lang();
    let rows: [(&str, &[&str]); 13] = [
        (l.pick("Quick switcher", "Selettore rapido"), &["Mod", "O"]),
        (l.pick("Command palette", "Palette comandi"), &["Mod", "P"]),
        (l.pick("New note", "Nuova nota"), &["Mod", "N"]),
        (l.pick("Source / preview", "Sorgente / anteprima"), &["Mod", "E"]),
        (l.pick("Search all notes", "Cerca in tutte le note"), &["Mod", "Shift", "F"]),
        (l.pick("Focus mode", "Modalità concentrazione"), &["Mod", "."]),
        (l.pick("Toggle sidebar", "Mostra/nascondi barra laterale"), &["Mod", "\\"]),
        (l.pick("Settings", "Impostazioni"), &["Mod", ","]),
        (l.pick("Bold", "Grassetto"), &["Mod", "B"]),
        (l.pick("Italic", "Corsivo"), &["Mod", "I"]),
        (l.pick("Link", "Link"), &["Mod", "K"]),
        (l.pick("LaTeX math", "Formula LaTeX"), &["Mod", "Shift", "M"]),
        (l.pick("Insert an image", "Inserisci un'immagine"), &["Mod", "Shift", "I"]),
    ];
    let mut c = col().key("keys").w_full();
    let mut all: Vec<(String, String)> = rows.iter().map(|(lbl, ks)| (lbl.to_string(), k(ks))).collect();
    if !cfg!(target_os = "macos") {
        all.push((l.pick("Quit", "Esci").into(), k(&["Mod", "Q"])));
    }
    all.push((l.pick("Follow a [[link]]", "Segui un [[link]]").into(), mod_click_lang(l)));
    for (i, (l, kb)) in all.into_iter().enumerate() {
        c = c.child(
            row()
                .key(format!("key-{i}"))
                .w_full()
                .gap(16.0)
                .py(11.0)
                .center_y()
                .justify_between()
                .border_sides([1.0, 0.0, 0.0, 0.0], p.line)
                .border_layout()
                .child(label(l, sans(13.5, 400.0), p.ink))
                .child(super::widgets::padded(kb, mono(11.5, 400.0), p.ink2, 7.0, 2.0, 2.0).radius(5.0).fill(p.bg).border_sides([1.0, 1.0, 2.0, 1.0], p.line).border_layout()),
        );
    }
    c
}
