//! The macOS menu bar: Settings in the app menu, a File menu and a View menu, with every name
//! (Rune's standard items too) in the language of the settings. Other systems have no native
//! menu bar; there the same commands are in the command palette and on their keys.

use std::sync::OnceLock;
use std::sync::atomic::{AtomicU8, Ordering};

use rune::{AppHandle, Label, MenuItem, Shortcut, Tx};

use crate::app::{App, Screen};
use crate::i18n::Lang;

static HANDLE: OnceLock<AppHandle<App>> = OnceLock::new();
/// The language the menus speak: 0 English, 1 Italian.
static LANG: AtomicU8 = AtomicU8::new(0);

/// What the menu shows, so it is built again only when this changes.
#[derive(Clone, Copy, PartialEq, Eq, Default)]
pub struct Shown {
    lang: Option<Lang>,
    vault: bool,
    doc: bool,
    focus: bool,
}

/// Keeps the handle for later menu changes, and names Rune's own items.
pub fn install(handle: AppHandle<App>) {
    let _ = HANDLE.set(handle);
    rune::set_labels(|label| {
        if LANG.load(Ordering::Relaxed) == 0 {
            return None;
        }
        Some(
            match label {
                Label::Menu("File") => "File",
                Label::Menu("View") => "Visualizza",
                Label::Menu("Edit") => "Modifica",
                Label::Menu("Window") => "Finestra",
                Label::Menu("Help") => "Aiuto",
                Label::About(name) => return Some(format!("Informazioni su {name}")),
                Label::Hide(name) => return Some(format!("Nascondi {name}")),
                Label::Quit(name) => return Some(format!("Esci da {name}")),
                Label::Services => "Servizi",
                Label::HideOthers => "Nascondi altre",
                Label::ShowAll => "Mostra tutte",
                Label::Minimize => "Contrai",
                Label::Close => "Chiudi",
                Label::Cut => "Taglia",
                Label::Copy => "Copia",
                Label::Paste => "Incolla",
                Label::SelectAll => "Seleziona tutto",
                Label::Undo => "Annulla",
                Label::Redo => "Ripeti",
                Label::LearnSpelling => "Impara ortografia",
                Label::NoGuesses => "Nessun suggerimento",
                Label::Spellcheck => "Controllo ortografia",
                Label::SpellcheckLanguages => "Lingue",
                _ => return None,
            }
            .to_string(),
        )
    });
}

fn key(s: &str) -> Shortcut {
    s.parse().expect("a valid shortcut")
}

/// The items for the state as `shown` describes it.
fn items(l: Lang, shown: Shown) -> Vec<MenuItem<App>> {
    // The window's own keys go first (`on_key`, text fields), so a key runs its command once.
    vec![
        MenuItem::new(l.t("menu.settings"), |s: &mut App, _: &mut Tx| s.open_settings()).id("settings").key_equivalent(key("mod+,")).keys_first().enabled(shown.vault),
        MenuItem::new(l.t("menu.new_note"), |s: &mut App, tx: &mut Tx| s.new_note(None, tx)).id("new-note").menu("File").key_equivalent(key("mod+n")).keys_first().enabled(shown.vault),
        MenuItem::new(l.t("menu.new_folder"), |s: &mut App, tx: &mut Tx| s.start_new_folder("", tx)).id("new-folder").menu("File").enabled(shown.vault),
        MenuItem::separator().menu("File"),
        MenuItem::new(l.t("menu.open_folder"), |s: &mut App, tx: &mut Tx| s.open_folder_dialog(tx)).id("open-folder").menu("File"),
        MenuItem::new(l.t("menu.change_folder"), |s: &mut App, tx: &mut Tx| s.go_welcome(tx)).id("change-folder").menu("File").enabled(shown.vault),
        MenuItem::new(l.t("menu.normal"), |s: &mut App, tx: &mut Tx| s.set_focus(false, tx)).id("view-normal").menu("View").checked(!shown.focus).enabled(shown.doc),
        MenuItem::new(l.t("menu.focus"), |s: &mut App, tx: &mut Tx| s.set_focus(true, tx)).id("view-focus").menu("View").key_equivalent(key("mod+.")).keys_first().checked(shown.focus).enabled(shown.doc),
    ]
}

/// Builds the menu again when what it shows changed. Runs before each frame.
pub fn refresh(s: &App, last: &mut Shown) {
    let Some(handle) = HANDLE.get() else { return };
    let lang = s.lang();
    let doc = s.screen == Screen::Vault && s.active.as_ref().is_some_and(|a| s.files().contains_key(a));
    let shown = Shown { lang: Some(lang), vault: s.screen == Screen::Vault && s.setup.is_none(), doc, focus: s.focus && doc };
    if shown == *last {
        return;
    }
    LANG.store(if lang == Lang::It { 1 } else { 0 }, Ordering::Relaxed);
    // Unsupported off macOS, and NotRunning before the window: both leave nothing to do.
    if handle.set_menu(items(lang, shown)).is_ok() {
        *last = shown;
    }
}
