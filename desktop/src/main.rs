//! Mark: a plain editor for folders of Markdown files.
// On Windows the app opens no console window. `mark mcp` still talks over the pipes its
// client gives it.
#![cfg_attr(windows, windows_subsystem = "windows")]

mod app;
mod cleanup;
mod cli;
mod commands;
mod dictation;
mod folders;
mod format;
mod html2md;
mod i18n;
mod images;
mod import_notes;
mod keychain;
mod keys;
mod latex;
mod lock;
mod lock_app;
mod mcp;
mod md;
mod menus;
mod memo;
mod mermaid;
mod open;
mod highlight;
mod pins;
mod store;
mod sync;
mod theme;
mod ui;
mod update;
mod vault;
mod watch;

use rune::AppSpec;

use app::App;

fn scene_welcome(s: &mut App) {
    s.screen = app::Screen::Welcome;
    s.refresh_counts();
}
fn scene_preview(s: &mut App) {
    s.mode = app::Mode::Preview;
}
fn scene_dark(s: &mut App) {
    s.persist.settings.theme = "dark".into();
}
fn scene_focus(s: &mut App) {
    s.focus = true;
}
fn scene_settings(s: &mut App) {
    s.settings_open = true;
}

/// Text rasterization. `MARK_SMOOTHING` picks another mode, for comparing renders.
fn smoothing() -> rune::FontSmoothing {
    use rune::FontSmoothing as F;
    match std::env::var("MARK_SMOOTHING").as_deref() {
        Ok("windfoil-chromium") => F::WindfoilChromium,
        Ok("hinted") => F::Hinted,
        Ok("hinted-gpu") => F::HintedGpu,
        Ok("slug") => F::Slug,
        Ok("windfoil") => F::Windfoil,
        Ok("off") => F::Off,
        Ok("on") => F::On,
        _ => default_smoothing(),
    }
}

fn default_smoothing() -> rune::FontSmoothing {
    // Each platform's browser text, since the design is drawn in a browser; Linux takes
    // CoreText's weight, which reads better than its thinner browser text.
    if cfg!(any(target_os = "macos", target_os = "linux")) {
        rune::FontSmoothing::On
    } else if cfg!(target_os = "windows") {
        rune::FontSmoothing::DirectWrite
    } else {
        rune::FontSmoothing::HintedGpu
    }
}

fn main() {
    if cli::run_subcommand() {
        return;
    }
    rune::prewarm_gpu();
    rune::set_app_id("mark");
    // The Dock icon on macOS, and the title bar and taskbar icon on Windows. Linux takes the
    // icon from the launcher entry.
    if !cfg!(target_os = "linux") {
        let _ = rune::set_app_icon(&include_bytes!("../packaging/mark-512.png")[..]);
    }
    let spec = AppSpec {
        min_size: Some((520.0, 400.0)),
        fonts: theme::FONTS,
        families: ("Instrument Sans", "IBM Plex Mono"),
        on_key: Some(keys::on_key),
        poll: Some(|s: &mut App, t, tx| s.poll(t, tx)),
        setup: Some(|s: &mut App, waker| s.set_waker(waker)),
        scenes: &[("welcome", scene_welcome), ("preview", scene_preview), ("dark", scene_dark), ("focus", scene_focus), ("settings", scene_settings)],
        ..AppSpec::new("Mark", (1280.0, 800.0), app::init, ui::view)
    };
    let app = rune::App::new(spec)
        .font_smoothing(smoothing())
        .chrome(rune::Chrome { full_size_content: true, traffic_lights: Some((14.0, 17.0)), drag_regions: true })
        .titlebar(rune::Titlebar::new(42.0))
        .on_close(|s: &mut App, _tx| s.flush_all());
    menus::install(app.handle());
    app.run();
}

#[cfg(test)]
pub(crate) mod scroll_tests {
    use rune::{Env, Runtime};

    /// Tests that set HOME and the XDG folders hold this lock, because the variables are global.
    pub(crate) static ENV: std::sync::Mutex<()> = std::sync::Mutex::new(());

    #[test]
    fn settings_body_scrolls() {
        let _env = ENV.lock().unwrap_or_else(|e| e.into_inner());
        let dir = std::env::temp_dir().join(format!("mark-scroll-{}", std::process::id()));
        // SAFETY: tests in this module run before any thread reads these variables.
        unsafe {
            std::env::set_var("HOME", &dir);
            std::env::set_var("XDG_CONFIG_HOME", dir.join("cfg"));
            std::env::set_var("XDG_DATA_HOME", dir.join("data"));
        }
        let mut s = crate::app::init_test();
        s.settings_open = true;
        s.set_sec = crate::app::Sec::Mcp;
        s.persist.settings.mcp.enabled = true;
        let mut rt = Runtime::new(s, crate::ui::view, (1280.0, 800.0), Env { system_dark: false, scale: 1.0 });
        for _ in 0..3 {
            rt.frame(1.0 / 60.0);
        }
        let before = rt.presented("client").map(|p| p.0[1]);
        let (x, y) = rt.find("set-scroll").unwrap();
        rt.pointer_move(x, y);
        rt.wheel(x, y, -300.0);
        for _ in 0..30 {
            rt.frame(1.0 / 60.0);
        }
        let after = rt.presented("client").map(|p| p.0[1]);
        eprintln!("client y before {before:?} after {after:?}");
        assert!(after < before, "the settings body scrolls");
        let _ = std::fs::remove_dir_all(&dir);
    }
}

#[cfg(test)]
mod theme_choice_tests {
    /// Each mode uses its own pick, Paper and Ink are the defaults, and the accent recolours
    /// the palette.
    #[test]
    fn each_mode_uses_its_own_theme() {
        let _env = crate::scroll_tests::ENV.lock().unwrap_or_else(|e| e.into_inner());
        let dir = std::env::temp_dir().join(format!("mark-themes-{}", std::process::id()));
        // SAFETY: the ENV lock keeps other tests that read these variables out.
        unsafe {
            std::env::set_var("HOME", &dir);
            std::env::set_var("XDG_CONFIG_HOME", dir.join("cfg"));
            std::env::set_var("XDG_DATA_HOME", dir.join("data"));
        }
        let mut s = crate::app::init_test();
        assert_eq!((s.theme_id(false), s.theme_id(true)), ("paper".to_string(), "ink".to_string()));
        s.persist.settings.light_theme = Some("gruvbox-light".into());
        s.persist.settings.dark_theme = Some("nord".into());
        s.persist.settings.theme = "system".into();
        assert!(std::ptr::eq(s.palette(true), crate::theme::theme_pal("nord", true)));
        assert!(std::ptr::eq(s.palette(false), crate::theme::theme_pal("gruvbox-light", false)));
        s.persist.settings.theme = "light".into();
        assert!(!s.palette(true).dark, "Light mode ignores the system");
        s.persist.settings.accent = "#1f8a80".into();
        assert_eq!(format!("{:?}", s.palette(false).button), format!("{:?}", crate::theme::hex("#1f8a80")));
        let _ = std::fs::remove_dir_all(&dir);
    }
}

#[cfg(test)]
mod toolbar_tests {
    use rune::{Env, Runtime};

    #[test]
    fn toolbar_actions_edit_the_selection() {
        let _env = crate::scroll_tests::ENV.lock().unwrap_or_else(|e| e.into_inner());
        let dir = std::env::temp_dir().join(format!("mark-toolbar-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        // SAFETY: the ENV lock keeps other tests that read these variables out.
        unsafe {
            std::env::set_var("HOME", &dir);
            std::env::set_var("XDG_CONFIG_HOME", dir.join("cfg"));
            std::env::set_var("XDG_DATA_HOME", dir.join("data"));
        }
        let mut rt = Runtime::new(crate::app::init_test(), crate::ui::view, (1280.0, 800.0), Env { system_dark: false, scale: 1.0 });
        rt.frame(1.0 / 60.0);
        let mut out = String::new();
        rt.update(|s, tx| {
            s.mode = crate::app::Mode::Source;
            let text = "Intro — with a dash\nhello world".to_string();
            let a = s.active.clone().unwrap();
            s.set_text(&a, text.clone());
            let start = text.find("hello").unwrap();
            s.cur_edit().set_selection(start, text.len());
            s.format(crate::format::Fmt::Bold, tx);
            s.format(crate::format::Fmt::Bullet, tx);
            out = s.active_text().to_string();
        });
        assert_eq!(out, "Intro — with a dash\n- **hello world**");
        let _ = std::fs::remove_dir_all(&dir);
    }
}

#[cfg(test)]
mod lock_tests {
    use rune::{Env, Runtime};

    /// Lock a note, lock it again, unlock it, then remove the password. The folder copy and
    /// the file stay sealed until the password goes.
    #[test]
    fn a_note_locks_and_unlocks() {
        let _env = crate::scroll_tests::ENV.lock().unwrap_or_else(|e| e.into_inner());
        let dir = std::env::temp_dir().join(format!("mark-lock-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        // SAFETY: the ENV lock keeps other tests that read these variables out.
        unsafe {
            std::env::set_var("HOME", &dir);
            std::env::set_var("XDG_CONFIG_HOME", dir.join("cfg"));
            std::env::set_var("XDG_DATA_HOME", dir.join("data"));
        }
        let mut rt = Runtime::new(crate::app::init_test(), crate::ui::view, (1280.0, 800.0), Env { system_dark: false, scale: 1.0 });
        rt.frame(1.0 / 60.0);
        let set = |s: &mut crate::app::App, key: &str, v: &str| s.field(key, String::new).replace_text(v.to_string());
        rt.update(|s, tx| {
            s.mode = crate::app::Mode::Source;
            let a = s.active.clone().unwrap();
            s.set_text(&a, "# Secret\n\nThe code is 4711.".into());
            s.ask_lock(tx);
            set(s, "lock-pass", "short");
            set(s, "lock-repeat", "short");
            s.lock_note(tx);
            assert!(s.lock_dialog.as_deref().is_some_and(|e| e.contains("at least 8")), "a short password is refused");
            set(s, "lock-pass", "tiger lily");
            set(s, "lock-repeat", "tiger lily");
            s.lock_note(tx);
            assert!(s.lock_dialog.is_none());
            assert!(crate::lock::is_locked(&s.files()[&a]), "the folder copy is sealed");
            assert_eq!(s.active_text(), "# Secret\n\nThe code is 4711.", "the note stays open");
            // An edit while open is sealed too.
            s.set_text(&a, "# Secret\n\nThe code is 1234.".into());
            assert!(!s.files()[&a].contains("1234"));
            s.relock();
            assert!(s.note_locked(&a) && s.active_text().is_empty());
            set(s, "unlock-pass", "wrong password");
            s.unlock(tx);
            assert_eq!(s.unlock_error.as_deref(), Some("The password does not open this note."));
            set(s, "unlock-pass", "tiger lily");
            s.unlock(tx);
            assert_eq!(s.active_text(), "# Secret\n\nThe code is 1234.");
            s.remove_password(tx);
            assert_eq!(s.files()[&a], "# Secret\n\nThe code is 1234.");
            s.writer.wait(std::time::Duration::from_secs(5));
            let disk = std::fs::read_to_string(s.vault.as_ref().unwrap().path.join(&a)).unwrap();
            assert_eq!(disk, "# Secret\n\nThe code is 1234.");
        });
        let _ = std::fs::remove_dir_all(&dir);
    }
}

#[cfg(test)]
mod dictation_tests {
    use rune::{Env, Runtime};

    use crate::dictation::{Kind, MAC_DELAY};

    /// The microphone shows only where the system has dictation. A press keeps the editor
    /// focused, so the words land at its caret. macOS dictation starts after the next frame.
    #[test]
    fn the_microphone_starts_dictation() {
        let _env = crate::scroll_tests::ENV.lock().unwrap_or_else(|e| e.into_inner());
        let dir = std::env::temp_dir().join(format!("mark-dictate-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        // SAFETY: the ENV lock keeps other tests that read these variables out.
        unsafe {
            std::env::set_var("HOME", &dir);
            std::env::set_var("XDG_CONFIG_HOME", dir.join("cfg"));
            std::env::set_var("XDG_DATA_HOME", dir.join("data"));
        }
        let mut rt = Runtime::new(crate::app::init_test(), crate::ui::view, (1280.0, 800.0), Env { system_dark: false, scale: 1.0 });
        rt.update(|s, _| s.mode = crate::app::Mode::Source);
        for _ in 0..3 {
            rt.frame(1.0 / 60.0);
        }
        assert!(rt.find("fmt-image").is_some(), "the toolbar shows");
        assert!(rt.find("fmt-dictate").is_none(), "no dictation, no button");

        let press = |rt: &mut Runtime<crate::app::App>| {
            let (x, y) = rt.find("fmt-dictate").expect("the button shows");
            rt.pointer_move(x, y);
            rt.pointer_down(x, y);
            rt.pointer_up(x, y);
            rt.frame(1.0 / 60.0);
        };
        rt.update(|s, _| s.dictation.kind = Some(Kind::Omarchy));
        rt.frame(1.0 / 60.0);
        press(&mut rt);
        rt.update(|s, tx| {
            assert_eq!(s.dictation.runs, 1, "Omarchy dictation starts at once");
            assert_eq!(tx.focused(), Some("editor"), "the editor keeps the focus");
        });

        rt.update(|s, _| s.dictation.kind = Some(Kind::Mac));
        rt.frame(1.0 / 60.0);
        press(&mut rt);
        rt.update(|s, tx| {
            assert_eq!(s.dictation.runs, 1, "macOS dictation waits for the next frame");
            assert!(s.dictation.start_at.is_some());
            assert_eq!(tx.focused(), Some("editor"));
        });
        std::thread::sleep(MAC_DELAY + std::time::Duration::from_millis(20));
        rt.update(|s, tx| {
            s.poll(10.0, tx);
            assert_eq!(s.dictation.runs, 2, "macOS dictation starts after the delay");
            assert!(s.dictation.start_at.is_none());
        });
        let _ = std::fs::remove_dir_all(&dir);
    }
}

#[cfg(test)]
mod i18n_and_latex_tests {
    use rune::{Env, Runtime};

    #[test]
    fn italian_locale_and_latex_preview_work() {
        let _env = crate::scroll_tests::ENV.lock().unwrap_or_else(|e| e.into_inner());
        let dir = std::env::temp_dir().join(format!("mark-it-latex-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        // SAFETY: the ENV lock keeps other tests that read these variables out.
        unsafe {
            std::env::set_var("HOME", &dir);
            std::env::set_var("XDG_CONFIG_HOME", dir.join("cfg"));
            std::env::set_var("XDG_DATA_HOME", dir.join("data"));
        }
        let mut rt = Runtime::new(crate::app::init_test(), crate::ui::view, (1280.0, 800.0), Env { system_dark: false, scale: 1.0 });
        rt.update(|s, _tx| {
            s.persist.settings.language = "it".into();
            assert_eq!(s.lang(), crate::i18n::Lang::It);
            let cmds = crate::commands::commands(s, false);
            assert!(cmds.iter().any(|c| c.label == "Nuova nota"));
            assert!(cmds.iter().any(|c| c.label == "Inserisci formula LaTeX"));

            s.mode = crate::app::Mode::Source;
            let a = s.active.clone().unwrap();
            s.set_text(&a, "# Matematica\n\nEnergia $E = mc^2$ e somma:\n\n$$\n\\sum_{i=1}^{n} i = \\frac{n(n+1)}{2}\n$$\n".into());
        });
        rt.frame(1.0 / 60.0);
        assert!(rt.find("fmt-math").is_some(), "LaTeX toolbar button shows in source mode");

        rt.update(|s, _| s.mode = crate::app::Mode::Preview);
        rt.frame(1.0 / 60.0);
        assert!(rt.find("pv-4").is_some(), "display math block renders in preview");

        rt.update(|s, _| s.settings_open = true);
        rt.frame(1.0 / 60.0);
        assert!(rt.find("lang-seg").is_some(), "language selector shows in settings");
        let _ = std::fs::remove_dir_all(&dir);
    }
}

/// Rune's bounce (`vendor/rune/src/runtime/scroll/bounce.rs`) and, on Linux, its inertia
/// (`kinetic.rs`).
#[cfg(all(test, any(target_os = "macos", target_os = "linux")))]
mod bounce_tests {
    use rune::{Cx, El, Env, GesturePhase, Runtime, ScrollSpec, WheelEvent, col, el};

    fn view(_: &(), _: &mut Cx<()>) -> El {
        let rows = (0..20).fold(col().w_full(), |c, i| c.child(el().key(format!("row{i}")).w_full().h(40.0)));
        col().w_full().h_full().child(col().key("page").w_full().h(300.0).scroll(ScrollSpec { stick_bottom: false }).child(rows))
    }

    struct Pad(Runtime<()>);

    impl Pad {
        fn new() -> Pad {
            let mut pad = Pad(Runtime::new((), view, (300.0, 300.0), Env { system_dark: false, scale: 1.0 }));
            pad.run(2);
            pad
        }
        fn run(&mut self, frames: usize) {
            for _ in 0..frames {
                self.0.frame(1.0 / 60.0);
            }
        }
        /// A wheel event, then one frame. Positive `dy` moves the content down.
        fn send(&mut self, phase: GesturePhase, dy: f32) {
            self.0.wheel_event(WheelEvent::new(0.0, dy).at(150.0, 150.0).phase(phase).precise(true));
            self.run(1);
        }
        /// How far the first row sits below the top: positive past the top end.
        fn top(&self) -> f32 {
            self.0.presented("row0").unwrap().0[1]
        }
    }

    #[test]
    fn a_pull_past_the_end_resists_and_springs_back() {
        let mut pad = Pad::new();
        pad.send(GesturePhase::Began, 0.0);
        for _ in 0..10 {
            pad.send(GesturePhase::Moved, 20.0);
        }
        let held = pad.top();
        assert!(held > 40.0 && held < 200.0, "200 points of travel show less: {held}");
        pad.run(30);
        assert_eq!(pad.top(), held, "it stays while the fingers rest");
        // Pushing back the same travel returns to the end, then scrolls on.
        for _ in 0..11 {
            pad.send(GesturePhase::Moved, -20.0);
        }
        assert!((pad.top() + 20.0).abs() < 1.0, "{}", pad.top());
        for _ in 0..6 {
            pad.send(GesturePhase::Moved, 20.0);
        }
        assert!(pad.top() > 0.0);
        pad.send(GesturePhase::Ended, 0.0);
        // The momentum of the lifted fingers doesn't fight the spring.
        if cfg!(target_os = "macos") {
            pad.send(GesturePhase::Began, 0.0);
            for _ in 0..5 {
                pad.send(GesturePhase::Moved, 30.0);
            }
        }
        pad.run(90);
        assert!(pad.top().abs() < 0.5, "{}", pad.top());
    }

    #[cfg(target_os = "linux")]
    #[test]
    fn a_swipe_coasts_after_the_fingers_lift() {
        let mut pad = Pad::new();
        pad.send(GesturePhase::Began, 0.0);
        for _ in 0..5 {
            pad.send(GesturePhase::Moved, -20.0);
        }
        let lifted = pad.top();
        pad.send(GesturePhase::Ended, 0.0);
        pad.run(150);
        assert!(pad.top() < lifted - 25.0, "it carries on: {lifted} -> {}", pad.top());
        let rest = pad.top();
        pad.run(10);
        assert_eq!(pad.top(), rest, "and stops");
    }

    #[cfg(target_os = "linux")]
    #[test]
    fn fingers_that_rest_before_lifting_throw_nothing() {
        let mut pad = Pad::new();
        pad.send(GesturePhase::Began, 0.0);
        for _ in 0..5 {
            pad.send(GesturePhase::Moved, -20.0);
        }
        pad.run(30);
        let lifted = pad.top();
        pad.send(GesturePhase::Ended, 0.0);
        pad.run(60);
        assert_eq!(pad.top(), lifted);
    }

    #[cfg(target_os = "linux")]
    #[test]
    fn a_swipe_into_the_end_bounces_and_returns() {
        let mut pad = Pad::new();
        pad.send(GesturePhase::Began, 0.0);
        pad.send(GesturePhase::Moved, -100.0);
        pad.send(GesturePhase::Ended, 0.0);
        pad.run(150);
        pad.send(GesturePhase::Began, 0.0);
        for _ in 0..3 {
            pad.send(GesturePhase::Moved, 25.0);
        }
        // Back to near the top, then thrown past it.
        let mut furthest = pad.top();
        pad.send(GesturePhase::Ended, 0.0);
        for _ in 0..150 {
            pad.run(1);
            furthest = furthest.max(pad.top());
        }
        assert!(furthest > 5.0, "past the top: {furthest}");
        assert!(pad.top().abs() < 0.5, "and back: {}", pad.top());
    }

    #[cfg(target_os = "macos")]
    #[test]
    fn momentum_bounces_off_the_end() {
        let mut pad = Pad::new();
        pad.send(GesturePhase::Began, 0.0);
        pad.send(GesturePhase::Moved, -100.0);
        pad.send(GesturePhase::Ended, 0.0);
        pad.send(GesturePhase::Began, 0.0);
        let mut furthest = 0.0f32;
        for _ in 0..12 {
            pad.send(GesturePhase::Moved, 30.0);
            furthest = furthest.max(pad.top());
        }
        pad.send(GesturePhase::Ended, 0.0);
        for _ in 0..90 {
            pad.run(1);
            furthest = furthest.max(pad.top());
        }
        assert!(furthest > 10.0 && furthest < 90.0, "past the top: {furthest}");
        assert!(pad.top().abs() < 0.5, "and back: {}", pad.top());
    }

    #[test]
    fn fingers_catch_a_bounce() {
        let mut pad = Pad::new();
        pad.send(GesturePhase::Began, 0.0);
        for _ in 0..10 {
            pad.send(GesturePhase::Moved, 20.0);
        }
        pad.send(GesturePhase::Ended, 0.0);
        pad.run(4);
        pad.run(10);
        pad.send(GesturePhase::Began, 0.0);
        let caught = pad.top();
        pad.run(20);
        assert_eq!(pad.top(), caught);
        pad.send(GesturePhase::Ended, 0.0);
        pad.run(90);
        assert!(pad.top().abs() < 0.5);
    }

    #[test]
    fn a_mouse_wheel_stops_at_the_end() {
        let mut pad = Pad::new();
        pad.0.wheel(150.0, 150.0, 80.0);
        pad.run(1);
        assert_eq!(pad.top(), 0.0);
    }
}


#[cfg(test)]
mod preview_selection_tests {
    use rune::{Env, Key, KeyEvent, Mods, Runtime};

    use crate::app::App;

    const NOTE: &str = "# Title\n\nSome **bold** and `code` here, see [[Other]].\n\n- one\n- [x] two\n\n| a | b |\n|---|---|\n| 1 | 2 |\n\n```sh\nls -l\n```\n\n> quoted\n\nlast words";

    /// Runs `check` on a window that shows `NOTE` in the preview.
    fn with_preview(name: &str, check: impl FnOnce(&mut Runtime<App>)) {
        let _env = crate::scroll_tests::ENV.lock().unwrap_or_else(|e| e.into_inner());
        let dir = std::env::temp_dir().join(format!("mark-select-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        // SAFETY: the ENV lock keeps other tests that read these variables out.
        unsafe {
            std::env::set_var("HOME", &dir);
            std::env::set_var("XDG_CONFIG_HOME", dir.join("cfg"));
            std::env::set_var("XDG_DATA_HOME", dir.join("data"));
        }
        let mut rt = Runtime::new(crate::app::init_test(), crate::ui::view, (1280.0, 1000.0), Env { system_dark: false, scale: 1.0 });
        rt.frame(1.0 / 60.0);
        rt.update(|s, _| {
            let a = s.active.clone().unwrap();
            s.edits.insert(a.clone(), rune::TextEdit::new(NOTE));
            s.vault.as_mut().unwrap().files.insert(a, NOTE.to_string());
            s.mode = crate::app::Mode::Preview;
        });
        frames(&mut rt);
        check(&mut rt);
        let _ = std::fs::remove_dir_all(&dir);
    }

    fn frames(rt: &mut Runtime<App>) {
        for _ in 0..4 {
            rt.frame(1.0 / 60.0);
        }
    }

    #[test]
    fn a_drag_across_blocks_selects_and_copies_them() {
        with_preview("drag", |rt| {
            let column = rt.presented("preview").expect("the preview").0;
            let (x, y) = (column[0] + 1.0, column[1] + 8.0);
            let end = (column[0] + column[2] - 2.0, column[1] + column[3] - 4.0);
            let clipboard = rune::clipboard::memory();
            rt.use_clipboard(&clipboard);
            rt.pointer_move(x, y);
            rt.pointer_down(x, y);
            frames(rt);
            rt.pointer_move(end.0, end.1);
            frames(rt);
            rt.pointer_up(end.0, end.1);
            frames(rt);
            let cmd = Mods { cmd: true, ctrl: !cfg!(target_os = "macos"), logo: cfg!(target_os = "macos"), ..Mods::default() };
            rt.key(KeyEvent { key: Key::Command('c'), mods: cmd });
            frames(rt);
            let copied = clipboard.text().expect("a copy");
            assert_eq!(
                copied.as_str(),
                "Title\n\nSome bold and code here, see Other.\n\n- one\n- [x] two\n\na\tb\n1\t2\n\nls -l\n\nquoted\n\nlast words"
            );
        });
    }

    #[test]
    fn a_click_on_a_link_or_a_tag_still_follows_it() {
        with_preview("links", |rt| {
            let click = |rt: &mut Runtime<App>, x: f32, y: f32| {
                rt.pointer_move(x, y);
                rt.pointer_down(x, y);
                rt.pointer_up(x, y);
                frames(rt);
            };
            rt.update(|s, _| {
                let a = s.active.clone().unwrap();
                let text = "[[Linked note]]\n\n#chip";
                s.edits.insert(a.clone(), rune::TextEdit::new(text));
                s.vault.as_mut().unwrap().files.insert(a, text.to_string());
            });
            frames(rt);
            let (x, y) = rt.find("tag-0").expect("a tag");
            click(rt, x, y);
            assert!(rt.state.tag_filter.contains("chip"), "a tag in a note filters the file tree");
            let before = rt.state.active.clone();
            let column = rt.presented("preview").expect("the preview").0;
            click(rt, column[0] + 20.0, column[1] + 12.0);
            assert_ne!(rt.state.active, before, "the link opens its note");
        });
    }

    #[test]
    fn a_click_on_a_checkbox_still_toggles_the_task() {
        with_preview("task", |rt| {
            let (x, y) = rt.find("box").expect("a task box");
            rt.pointer_move(x, y);
            rt.pointer_down(x, y);
            rt.pointer_up(x, y);
            frames(rt);
            assert!(rt.state.active_text().contains("- [ ] two"));
        });
    }
}

#[cfg(test)]
mod setup_and_sidebar_tests {
    use rune::{Env, Runtime};

    use crate::app::{App, Screen, Setup};

    fn home(name: &str) -> std::path::PathBuf {
        let dir = std::env::temp_dir().join(format!("mark-setup-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        // SAFETY: callers hold the ENV lock, which keeps other tests that read these out.
        unsafe {
            std::env::set_var("HOME", &dir);
            std::env::set_var("XDG_CONFIG_HOME", dir.join("cfg"));
            std::env::set_var("XDG_DATA_HOME", dir.join("data"));
        }
        dir
    }

    fn frames(rt: &mut Runtime<App>) {
        for _ in 0..4 {
            rt.frame(1.0 / 60.0);
        }
    }

    /// A first run asks for a folder, then for a backup; "No backup" opens the notes, and the
    /// next run goes straight to them.
    #[test]
    fn the_first_run_asks_for_a_folder_then_a_backup() {
        let _env = crate::scroll_tests::ENV.lock().unwrap_or_else(|e| e.into_inner());
        let dir = home("first");
        let mut rt = Runtime::new(crate::app::init(), crate::ui::view, (1100.0, 800.0), Env { system_dark: false, scale: 1.0 });
        frames(&mut rt);
        assert_eq!(rt.state.setup, Some(Setup::Folder));
        assert!(rt.find("setup-create").is_some() && rt.find("setup-open").is_some());
        let (x, y) = rt.find("setup-create").unwrap();
        rt.pointer_move(x, y);
        rt.pointer_down(x, y);
        rt.pointer_up(x, y);
        frames(&mut rt);
        rt.update(|s, tx| s.create_vault(tx));
        frames(&mut rt);
        assert_eq!(rt.state.setup, Some(Setup::Backup));
        assert!(dir.join("Documents/Notes").is_dir());
        for id in ["pv-none", "pv-icloud", "pv-gdrive", "pv-onedrive", "pv-dropbox", "pv-nextcloud", "pv-samba", "pv-sftp"] {
            assert!(rt.find(id).is_some(), "{id}");
        }
        let (x, y) = rt.find("setup-done").expect("No backup is the default");
        rt.pointer_move(x, y);
        rt.pointer_down(x, y);
        rt.pointer_up(x, y);
        frames(&mut rt);
        assert_eq!(rt.state.setup, None);
        assert_eq!(rt.state.screen, Screen::Vault);
        rt.update(|s, _| s.flush_all());
        drop(rt);
        let again = crate::app::init();
        assert_eq!(again.setup, None, "the setup shows once");
        assert_eq!(again.screen, Screen::Vault);
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// The sidebar has the search on top, the files under it and the tags last. A tag shows
    /// the notes that have it, and two tags the notes that have both.
    #[test]
    fn tags_filter_the_file_tree() {
        let _env = crate::scroll_tests::ENV.lock().unwrap_or_else(|e| e.into_inner());
        let dir = home("tags");
        let notes = dir.join("notes");
        std::fs::create_dir_all(notes.join("Work")).unwrap();
        std::fs::write(notes.join("Work/Plan.md"), "#work #urgent").unwrap();
        std::fs::write(notes.join("Work/Later.md"), "#work").unwrap();
        std::fs::write(notes.join("Home.md"), "#home").unwrap();
        let mut rt = Runtime::new(crate::app::init_test(), crate::ui::view, (1100.0, 800.0), Env { system_dark: false, scale: 1.0 });
        rt.update(move |s, tx| s.open_vault(notes, tx));
        frames(&mut rt);
        assert!(rt.find("search").is_some(), "the search field is on top");
        assert!(rt.find("vault-button").is_none() && rt.find("foot-settings").is_some() && rt.find("foot-new").is_none());
        let (x, y) = rt.find("foot-settings").expect("settings button is in the sidebar footer");
        rt.pointer_move(x, y);
        rt.pointer_down(x, y);
        rt.pointer_up(x, y);
        frames(&mut rt);
        assert!(rt.state.settings_open, "the sidebar settings button opens settings");
        rt.update(|s, _| s.settings_open = false);
        frames(&mut rt);
        let file = |rt: &Runtime<App>, p: &str| rt.find(&crate::folders::row_key("file", p)).is_some();
        let tap = |rt: &mut Runtime<App>, key: &str| {
            let (x, y) = rt.find(key).unwrap_or_else(|| panic!("{key}"));
            rt.pointer_move(x, y);
            rt.pointer_down(x, y);
            rt.pointer_up(x, y);
            frames(rt);
        };
        tap(&mut rt, "tag-work");
        assert!(file(&rt, "Work/Plan.md") && file(&rt, "Work/Later.md") && !file(&rt, "Home.md"));
        tap(&mut rt, "tag-urgent");
        assert!(file(&rt, "Work/Plan.md") && !file(&rt, "Work/Later.md"));
        tap(&mut rt, "tags-clear");
        assert!(file(&rt, "Home.md"));
        let _ = std::fs::remove_dir_all(&dir);
    }
}
