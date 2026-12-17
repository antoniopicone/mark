//! What Mark keeps between runs: settings, known folders and each folder's open tabs.
//! It lives in the user's config folder as `state.json`, never inside a notes folder.

use std::collections::BTreeMap;
use std::path::PathBuf;

use serde::{Deserialize, Serialize};

fn yes() -> bool {
    true
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct Settings {
    /// Interface language: `"auto"` (OS locale), `"en"`, or `"it"`.
    pub language: String,
    /// light, dark or system.
    pub theme: String,
    /// The theme for light mode. None picks Paper, or Omarchy's theme under "Match system".
    pub light_theme: Option<String>,
    /// The theme for dark mode. None picks Ink, or Omarchy's theme under "Match system".
    pub dark_theme: Option<String>,
    /// `#rrggbb`, or empty for the theme's own accent.
    pub accent: String,
    pub font: String,
    pub size: u32,
    pub width: String,
    pub preview_font: String,
    pub spellcheck: bool,
    pub continue_lists: bool,
    pub dim_focus: bool,
    pub typewriter: bool,
    /// The formatting toolbar above the note, in source mode.
    pub toolbar: bool,
    pub update_links: bool,
    pub new_folder: String,
    /// Ask GitHub for new releases, and show the Update button.
    pub check_updates: bool,
    pub sync: Sync,
    pub mcp: Mcp,
}

impl Default for Settings {
    fn default() -> Self {
        Settings {
            language: "auto".into(),
            theme: "light".into(),
            light_theme: None,
            dark_theme: None,
            accent: String::new(),
            font: "plex".into(),
            size: 16,
            width: "readable".into(),
            preview_font: "serif".into(),
            spellcheck: false,
            continue_lists: true,
            dim_focus: true,
            typewriter: true,
            toolbar: true,
            update_links: true,
            new_folder: String::new(),
            check_updates: true,
            sync: Sync::default(),
            mcp: Mcp::default(),
        }
    }
}

#[derive(Clone, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct Sync {
    pub provider: String,
    /// Provider id to field key to value.
    pub cfg: BTreeMap<String, BTreeMap<String, String>>,
    pub when: String,
    pub encrypt: bool,
    pub pass: String,
    /// The last "Test connection" passed with these settings.
    pub connected: bool,
    /// When the last sync finished, in milliseconds since 1970.
    pub last_sync: Option<i64>,
    /// The remote folder of each notes folder, by its path. A notes folder without one uses
    /// `mark/<folder name>/`, so two notes folders never share a remote folder by accident.
    pub folders: BTreeMap<String, String>,
}

impl Default for Sync {
    fn default() -> Self {
        Sync { provider: "none".into(), cfg: BTreeMap::new(), when: "save".into(), encrypt: false, pass: String::new(), connected: false, last_sync: None, folders: BTreeMap::new() }
    }
}

#[derive(Clone, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct Mcp {
    pub enabled: bool,
    pub transport: String,
    pub port: String,
    pub access: String,
    pub confirm: bool,
    /// Folders apps cannot see. An empty string is the folder root.
    pub hidden: Vec<String>,
    pub token: String,
    pub tools: BTreeMap<String, bool>,
}

/// Prints no passphrase and no provider keys, so a debug print cannot leak them.
impl std::fmt::Debug for Sync {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Sync")
            .field("provider", &self.provider)
            .field("when", &self.when)
            .field("encrypt", &self.encrypt)
            .field("connected", &self.connected)
            .field("last_sync", &self.last_sync)
            .finish_non_exhaustive()
    }
}

/// Prints no access token.
impl std::fmt::Debug for Mcp {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Mcp")
            .field("enabled", &self.enabled)
            .field("transport", &self.transport)
            .field("port", &self.port)
            .field("access", &self.access)
            .field("confirm", &self.confirm)
            .field("hidden", &self.hidden)
            .field("tools", &self.tools)
            .finish_non_exhaustive()
    }
}

pub const MCP_TOOLS: [(&str, &str, bool); 8] = [
    ("list_notes", "List notes and folders", false),
    ("read_note", "Read a note as Markdown", false),
    ("search_notes", "Full-text and tag search", false),
    ("get_backlinks", "Find notes that link to a note", false),
    ("create_note", "Create a new note", true),
    ("update_note", "Replace or append to a note", true),
    ("rename_note", "Rename a note and update links", true),
    ("delete_note", "Move a note to the trash", true),
];

impl Default for Mcp {
    fn default() -> Self {
        let on = ["list_notes", "read_note", "search_notes", "get_backlinks", "create_note", "update_note"];
        Mcp {
            enabled: false,
            transport: "stdio".into(),
            port: "3917".into(),
            access: "read".into(),
            confirm: true,
            hidden: Vec::new(),
            token: new_token(),
            tools: MCP_TOOLS.iter().map(|(id, _, _)| (id.to_string(), on.contains(id))).collect(),
        }
    }
}

impl Mcp {
    /// Whether a connected app may call `tool`, given the access level.
    pub fn allows(&self, tool: &str) -> bool {
        let write = MCP_TOOLS.iter().find(|t| t.0 == tool).is_some_and(|t| t.2);
        (!write || self.access == "write") && self.tools.get(tool).copied().unwrap_or(false)
    }
}

/// A random `qk_` token, 28 characters from an unambiguous alphabet (about 141 bits).
/// The bytes come from the system's secure random source on every platform, Windows too, and
/// bytes past the largest multiple of the alphabet's size are dropped, so every character is
/// equally likely.
pub fn new_token() -> String {
    const A: &[u8] = b"abcdefghijkmnopqrstuvwxyz23456789";
    let limit = (256 / A.len() * A.len()) as u8;
    let mut t = String::from("qk_");
    while t.len() < 3 + 28 {
        for b in crate::sync::crypto::random(32) {
            if b < limit && t.len() < 3 + 28 {
                t.push(A[b as usize % A.len()] as char);
            }
        }
    }
    t
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct VaultRef {
    pub name: String,
    pub path: PathBuf,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Default)]
#[serde(default)]
pub struct Session {
    pub tabs: Vec<String>,
    pub active: Option<String>,
    pub recent: Vec<String>,
    pub expanded: Vec<String>,
    /// Pinned notes, in the order they were pinned.
    pub pinned: Vec<String>,
    /// The Pinned group in the tree is closed.
    pub pins_closed: bool,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct Persist {
    pub vaults: Vec<VaultRef>,
    /// The folder open when Mark quit. None opens the welcome screen.
    pub last: Option<PathBuf>,
    pub sessions: BTreeMap<String, Session>,
    pub mode: String,
    #[serde(default = "yes")]
    pub left_open: bool,
    #[serde(default = "yes")]
    pub right_open: bool,
    pub settings: Settings,
    /// Legacy: set once the first run seeded a folder. Kept for state migration.
    #[serde(default)]
    pub seeded: bool,
    /// The first-run setup is done: a notes folder, and a backup or none.
    pub onboarded: bool,
    /// The version that installed an update and restarted. The new version reads it once.
    pub updated_from: Option<String>,
    /// Folders Mark first opened only to show a file in them. They do not sync until the
    /// person turns sync on for them.
    pub sync_held: std::collections::BTreeSet<PathBuf>,
}

impl Default for Persist {
    fn default() -> Self {
        Persist {
            vaults: Vec::new(),
            last: None,
            sessions: BTreeMap::new(),
            mode: "source".into(),
            left_open: true,
            right_open: true,
            settings: Settings::default(),
            seeded: false,
            onboarded: false,
            updated_from: None,
            sync_held: Default::default(),
        }
    }
}

pub fn dirs() -> Option<rune::dirs::AppDirs> {
    rune::dirs::AppDirs::new("mark")
}

fn state_path() -> Option<PathBuf> {
    if let Ok(p) = std::env::var("MARK_STATE") {
        return Some(PathBuf::from(p));
    }
    dirs().map(|d| d.config().join("state.json"))
}

pub fn load() -> Persist {
    let Some(p) = state_path() else { return Persist::default() };
    std::fs::read(&p).ok().and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_default()
}

/// Writes the state file atomically, readable only by the user (it can hold sync keys).
pub fn save(p: &Persist) -> std::io::Result<()> {
    let Some(path) = state_path() else { return Ok(()) };
    if let Some(d) = path.parent() {
        std::fs::create_dir_all(d)?;
    }
    let tmp = path.with_extension("json.tmp");
    let bytes = serde_json::to_vec_pretty(p).unwrap_or_default();
    // The file is made readable by the user only, before any byte goes in, so the sync keys
    // are never readable by other accounts, not even for a moment.
    let mut opts = std::fs::OpenOptions::new();
    opts.write(true).create(true).truncate(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        opts.mode(0o600);
    }
    {
        use std::io::Write;
        let mut f = opts.open(&tmp)?;
        // A tmp file left by an older version keeps its mode, so set it again.
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            f.set_permissions(std::fs::Permissions::from_mode(0o600))?;
        }
        f.write_all(&bytes)?;
    }
    std::fs::rename(&tmp, &path)
}

/// `~/Documents`, or the XDG documents folder on Linux.
pub fn documents_dir() -> PathBuf {
    let home = std::env::var_os("HOME").or_else(|| std::env::var_os("USERPROFILE")).map(PathBuf::from).unwrap_or_default();
    if cfg!(target_os = "linux") {
        if let Ok(conf) = std::fs::read_to_string(home.join(".config/user-dirs.dirs")) {
            for line in conf.lines() {
                if let Some(v) = line.strip_prefix("XDG_DOCUMENTS_DIR=") {
                    let v = v.trim_matches('"').replace("$HOME", &home.to_string_lossy());
                    if !v.is_empty() {
                        return PathBuf::from(v);
                    }
                }
            }
        }
    }
    home.join("Documents")
}

/// A path with the home folder written as `~`.
pub fn tilde(p: &std::path::Path) -> String {
    let home = std::env::var_os("HOME").map(PathBuf::from);
    match home {
        Some(h) if !h.as_os_str().is_empty() && p.starts_with(&h) => {
            let rest = p.strip_prefix(&h).unwrap_or(p);
            if rest.as_os_str().is_empty() { "~".into() } else { format!("~/{}", rest.to_string_lossy()) }
        }
        _ => p.to_string_lossy().into_owned(),
    }
}

/// The home folder: `HOME`, or `USERPROFILE` on Windows.
pub fn home_dir() -> PathBuf {
    std::env::var_os("HOME").filter(|h| !h.is_empty()).or_else(|| std::env::var_os("USERPROFILE")).map(PathBuf::from).unwrap_or_default()
}

/// A path typed with `~` at the start, as the home folder.
pub fn expand_tilde(p: &str) -> String {
    match p.strip_prefix("~/").or_else(|| (p == "~").then_some("")) {
        Some(rest) => home_dir().join(rest).to_string_lossy().into_owned(),
        None => p.to_string(),
    }
}
