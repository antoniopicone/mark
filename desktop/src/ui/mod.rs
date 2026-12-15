//! The window's view.

mod cleanup;
mod editor;
mod lock;
mod outline;
mod palette;
mod preview;
mod settings;
mod settings_import;
mod settings_mcp;
pub mod settings_sync;
mod setup;
mod sidebar;
mod titlebar;
mod welcome;
pub mod widgets;

pub use editor::follow_link_at_caret;

use rune::{Cx, El, TextStyle, col, row};

use crate::app::{App, Screen};
use crate::theme::{self, Pal};

/// What every builder reads: the state, the palette and the window size.
#[derive(Clone, Copy)]
pub struct V<'a> {
    pub s: &'a App,
    pub p: &'static Pal,
    pub dark: bool,
    pub vw: f32,
    pub vh: f32,
    /// Space the platform's own window buttons take at the trailing edge (Windows).
    pub trailing: f32,
    /// The heading at the top of the preview, for the outline's dot.
    pub prev_head: usize,
}

impl V<'_> {
    pub fn lang(&self) -> crate::i18n::Lang {
        self.s.lang()
    }
    pub fn is_vault(&self) -> bool {
        self.s.screen == Screen::Vault
    }
    pub fn has_doc(&self) -> bool {
        self.is_vault() && self.s.active.as_ref().is_some_and(|a| self.s.files().contains_key(a))
    }
    pub fn focus(&self) -> bool {
        self.is_vault() && self.s.focus && self.has_doc()
    }
    pub fn left_visible(&self) -> bool {
        self.is_vault() && self.s.persist.left_open && !self.focus() && self.vw >= 680.0
    }
    pub fn right_visible(&self) -> bool {
        self.is_vault() && self.s.persist.right_open && !self.focus() && self.has_doc() && self.vw >= 1100.0
    }
}

/// Where a text's baseline sits below its box top, for CSS `align-items: baseline` rows.
pub fn baseline(style: TextStyle) -> f32 {
    let (asc, desc) = theme::metrics(style.family);
    let (a, d) = (theme::px(asc * style.size), theme::px(desc * style.size));
    (style.line_px() - a - d) / 2.0 + a
}

/// The top margin that puts `small`'s baseline on `big`'s.
pub fn baseline_shift(big: TextStyle, small: TextStyle) -> f32 {
    (baseline(big) - baseline(small)).max(0.0)
}

/// GNOME's `text-scaling-factor`, which Mark applies to its whole interface on Linux. Read once,
/// at the first frame; `MARK_ZOOM` overrides it.
fn ui_zoom() -> f32 {
    static ZOOM: std::sync::OnceLock<f32> = std::sync::OnceLock::new();
    *ZOOM.get_or_init(|| {
        if cfg!(test) || !cfg!(target_os = "linux") {
            return 1.0;
        }
        let system = || {
            let args = ["get", "org.gnome.desktop.interface", "text-scaling-factor"];
            let out = std::process::Command::new("gsettings").args(args).output().ok()?;
            String::from_utf8(out.stdout).ok()
        };
        let value = std::env::var("MARK_ZOOM").ok().or_else(system);
        value.and_then(|v| v.trim().parse::<f32>().ok()).filter(|k| (0.5..=3.0).contains(k)).unwrap_or(1.0)
    })
}

pub fn view(s: &App, cx: &mut Cx<App>) -> El {
    let zoom = ui_zoom();
    cx.zoom(zoom);
    cx.titlebar_height(42.0 * zoom.max(1.0));
    theme::set_scale(cx.env().scale);
    let p = s.palette(cx.system_dark());
    let dark = p.dark;
    s.sys_dark.set(cx.system_dark());
    let [vw, vh] = cx.layout_size("root").unwrap_or([1280.0, 800.0]);
    let trailing = cx.chrome_insets().trailing;
    s.view_h.set(vh);
    let prev_head = preview_head(s, cx);
    let v = V { s, p, dark, vw, vh, trailing, prev_head };
    cx.caption_color(p.ink2);

    let focus = v.focus();
    let win_bg = if v.is_vault() && !focus && s.setup.is_none() { p.side } else { p.bg };
    // Notes and folders dropped anywhere on the window open. Images go to the sheet.
    let mut root = col()
        .key("root")
        .w_full()
        .h_full()
        .fill(win_bg)
        .on_drop_files(|s: &mut App, files, tx| s.open_paths(files, tx))
        .accepts_files(crate::open::accepts);
    root = match s.screen {
        _ if s.setup.is_some() => root.child(setup::setup(v)),
        Screen::Welcome => root.child(welcome::welcome(v)),
        Screen::Vault => root.child(titlebar::titlebar(v)).child(editor::body(v)),
    };
    if s.tree_menu.is_some() {
        root = root.child(sidebar::tree_menu(v));
    }
    if s.lock_dialog.is_some() {
        root = root.child(lock::dialog(v));
    }
    if s.unprotect_dialog.is_some() {
        root = root.child(lock::unprotect_dialog(v));
    }
    if s.cleanup_modal.is_some() {
        root = root.child(cleanup::dialog(v));
    }
    if s.confirm_delete.is_some() {
        root = root.child(sidebar::delete_confirm_dialog(v));
    }
    if s.dragging.as_ref().is_some_and(|d| d.active) {
        root = root.child(sidebar::drag_ghost(v));
    }
    if s.palette.is_some() {
        root = root.child(palette::palette(v));
    }
    if s.settings_open && v.is_vault() {
        root = root.child(settings::settings(v));
    }
    if let Some(n) = &s.notice {
        root = root.child(notice(v, n));
    }
    root
}

/// The last preview heading whose top is above the viewport's top plus 100 points.
fn preview_head(s: &App, cx: &mut Cx<App>) -> usize {
    if s.screen != Screen::Vault || s.mode != crate::app::Mode::Preview || !s.persist.right_open {
        return 0;
    }
    let Some(top) = cx.window_layout("doc-scroll").map(|r| r[1]) else { return 0 };
    let mut cur = 0;
    for (i, h) in s.memo.doc(s.active_text()).headings().iter().enumerate() {
        if let Some(r) = cx.window_layout(&format!("pv-{}", h.line)) {
            if r[1] <= top + 100.0 {
                cur = i;
            }
        }
    }
    cur
}

fn notice(v: V, msg: &str) -> El {
    let p = v.p;
    row()
        .key("notice")
        .pin(None, None, Some(16.0), Some(40.0))
        .w(360.0)
        .items_start()
        .gap(12.0)
        .padding(12.0)
        .radius(9.0)
        .fill(p.bg)
        .box_shadow(theme::menu_shadows()[0])
        .box_shadow(theme::menu_shadows()[1])
        .paint_order(60)
        .child(widgets::label(msg, theme::sans(12.5, 400.0).lh(18.0), p.err).wrap().grow(1.0).shrink())
        .child(
            widgets::label(v.lang().t("ui.dismiss"), theme::mono(11.0, 400.0), p.mute)
                .key("notice-x")
                .on_press(|s: &mut App| s.notice = None),
        )
}
