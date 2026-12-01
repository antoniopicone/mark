//! The places a backup can go, as Cloud Backup in try-ubuntu offers them: iCloud Drive, Google
//! Drive, OneDrive, Dropbox, Nextcloud, a Samba share and an SFTP server.
//!
//! iCloud Drive, OneDrive and Dropbox each have an app that keeps a folder on this computer in
//! step with the cloud, so Mark writes the backup into that folder and the app uploads it.
//! Google Drive signs in in the browser, as Nextcloud does, and Mark talks to its API
//! (`google.rs`). Mark finds the folder where each app puts it on macOS, Windows and Linux (where
//! try-ubuntu mounts the clouds in the home folder), and the folder can be chosen by hand.
//! A Samba share is a folder too, once the system mounted it. Nextcloud gets an app password
//! through its Login Flow v2, the sign-in Nextcloud's own apps use, and Mark talks WebDAV to
//! it. SFTP uses the system's `sftp` command with an SSH key.

use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use crate::store::home_dir;

/// How the files reach the place.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Via {
    /// Nothing: no backup.
    None,
    /// A folder on this computer that the cloud's app keeps in step.
    Folder,
    WebDav,
    Sftp,
    /// Google Drive's API, after a sign-in in the browser (`google.rs`).
    Google,
}

pub struct Provider {
    pub id: &'static str,
    pub name: &'static str,
    pub via: Via,
}

pub const PROVIDERS: [Provider; 8] = [
    Provider { id: "none", name: "No backup", via: Via::None },
    Provider { id: "icloud", name: "iCloud Drive", via: Via::Folder },
    Provider { id: "gdrive", name: "Google Drive", via: Via::Google },
    Provider { id: "onedrive", name: "OneDrive", via: Via::Folder },
    Provider { id: "dropbox", name: "Dropbox", via: Via::Folder },
    Provider { id: "nextcloud", name: "Nextcloud", via: Via::WebDav },
    Provider { id: "samba", name: "Samba", via: Via::Folder },
    Provider { id: "sftp", name: "SFTP", via: Via::Sftp },
];

pub fn provider(id: &str) -> &'static Provider {
    PROVIDERS.iter().find(|p| p.id == id).unwrap_or(&PROVIDERS[0])
}

/// The folders in `dir` whose names start with `prefix`, sorted.
fn entries(dir: &Path, prefix: &str) -> Vec<PathBuf> {
    let mut v: Vec<PathBuf> = std::fs::read_dir(dir)
        .map(|r| r.flatten().filter(|e| e.file_name().to_string_lossy().starts_with(prefix) && e.path().is_dir()).map(|e| e.path()).collect())
        .unwrap_or_default();
    v.sort();
    v
}

/// The cloud's folder on this computer, where its app keeps it.
pub fn detect(id: &str) -> Option<PathBuf> {
    let home = home_dir();
    let storage = home.join("Library/CloudStorage");
    let mut tries: Vec<PathBuf> = Vec::new();
    match id {
        "icloud" => {
            tries.push(home.join("Library/Mobile Documents/com~apple~CloudDocs"));
            tries.push(home.join("iCloudDrive"));
            tries.push(home.join("iCloud"));
        }
        "gdrive" => {
            // Google Drive for desktop: one folder per account, with "My Drive" in it under
            // the name of the system's language.
            for acct in entries(&storage, "GoogleDrive-") {
                let mine = ["My Drive", "Il mio Drive", "Mi unidad", "Meine Ablage", "Mon Drive", "Meu Drive"].iter().map(|n| acct.join(n)).find(|p| p.is_dir());
                tries.push(mine.unwrap_or(acct));
            }
            if cfg!(windows) {
                for letter in 'D'..='Z' {
                    tries.push(PathBuf::from(format!("{letter}:\\My Drive")));
                }
            }
            tries.push(home.join("Google Drive"));
            tries.push(home.join("GoogleDrive"));
        }
        "onedrive" => {
            if let Some(p) = std::env::var_os("OneDrive") {
                tries.push(PathBuf::from(p));
            }
            tries.extend(entries(&storage, "OneDrive"));
            tries.push(home.join("OneDrive"));
        }
        "dropbox" => {
            tries.push(storage.join("Dropbox"));
            tries.extend(entries(&storage, "Dropbox"));
            tries.push(home.join("Dropbox"));
        }
        _ => {}
    }
    tries.into_iter().find(|p| p.is_dir())
}

/// The cloud folder that holds `path`, if one does: a notes folder in iCloud Drive is already
/// backed up.
pub fn cloud_holding(path: &Path) -> Option<&'static str> {
    let real = path.canonicalize().unwrap_or_else(|_| path.to_path_buf());
    PROVIDERS.iter().filter(|p| (p.via == Via::Folder && p.id != "samba") || p.id == "gdrive").find(|p| {
        detect(p.id).is_some_and(|d| real.starts_with(d.canonicalize().unwrap_or(d)))
    }).map(|p| p.name)
}

/// Where the system mounts a Samba share, for `smb://server/share`: `/Volumes/share` on macOS,
/// GVFS's folder on Linux, and the UNC path itself on Windows.
pub fn samba_mount(address: &str) -> Option<PathBuf> {
    let a = address.trim().trim_start_matches("smb://").trim_start_matches("\\\\").replace('\\', "/");
    let mut parts = a.split('/').filter(|p| !p.is_empty());
    let (server, share) = (parts.next()?, parts.next()?);
    let rest: Vec<&str> = parts.collect();
    let base = if cfg!(target_os = "macos") {
        PathBuf::from("/Volumes").join(share)
    } else if cfg!(windows) {
        PathBuf::from(format!("\\\\{server}\\{share}"))
    } else {
        let uid = std::fs::metadata("/proc/self").map(|m| {
            #[cfg(unix)]
            {
                use std::os::unix::fs::MetadataExt;
                m.uid()
            }
            #[cfg(not(unix))]
            {
                let _ = m;
                0
            }
        });
        PathBuf::from(format!("/run/user/{}/gvfs/smb-share:server={},share={}", uid.unwrap_or(1000), server.to_lowercase(), share.to_lowercase()))
    };
    Some(rest.iter().fold(base, |p, r| p.join(r)))
}

/// Asks the system to mount a Samba share: Finder's Connect to Server on macOS, GIO on Linux.
pub fn mount_samba(address: &str) -> Result<(), String> {
    let a = address.trim();
    let url = if a.starts_with("smb://") { a.to_string() } else { format!("smb://{}", a.trim_start_matches("\\\\").replace('\\', "/")) };
    if url.len() < 8 || url.chars().any(|c| c.is_control() || c == ' ') {
        return Err("Write the share as smb://server/share.".into());
    }
    let (prog, args): (&str, Vec<&str>) = if cfg!(target_os = "macos") {
        ("open", vec![&url])
    } else if cfg!(windows) {
        return Ok(());
    } else {
        ("gio", vec!["mount", &url])
    };
    std::process::Command::new(prog).args(args).spawn().map(|_| ()).map_err(|e| format!("Could not ask the system to connect: {e}"))
}

// ---------- Nextcloud: Login Flow v2 ----------

/// Whether plain `http://` is all right for `url`: a server on this computer or on the local
/// network (a private address, `.local`, `.lan`, `.home.arpa`, or a name without a dot, as a
/// NAS has), where many home servers have no certificate. Anywhere else the app password
/// would cross the internet in the clear, so it must be `https://`.
pub fn local_http_ok(url: &str) -> bool {
    let rest = url.strip_prefix("http://").unwrap_or(url);
    let authority = rest.split('/').next().unwrap_or("");
    let host = if authority.starts_with('[') { authority.split(']').next().unwrap_or("").trim_start_matches('[') } else { authority.split(':').next().unwrap_or("") }.to_ascii_lowercase();
    if let Ok(ip) = host.parse::<std::net::IpAddr>() {
        return match ip {
            std::net::IpAddr::V4(v) => v.is_loopback() || v.is_private() || v.is_link_local() || (v.octets()[0] == 100 && (64..128).contains(&v.octets()[1])),
            std::net::IpAddr::V6(v) => v.is_loopback() || (v.segments()[0] & 0xfe00) == 0xfc00 || (v.segments()[0] & 0xffc0) == 0xfe80,
        };
    }
    !host.is_empty() && (host == "localhost" || !host.contains('.') || [".local", ".lan", ".home", ".internal", ".home.arpa", ".localhost"].iter().any(|t| host.ends_with(t)))
}

/// Whether Mark may talk to `url`: `https://`, or `http://` on the local network.
pub fn transport_ok(url: &str) -> bool {
    url.starts_with("https://") || (url.starts_with("http://") && local_http_ok(url))
}

/// The server's address, not a page of it: `cloud.example.com/index.php/apps/files` becomes
/// `https://cloud.example.com`. A typed `http://` stays for a server on the local network.
pub fn nextcloud_server(text: &str) -> Result<String, String> {
    let mut t = text.trim().trim_end_matches('/').to_string();
    if t.is_empty() {
        return Err("Enter the address of your Nextcloud.".into());
    }
    if !t.contains("://") {
        t = format!("https://{t}");
    }
    if !transport_ok(&t) {
        return Err("Outside your local network, Nextcloud must be reached over https://.".into());
    }
    for cut in ["/index.php", "/apps/", "/login", "/remote.php", "/status.php"] {
        if let Some(i) = t.find(cut) {
            t.truncate(i);
        }
    }
    let host = t.split("://").nth(1).unwrap_or("");
    if host.is_empty() || host.contains(|c: char| c.is_whitespace() || c == '@') {
        return Err("That does not look like a server address.".into());
    }
    Ok(t.trim_end_matches('/').to_string())
}

/// The WebDAV root of a user's files. `user` is the account's id, which can differ from the
/// name it signs in with (an email address).
pub fn nextcloud_dav(server: &str, user: &str) -> String {
    format!("{}/remote.php/dav/files/{}", server.trim_end_matches('/'), super::sign::uri_encode(user, false))
}

/// A started sign-in: the page to open in the browser, and what to poll.
pub struct Flow {
    pub login: String,
    token: String,
    endpoint: String,
    /// The server, as `status.php` found it after any redirect.
    base: String,
}

/// An approved sign-in.
#[derive(Debug, PartialEq)]
pub struct Login {
    pub server: String,
    /// The name the account signs in with, for Basic auth.
    pub user: String,
    /// The account's id, for its WebDAV folder.
    pub user_id: String,
    pub app_password: String,
}

/// A JSON answer, read up to 64 KB.
fn json(resp: ureq::Response) -> Option<serde_json::Value> {
    use std::io::Read;
    let mut buf = Vec::new();
    resp.into_reader().take(64 * 1024).read_to_end(&mut buf).ok()?;
    serde_json::from_slice(&buf).ok()
}

fn agent() -> ureq::Agent {
    ureq::AgentBuilder::new().timeout_connect(Duration::from_secs(15)).timeout(Duration::from_secs(30)).user_agent("Mark").build()
}

/// A request's error in a sentence.
fn say(server: &str, e: ureq::Error) -> String {
    match e {
        ureq::Error::Status(code, _) => format!("{server} answered {code}."),
        ureq::Error::Transport(t) => {
            let m = t.to_string();
            if m.to_lowercase().contains("certificate") || m.to_lowercase().contains("tls") {
                format!("The secure connection to {server} failed: its certificate is not valid. {m}")
            } else {
                format!("Could not reach {server}: {m}")
            }
        }
    }
}

/// Where Nextcloud really is: `status.php` answers there, after any redirect (to `www.`, to a
/// folder such as `/nextcloud`, or from `http` to `https`). A server on the local network
/// with no certificate is tried over `http://` too.
pub fn nextcloud_find(typed: &str) -> Result<String, String> {
    let server = nextcloud_server(typed)?;
    let try_at = |base: &str| -> Result<String, String> {
        let resp = agent().get(&format!("{base}/status.php")).call().map_err(|e| say(base, e))?;
        let final_url = resp.get_url().to_string();
        let v = json(resp).ok_or_else(|| format!("{base} is not a Nextcloud server: status.php has no answer Mark knows."))?;
        if v.get("installed").and_then(|x| x.as_bool()) != Some(true) {
            return Err(format!("{base} is not a Nextcloud server, or it is not set up yet."));
        }
        if v.get("maintenance").and_then(|x| x.as_bool()) == Some(true) {
            return Err(format!("{base} is in maintenance mode. Try again later."));
        }
        let found = final_url.split("/status.php").next().unwrap_or(base).trim_end_matches('/').to_string();
        if !transport_ok(&found) {
            return Err(format!("{base} sends Mark to {found}, which is not https://."));
        }
        Ok(found)
    };
    match try_at(&server) {
        Ok(b) => Ok(b),
        Err(e) if !typed.contains("://") && local_http_ok(&server.replacen("https://", "http://", 1)) => {
            try_at(&server.replacen("https://", "http://", 1)).map_err(|_| e)
        }
        Err(e) => Err(e),
    }
}

/// A link Nextcloud gave for the sign-in, made safe to follow: `https://`, or the server's own
/// scheme on its own host. A server behind a proxy often names itself with `http://`; on its
/// own host that becomes the scheme Mark reached it with.
fn flow_link(base: &str, link: &str) -> Result<String, String> {
    let host = |u: &str| u.split("://").nth(1).and_then(|r| r.split('/').next()).unwrap_or("").to_ascii_lowercase();
    let scheme = base.split("://").next().unwrap_or("https");
    let link = if host(link) == host(base) && link.starts_with("http://") && scheme == "https" { link.replacen("http://", "https://", 1) } else { link.to_string() };
    if transport_ok(&link) { Ok(link) } else { Err(format!("Nextcloud asked Mark to use {link}, which is not https://. Set overwriteprotocol to https in its config.php.")) }
}

pub fn nextcloud_start(typed: &str) -> Result<Flow, String> {
    let base = nextcloud_find(typed)?;
    let url = format!("{base}/index.php/login/v2");
    // An empty body with its length: some proxies refuse a POST without one.
    let resp = agent().post(&url).send_string("").map_err(|e| match e {
        ureq::Error::Status(404, _) => format!("{base} has no Nextcloud sign-in (Login Flow v2). Nextcloud 16 or newer has it."),
        e => say(&base, e),
    })?;
    let v = json(resp).ok_or_else(|| format!("{base} did not answer as Nextcloud does."))?;
    let s = |p: &str| v.pointer(p).and_then(|x| x.as_str()).map(str::to_string);
    let (Some(login), Some(token), Some(endpoint)) = (s("/login"), s("/poll/token"), s("/poll/endpoint")) else {
        return Err(format!("{base} did not answer as Nextcloud does."));
    };
    Ok(Flow { login: flow_link(&base, &login)?, token, endpoint: flow_link(&base, &endpoint)?, base })
}

/// The account's id, which its WebDAV folder is named after. It can differ from the name it
/// signs in with, such as an email address. The name itself when the server does not say.
fn nextcloud_user_id(base: &str, user: &str, pass: &str) -> String {
    use base64::Engine;
    let auth = format!("Basic {}", base64::engine::general_purpose::STANDARD.encode(format!("{user}:{pass}")));
    agent()
        .get(&format!("{base}/ocs/v2.php/cloud/user?format=json"))
        .set("Authorization", &auth)
        .set("OCS-APIRequest", "true")
        .call()
        .ok()
        .and_then(json)
        .and_then(|v| v.pointer("/ocs/data/id").and_then(|x| x.as_str()).map(str::to_string))
        .filter(|id| !id.is_empty())
        .unwrap_or_else(|| user.to_string())
}

/// Waits for the person to approve in the browser, up to 20 minutes, or until `stop`.
pub fn nextcloud_poll(flow: &Flow, stop: &std::sync::atomic::AtomicBool) -> Result<Login, String> {
    let deadline = Instant::now() + Duration::from_secs(20 * 60);
    let a = agent();
    let mut failures = 0;
    while Instant::now() < deadline {
        if stop.load(std::sync::atomic::Ordering::Relaxed) {
            return Err("Sign-in cancelled.".into());
        }
        match a.post(&flow.endpoint).send_form(&[("token", flow.token.as_str())]) {
            Ok(resp) => {
                let v = json(resp).ok_or_else(|| "Nextcloud sent an answer Mark cannot read.".to_string())?;
                let s = |k: &str| v.get(k).and_then(|x| x.as_str()).unwrap_or("").to_string();
                let (user, app_password) = (s("loginName"), s("appPassword"));
                if user.is_empty() || app_password.is_empty() {
                    return Err("Nextcloud sent an answer Mark cannot read.".into());
                }
                let user_id = nextcloud_user_id(&flow.base, &user, &app_password);
                return Ok(Login { server: flow.base.clone(), user, user_id, app_password });
            }
            // 404: not approved yet.
            Err(ureq::Error::Status(404, _)) => failures = 0,
            Err(ureq::Error::Status(code, _)) => return Err(format!("Nextcloud answered {code} while Mark waited for the sign-in.")),
            // The network can drop for a while; a long outage ends the wait.
            Err(e) => {
                failures += 1;
                if failures > 15 {
                    return Err(say(&flow.base, e));
                }
            }
        }
        std::thread::sleep(Duration::from_secs(2));
    }
    Err("The sign-in took too long. Try again.".into())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn nextcloud_addresses_are_cleaned_up() {
        assert_eq!(nextcloud_server("cloud.example.com").unwrap(), "https://cloud.example.com");
        assert_eq!(nextcloud_server("https://cloud.example.com/index.php/apps/files/").unwrap(), "https://cloud.example.com");
        assert_eq!(nextcloud_server("https://example.com/nextcloud/login").unwrap(), "https://example.com/nextcloud");
        assert!(nextcloud_server("http://cloud.example.com").is_err(), "no plain http on the internet");
        assert_eq!(nextcloud_server("http://192.168.1.20/nextcloud/").unwrap(), "http://192.168.1.20/nextcloud");
        assert!(nextcloud_server("http://nas.local").is_ok() && nextcloud_server("http://nas").is_ok());
        assert!(local_http_ok("http://10.0.0.5:8080/x") && local_http_ok("http://[::1]/") && local_http_ok("http://100.100.1.2"));
        assert!(!local_http_ok("http://8.8.8.8") && !local_http_ok("http://cloud.example.com"));
        assert_eq!(flow_link("https://c.example", "http://c.example/login/v2/poll").unwrap(), "https://c.example/login/v2/poll");
        assert!(flow_link("https://c.example", "http://evil.example/poll").is_err());
        assert!(nextcloud_server("").is_err());
        assert_eq!(nextcloud_dav("https://c.example", "anna b"), "https://c.example/remote.php/dav/files/anna%20b");
    }

    #[test]
    fn samba_shares_mount_where_the_system_puts_them() {
        let p = samba_mount("smb://nas.local/Backups/Mark").unwrap();
        if cfg!(target_os = "macos") {
            assert_eq!(p, PathBuf::from("/Volumes/Backups/Mark"));
        }
        assert!(samba_mount("smb://nas.local").is_none());
    }

    #[test]
    fn every_provider_has_one_id() {
        let ids: std::collections::BTreeSet<&str> = PROVIDERS.iter().map(|p| p.id).collect();
        assert_eq!(ids.len(), PROVIDERS.len());
        assert_eq!(provider("unknown").id, "none");
    }
}

/// Nextcloud's whole sign-in against a real server, then a sync through it: Mark starts the
/// flow, a stand-in for the browser approves it (with the session the login page made and an
/// app password of the account), and Mark polls, signs in and syncs. Run with
/// `MARK_NC_URL=http://localhost:8089 MARK_NC_USER=admin MARK_NC_PASS=… cargo test live_nextcloud -- --ignored --nocapture`.
#[cfg(test)]
mod live {
    use super::*;

    fn curl(args: &[&str]) -> String {
        let out = std::process::Command::new("curl").arg("-s").args(args).output().expect("curl");
        String::from_utf8_lossy(&out.stdout).into_owned()
    }

    /// What a person does in the browser: open the page, and approve Mark.
    fn approve(login: &str, user: &str, pass: &str) {
        use base64::Engine;
        let jar = std::env::temp_dir().join(format!("mark-nc-jar-{}", std::process::id()));
        let jar = jar.to_string_lossy().into_owned();
        let page = curl(&["-c", &jar, "-b", &jar, "-L", login]);
        let csrf = page.split("data-requesttoken=\"").nth(1).and_then(|r| r.split('"').next()).expect("the page's CSRF token").to_string();
        let state = page.split("initial-state-core-loginFlowAuth\" value=\"").nth(1).and_then(|r| r.split('"').next()).expect("the flow page");
        let state: serde_json::Value = serde_json::from_slice(&base64::engine::general_purpose::STANDARD.decode(state).unwrap()).unwrap();
        let token = curl(&["-u", &format!("{user}:{pass}"), "-H", "OCS-APIRequest: true", &format!("{}/ocs/v2.php/core/getapppassword?format=json", login.split("/login/").next().unwrap())]);
        let token: serde_json::Value = serde_json::from_str(&token).unwrap();
        let app = token.pointer("/ocs/data/apppassword").and_then(|v| v.as_str()).expect("an app password");
        let url = state["appTokenUrl"].as_str().unwrap();
        curl(&["-c", &jar, "-b", &jar, "-X", "POST", "-H", &format!("requesttoken: {csrf}"), url, "--data-urlencode", &format!("stateToken={}", state["stateToken"].as_str().unwrap()), "--data-urlencode", &format!("user={user}"), "--data-urlencode", &format!("password={app}")]);
        let _ = std::fs::remove_file(&jar);
    }

    /// The same in the app: the button, the browser it opens, and the settings after.
    #[test]
    #[ignore]
    fn live_nextcloud_login_in_the_app() {
        let (Ok(url), Ok(user), Ok(pass)) = (std::env::var("MARK_NC_URL"), std::env::var("MARK_NC_USER"), std::env::var("MARK_NC_PASS")) else { return };
        let _env = crate::scroll_tests::ENV.lock().unwrap_or_else(|e| e.into_inner());
        let dir = std::env::temp_dir().join(format!("mark-nc-app-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        // SAFETY: the ENV lock keeps other tests that read these variables out.
        unsafe {
            std::env::set_var("HOME", &dir);
            std::env::set_var("XDG_CONFIG_HOME", dir.join("cfg"));
            std::env::set_var("XDG_DATA_HOME", dir.join("data"));
        }
        let mut rt = rune::Runtime::new(crate::app::init_sample(), crate::ui::view, (1100.0, 800.0), rune::Env { system_dark: false, scale: 1.0 });
        rt.poll = Some(|s: &mut crate::app::App, t, tx| s.poll(t, tx));
        rt.update(move |s, _| {
            s.settings_open = true;
            s.set_sec = crate::app::Sec::Sync;
            crate::ui::settings_sync::choose_provider(s, "nextcloud");
            crate::ui::settings_sync::set_cfg(s, "server", url.clone());
        });
        let tap = |rt: &mut rune::Runtime<crate::app::App>, key: &str| {
            let (x, y) = rt.find(key).unwrap_or_else(|| panic!("{key}"));
            rt.pointer_move(x, y);
            rt.pointer_down(x, y);
            rt.pointer_up(x, y);
        };
        rt.frame(1.0 / 60.0);
        tap(&mut rt, "nc-in");
        let mut opened = Vec::new();
        for _ in 0..500 {
            rt.frame(1.0 / 60.0);
            opened.extend(rt.take_url_requests());
            if !opened.is_empty() { break; }
            std::thread::sleep(Duration::from_millis(10));
        }
        let status = |rt: &mut rune::Runtime<crate::app::App>| {
            let mut out = String::new();
            rt.update_if(|s, _| { out = format!("{:?}", s.sync_status); false });
            out
        };
        println!("opened {opened:?}, status {}", status(&mut rt));
        approve(opened.first().expect("the app opens the sign-in page"), &user, &pass);
        let mut connected = false;
        for _ in 0..1500 {
            rt.frame(1.0 / 60.0);
            rt.update_if(|s, _| { connected = s.settings().sync.connected; false });
            if connected { break; }
            std::thread::sleep(Duration::from_millis(10));
        }
        println!("status after: {}", status(&mut rt));
        assert!(connected);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    #[ignore]
    fn live_nextcloud_login() {
        let (Ok(url), Ok(user), Ok(pass)) = (std::env::var("MARK_NC_URL"), std::env::var("MARK_NC_USER"), std::env::var("MARK_NC_PASS")) else { return };
        let flow = nextcloud_start(&url).unwrap();
        println!("open {}", flow.login);
        let login_url = flow.login.clone();
        let t = std::thread::spawn(move || {
            std::thread::sleep(Duration::from_secs(3));
            approve(&login_url, &user, &pass);
        });
        let stop = std::sync::atomic::AtomicBool::new(false);
        let login = nextcloud_poll(&flow, &stop).unwrap();
        t.join().unwrap();
        println!("signed in: server {} user {}", login.server, login.user);
        let mut cfg = std::collections::BTreeMap::new();
        cfg.insert("server".to_string(), login.server.clone());
        cfg.insert("user".to_string(), login.user.clone());
        cfg.insert("appPassword".to_string(), login.app_password.clone());
        let r = super::super::Remote { provider: "nextcloud".into(), cfg, prefix: super::super::clean_prefix(&format!("Mark/Live test {}", std::process::id())), encrypt: false, pass: String::new() };
        println!("test: {:?}", super::super::test(&r, 1, false));
        let root = std::env::temp_dir().join(format!("mark-nc-live-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        std::fs::create_dir_all(&root).unwrap();
        std::fs::write(root.join("Hello.md"), "# Hello from Mark").unwrap();
        let out = super::super::run(&r, &root, "live", &Default::default()).unwrap();
        println!("uploaded {}", out.uploaded);
        assert_eq!(out.uploaded, 1);
    }
}
