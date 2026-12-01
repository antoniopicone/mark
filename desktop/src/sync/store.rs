//! Where a backup goes: a folder on this computer (the folder a cloud's own app keeps in step,
//! such as iCloud Drive, Google Drive, OneDrive or Dropbox, or a mounted Samba share), a
//! Nextcloud server over WebDAV, or an SFTP server. Each one gets, puts and deletes files under
//! the remote folder (the prefix).

use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::time::Duration;

use super::sign::uri_encode;

/// Shared by the sync's worker threads, so each call takes `&self`.
pub trait Store: Send + Sync {
    /// The object's bytes, or None when it does not exist.
    fn get(&self, key: &str) -> Result<Option<Vec<u8>>, String>;
    fn put(&self, key: &str, body: &[u8]) -> Result<(), String>;
    fn delete(&self, key: &str) -> Result<(), String>;
    /// Where the files go, for messages: "iCloud Drive", a server's name.
    fn place(&self) -> String;
}

fn agent() -> ureq::Agent {
    ureq::AgentBuilder::new().timeout_connect(Duration::from_secs(15)).timeout(Duration::from_secs(120)).build()
}

/// A request that did not get an answer, and whether another try can help.
struct Fail {
    msg: String,
    again: bool,
}

/// Runs `once` up to 5 times. It tries again after 0.5, 1, 2 and 4 seconds when the service
/// is busy (429, 500, 502, 503, 504) or the connection failed. Object stores send these now
/// and then, and one of them must not fail a sync of hundreds of notes.
fn retry(mut once: impl FnMut() -> Result<(u16, Vec<u8>), Fail>) -> Result<(u16, Vec<u8>), String> {
    let waits = [0.5, 1.0, 2.0, 4.0];
    let scale = if cfg!(test) { 0.002 } else { 1.0 };
    let mut i = 0;
    loop {
        let r = once();
        let again = match &r {
            Ok((code, _)) => matches!(code, 429 | 500 | 502 | 503 | 504),
            Err(f) => f.again,
        };
        if !again || i == waits.len() {
            return r.map_err(|f| f.msg);
        }
        std::thread::sleep(Duration::from_secs_f64(waits[i] * scale));
        i += 1;
    }
}

/// One request: status and body. Transport failures become errors with a plain message.
fn send(req: ureq::Request, body: Option<&[u8]>) -> Result<(u16, Vec<u8>), Fail> {
    let res = match body {
        Some(b) => req.send_bytes(b),
        None => req.call(),
    };
    let resp = match res {
        Ok(r) => r,
        Err(ureq::Error::Status(_, r)) => r,
        Err(ureq::Error::Transport(t)) => {
            let host = t.url().and_then(|u| u.host_str().map(|h| u.port().map_or(h.to_string(), |p| format!("{h}:{p}")))).unwrap_or_else(|| "the server".into());
            let why = match t.kind() {
                ureq::ErrorKind::Dns => "The host name does not resolve. Check the endpoint and the region.".to_string(),
                ureq::ErrorKind::InvalidUrl | ureq::ErrorKind::UnknownScheme => "The endpoint is not a valid URL.".to_string(),
                ureq::ErrorKind::ConnectionFailed => match t.message() {
                    Some(m) if m.to_lowercase().contains("certificate") || m.to_lowercase().contains("tls") => format!("The TLS check failed: {m}."),
                    _ => "The connection was refused or timed out.".to_string(),
                },
                _ => "The connection broke.".to_string(),
            };
            let again = !matches!(t.kind(), ureq::ErrorKind::Dns | ureq::ErrorKind::InvalidUrl | ureq::ErrorKind::UnknownScheme);
            return Err(Fail { msg: format!("Could not reach {host}. {why}"), again });
        }
    };
    let code = resp.status();
    let mut out = Vec::new();
    resp.into_reader().take(256 * 1024 * 1024).read_to_end(&mut out).map_err(|e| Fail { msg: format!("The connection broke: {e}"), again: true })?;
    Ok((code, out))
}

/// The message for a busy or failing service, the same for every provider.
fn busy(code: u16) -> Option<String> {
    match code {
        429 => Some("The storage service asks Mark to slow down (429). Mark tries again on the next sync.".into()),
        502..=504 => Some(format!("The storage service did not answer in time ({code}). Mark tries again on the next sync.")),
        500..=599 => Some(format!("The storage service had an error ({code}). Mark tries again on the next sync.")),
        _ => None,
    }
}

/// A message for a failed WebDAV request.
fn failure(code: u16, body: &[u8]) -> String {
    if let Some(msg) = busy(code) {
        return msg;
    }
    match code {
        401 | 403 => format!("Access denied ({code}). Sign in to Nextcloud again, or check the user and the app password."),
        404 => "The server has no WebDAV folder there. Check the server address.".into(),
        507 => "The server is full (507).".into(),
        _ => {
            let text = String::from_utf8_lossy(body);
            let tag = |t: &str| text.split(&format!("<s:{t}>")).nth(1).and_then(|r| r.split(&format!("</s:{t}>")).next()).map(str::to_string);
            let msg = tag("message").unwrap_or_else(|| text.chars().take(160).collect());
            format!("The server answered {code}. {msg}")
        }
    }
}

/// A key the remote manifest names, as a path inside the remote folder. A key that would leave
/// it (`..`, an absolute path, a drive) is refused, whatever the manifest says.
pub(crate) fn checked(key: &str) -> Result<&str, String> {
    let ok = !key.is_empty()
        && !key.starts_with('/')
        && !key.contains('\\')
        && !key.contains('\0')
        && !key.contains(':')
        && key.split('/').all(|c| !c.is_empty() && c != "." && c != "..");
    if ok { Ok(key) } else { Err(format!("The remote manifest names a file outside the remote folder: {key:?}.")) }
}

/// A folder on this computer. The cloud's own app (or the system, for a mounted share) moves
/// the files to the cloud.
pub struct Folder {
    root: PathBuf,
    name: String,
}

impl Folder {
    /// `base` is the cloud's folder, which must be there; `prefix` the remote folder in it,
    /// made on the first upload.
    pub fn new(base: &Path, prefix: &str, name: &str) -> Result<Folder, String> {
        if !base.is_dir() {
            return Err(format!("Mark cannot find {}. Check that {name} is installed and signed in, or choose its folder again.", crate::store::tilde(base)));
        }
        let mut root = base.to_path_buf();
        for part in prefix.split('/').filter(|p| !p.is_empty()) {
            if part == "." || part == ".." {
                return Err("The remote folder cannot contain . or .. .".into());
            }
            root.push(part);
        }
        Ok(Folder { root, name: name.to_string() })
    }

    fn path(&self, key: &str) -> Result<PathBuf, String> {
        Ok(self.root.join(checked(key)?))
    }
}

impl Store for Folder {
    fn get(&self, key: &str) -> Result<Option<Vec<u8>>, String> {
        match std::fs::read(self.path(key)?) {
            Ok(b) => Ok(Some(b)),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(None),
            Err(e) => Err(format!("Could not read {key} in {}: {e}", self.name)),
        }
    }

    fn put(&self, key: &str, body: &[u8]) -> Result<(), String> {
        let path = self.path(key)?;
        crate::vault::write_atomic(&path, body).map_err(|e| format!("Could not write {key} in {}: {e}", self.name))
    }

    fn delete(&self, key: &str) -> Result<(), String> {
        let path = self.path(key)?;
        match std::fs::remove_file(&path) {
            Ok(()) => {}
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
            Err(e) => return Err(format!("Could not delete {key} in {}: {e}", self.name)),
        }
        // Folders left empty go too, up to the remote folder.
        let mut dir = path.parent();
        while let Some(d) = dir.filter(|d| d.starts_with(&self.root) && *d != self.root) {
            if std::fs::remove_dir(d).is_err() {
                break;
            }
            dir = d.parent();
        }
        Ok(())
    }

    fn place(&self) -> String {
        self.name.clone()
    }
}

/// A Nextcloud (or any WebDAV) server: `base` is the user's files root, such as
/// `https://cloud.example.com/remote.php/dav/files/anna`.
pub struct WebDav {
    agent: ureq::Agent,
    base: String,
    prefix: String,
    auth: String,
    host: String,
    /// Folders known to be there, so an upload makes each parent once.
    made: std::sync::Mutex<std::collections::BTreeSet<String>>,
}

impl WebDav {
    pub fn new(base: &str, user: &str, pass: &str, prefix: &str) -> Result<WebDav, String> {
        use base64::Engine;
        let base = base.trim().trim_end_matches('/').to_string();
        if !super::clouds::transport_ok(&base) {
            return Err("Outside your local network, the server address must start with https://.".into());
        }
        if user.trim().is_empty() || pass.is_empty() {
            return Err("Sign in to Nextcloud first.".into());
        }
        let host = base.split("://").nth(1).and_then(|r| r.split('/').next()).unwrap_or("").to_string();
        let auth = format!("Basic {}", base64::engine::general_purpose::STANDARD.encode(format!("{}:{pass}", user.trim())));
        Ok(WebDav { agent: agent(), base, prefix: prefix.to_string(), auth, host, made: Default::default() })
    }

    fn url(&self, key: &str) -> String {
        format!("{}/{}", self.base, uri_encode(&format!("{}{key}", self.prefix), true))
    }

    fn call(&self, method: &str, key: &str, body: Option<&[u8]>) -> Result<(u16, Vec<u8>), String> {
        let url = self.url(key);
        retry(|| send(self.agent.request(method, &url).set("Authorization", &self.auth), body))
    }

    /// Makes the folders above `key`, from the top down.
    fn make_parents(&self, key: &str) -> Result<(), String> {
        let full = format!("{}{key}", self.prefix);
        let parts: Vec<&str> = full.split('/').collect();
        for i in 1..parts.len() {
            let dir = parts[..i].join("/");
            if dir.is_empty() || self.made.lock().map(|m| m.contains(&dir)).unwrap_or(false) {
                continue;
            }
            let url = format!("{}/{}/", self.base, uri_encode(&dir, true));
            let (code, body) = retry(|| send(self.agent.request("MKCOL", &url).set("Authorization", &self.auth), None))?;
            // 405: the folder is already there.
            if !(200..300).contains(&code) && code != 405 {
                return Err(failure(code, &body));
            }
            if let Ok(mut m) = self.made.lock() {
                m.insert(dir);
            }
        }
        Ok(())
    }
}

impl Store for WebDav {
    fn get(&self, key: &str) -> Result<Option<Vec<u8>>, String> {
        let (code, body) = self.call("GET", checked(key)?, None)?;
        match code {
            200 => Ok(Some(body)),
            404 => Ok(None),
            _ => Err(failure(code, &body)),
        }
    }

    fn put(&self, key: &str, body: &[u8]) -> Result<(), String> {
        let key = checked(key)?;
        let (mut code, mut out) = self.call("PUT", key, Some(body))?;
        // 409 or 404: a folder above it is missing.
        if code == 409 || code == 404 {
            self.make_parents(key)?;
            (code, out) = self.call("PUT", key, Some(body))?;
        }
        if (200..300).contains(&code) { Ok(()) } else { Err(failure(code, &out)) }
    }

    fn delete(&self, key: &str) -> Result<(), String> {
        let (code, body) = self.call("DELETE", checked(key)?, None)?;
        if (200..300).contains(&code) || code == 404 { Ok(()) } else { Err(failure(code, &body)) }
    }

    fn place(&self) -> String {
        format!("Nextcloud ({})", self.host)
    }
}

/// An SFTP server, through the system's `sftp` command in batch mode. It signs in with an SSH
/// key: the agent's, the user's SSH config, or a key file. A server seen for the first time is
/// trusted and remembered in Mark's own known_hosts file; a changed key is refused.
pub struct Sftp {
    target: String,
    port: String,
    key_file: Option<String>,
    /// The folder on the server, ending in `/` unless empty (the login folder).
    dir: String,
    known_hosts: Option<PathBuf>,
}

impl Sftp {
    pub fn new(host: &str, port: &str, user: &str, key_file: &str, dir: &str, prefix: &str) -> Result<Sftp, String> {
        let host = host.trim();
        let ok = |s: &str| !s.is_empty() && !s.starts_with('-') && s.chars().all(|c| c.is_ascii_alphanumeric() || "-._:[]".contains(c));
        if !ok(host) {
            return Err("Enter the server's host name.".into());
        }
        let user = user.trim();
        if !user.is_empty() && !user.chars().all(|c| c.is_ascii_alphanumeric() || "-._".contains(c)) {
            return Err("The user name can hold letters, digits, - . and _ only.".into());
        }
        let port = if port.trim().is_empty() { "22".to_string() } else { port.trim().to_string() };
        if port.parse::<u16>().is_err() {
            return Err("The port is a number, such as 22.".into());
        }
        let base = dir.trim().trim_end_matches('/');
        let mut d = if base.is_empty() { String::new() } else { format!("{base}/") };
        d.push_str(prefix);
        let target = if user.is_empty() { host.to_string() } else { format!("{user}@{host}") };
        let key_file = Some(key_file.trim()).filter(|k| !k.is_empty()).map(crate::store::expand_tilde);
        let known_hosts = crate::store::dirs().map(|d| d.config().join("known_hosts"));
        Ok(Sftp { target, port, key_file, dir: d, known_hosts })
    }

    /// `"path"` as sftp's batch parser reads it, with its globbing characters escaped.
    fn quote(p: &str) -> String {
        let mut out = String::from('"');
        for c in p.chars() {
            if matches!(c, '"' | '\\' | '*' | '?' | '[' | ']') {
                out.push('\\');
            }
            out.push(c);
        }
        out.push('"');
        out
    }

    /// Runs a batch script. Ok(None) when it worked, Ok(Some(stderr)) when a command failed.
    fn run(&self, script: &str) -> Result<Option<String>, String> {
        let mut cmd = std::process::Command::new("sftp");
        cmd.args(["-q", "-b", "-", "-P", &self.port, "-o", "BatchMode=yes", "-o", "ConnectTimeout=20", "-o", "StrictHostKeyChecking=accept-new"]);
        if let Some(kh) = &self.known_hosts {
            if let Some(dir) = kh.parent() {
                let _ = std::fs::create_dir_all(dir);
            }
            cmd.arg("-o").arg(format!("UserKnownHostsFile=\"{}\" ~/.ssh/known_hosts", kh.display()));
        }
        if let Some(k) = &self.key_file {
            cmd.arg("-i").arg(k);
        }
        // One connection serves the calls of a sync.
        if cfg!(unix) {
            let sock = std::env::temp_dir().join("mark-sftp-%C");
            cmd.arg("-o").arg("ControlMaster=auto").arg("-o").arg(format!("ControlPath={}", sock.display())).arg("-o").arg("ControlPersist=30");
        }
        cmd.arg("--").arg(&self.target);
        cmd.stdin(std::process::Stdio::piped()).stdout(std::process::Stdio::null()).stderr(std::process::Stdio::piped());
        let mut child = cmd.spawn().map_err(|e| format!("Could not run sftp: {e}. Install OpenSSH."))?;
        if let Some(mut stdin) = child.stdin.take() {
            let _ = stdin.write_all(script.as_bytes());
        }
        let out = child.wait_with_output().map_err(|e| format!("sftp failed: {e}"))?;
        if out.status.success() {
            return Ok(None);
        }
        let err = String::from_utf8_lossy(&out.stderr).trim().to_string();
        let lower = err.to_lowercase();
        if lower.contains("permission denied (publickey") || lower.contains("permission denied, please try again") {
            return Err(format!("{} refused the SSH key. Add your key to the server, or choose a key file.", self.target));
        }
        if lower.contains("host key verification failed") || lower.contains("remote host identification has changed") {
            return Err(format!("The SSH key of {} changed since Mark first connected. Mark does not connect until you check it.", self.target));
        }
        if lower.contains("could not resolve") || lower.contains("connection refused") || lower.contains("timed out") || lower.contains("connection closed") {
            return Err(format!("Could not reach {}: {}", self.target, err.lines().last().unwrap_or("")));
        }
        Ok(Some(err))
    }

    fn remote(&self, key: &str) -> Result<String, String> {
        Ok(format!("{}{}", self.dir, checked(key)?))
    }

    fn temp(&self) -> PathBuf {
        use std::sync::atomic::{AtomicUsize, Ordering};
        static N: AtomicUsize = AtomicUsize::new(0);
        std::env::temp_dir().join(format!("mark-sftp-{}-{}", std::process::id(), N.fetch_add(1, Ordering::Relaxed)))
    }
}

impl Store for Sftp {
    fn get(&self, key: &str) -> Result<Option<Vec<u8>>, String> {
        let remote = self.remote(key)?;
        let tmp = self.temp();
        let res = self.run(&format!("get {} {}\n", Sftp::quote(&remote), Sftp::quote(&tmp.to_string_lossy())));
        let out = match res? {
            None => std::fs::read(&tmp).map(Some).map_err(|e| format!("Could not read the download: {e}")),
            Some(err) => {
                let lower = err.to_lowercase();
                if lower.contains("not found") || lower.contains("no such file") {
                    Ok(None)
                } else {
                    Err(format!("SFTP could not read {key}: {}", err.lines().last().unwrap_or("")))
                }
            }
        };
        let _ = std::fs::remove_file(&tmp);
        out
    }

    fn put(&self, key: &str, body: &[u8]) -> Result<(), String> {
        let remote = self.remote(key)?;
        let tmp = self.temp();
        std::fs::write(&tmp, body).map_err(|e| format!("Could not stage the upload: {e}"))?;
        let mut script = String::new();
        let parts: Vec<&str> = remote.split('/').collect();
        for i in 1..parts.len() {
            let dir = parts[..i].join("/");
            if !dir.is_empty() {
                // `-` goes on when the folder is there already.
                script.push_str(&format!("-mkdir {}\n", Sftp::quote(&dir)));
            }
        }
        script.push_str(&format!("put {} {}\n", Sftp::quote(&tmp.to_string_lossy()), Sftp::quote(&remote)));
        let res = self.run(&script);
        let _ = std::fs::remove_file(&tmp);
        match res? {
            None => Ok(()),
            Some(err) => Err(format!("SFTP could not write {key}: {}", err.lines().last().unwrap_or(""))),
        }
    }

    fn delete(&self, key: &str) -> Result<(), String> {
        let remote = self.remote(key)?;
        self.run(&format!("-rm {}\n", Sftp::quote(&remote))).map(|_| ())
    }

    fn place(&self) -> String {
        self.target.clone()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keys_stay_inside_the_remote_folder() {
        for bad in ["../x.md", "a/../../x", "/etc/passwd", "a//b", "C:/x", "a\\..\\x", "", "./a"] {
            assert!(checked(bad).is_err(), "{bad}");
        }
        for good in ["a.md", "Notes/Blåbær og fløte.md", ".mark/manifest.json", "Ideas (draft) #2.md"] {
            assert!(checked(good).is_ok(), "{good}");
        }
    }

    #[test]
    fn a_folder_store_writes_reads_and_tidies_up() {
        let base = std::env::temp_dir().join(format!("mark-folder-store-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&base);
        std::fs::create_dir_all(&base).unwrap();
        let s = Folder::new(&base, "Mark/Notes/", "Test").unwrap();
        assert_eq!(s.get("a/b.md").unwrap(), None);
        s.put("a/b.md", b"hi").unwrap();
        assert_eq!(std::fs::read(base.join("Mark/Notes/a/b.md")).unwrap(), b"hi");
        assert_eq!(s.get("a/b.md").unwrap().as_deref(), Some(&b"hi"[..]));
        s.delete("a/b.md").unwrap();
        s.delete("a/b.md").unwrap();
        assert!(!base.join("Mark/Notes/a").exists(), "the empty folder goes too");
        assert!(base.join("Mark/Notes").exists(), "the remote folder stays");
        assert!(s.put("../escape.md", b"x").is_err());
        assert!(Folder::new(&base.join("missing"), "", "Test").is_err());
        let _ = std::fs::remove_dir_all(&base);
    }

    #[test]
    fn sftp_paths_are_quoted_for_batch_mode() {
        assert_eq!(Sftp::quote("Notes/Ideas [draft] \"x\".md"), "\"Notes/Ideas \\[draft\\] \\\"x\\\".md\"");
        assert!(Sftp::new("-oProxyCommand=x", "", "", "", "", "").is_err());
        assert!(Sftp::new("host", "", "anna; rm", "", "", "").is_err());
        let s = Sftp::new("example.com", "2222", "anna", "", "backups/", "Mark/Notes/").unwrap();
        assert_eq!(s.remote("a.md").unwrap(), "backups/Mark/Notes/a.md");
        assert_eq!(s.target, "anna@example.com");
    }
}
