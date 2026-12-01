//! Google Drive: a sign-in in the browser, as Nextcloud's, and the Drive API.
//!
//! The sign-in is OAuth 2.0 for desktop apps: Mark opens Google's page in the browser, Google
//! sends the browser back to a one-time address on this computer (`http://127.0.0.1:<port>`),
//! and Mark trades the code it brings for a refresh token, with PKCE so that a code another
//! app catches is no use to it. The scope is `drive.file`: Mark sees only the files it made,
//! never the rest of the drive.
//!
//! Google signs in only apps registered with it, by an OAuth client of the "Desktop app" type.
//! A build can carry one (`MARK_GOOGLE_CLIENT_ID` and `MARK_GOOGLE_CLIENT_SECRET` when it is
//! compiled); otherwise the settings ask for one. A desktop app's client secret is not secret,
//! Google says so: PKCE protects the sign-in.
//!
//! Drive has no paths, only files with ids and parents, so the store finds each folder of a
//! path by name under its parent, makes the missing ones, and keeps the ids it learned.

use std::collections::HashMap;
use std::io::{BufRead, BufReader, Read, Write};
use std::net::TcpListener;
use std::sync::Mutex;
use std::time::{Duration, Instant};

use super::sign::uri_encode;
use super::store::Store;

const FOLDER: &str = "application/vnd.google-apps.folder";
pub const SCOPE: &str = "https://www.googleapis.com/auth/drive.file";

/// The OAuth client and Google's addresses (a test server's in tests).
#[derive(Clone, Debug)]
pub struct Client {
    pub id: String,
    pub secret: String,
    pub auth_url: String,
    pub token_url: String,
    pub api: String,
}

impl Client {
    /// The client a build carries, if any.
    pub fn built_in() -> Option<(String, String)> {
        let id = option_env!("MARK_GOOGLE_CLIENT_ID").unwrap_or("").trim();
        (!id.is_empty()).then(|| (id.to_string(), option_env!("MARK_GOOGLE_CLIENT_SECRET").unwrap_or("").trim().to_string()))
    }

    /// The client from the settings' fields, else the built-in one.
    pub fn new(id: &str, secret: &str) -> Result<Client, String> {
        let (id, secret) = match (id.trim(), Client::built_in()) {
            ("", Some(b)) => b,
            ("", None) => return Err("Mark needs a Google OAuth client to sign in to Google Drive. Enter its client ID and secret.".into()),
            (id, _) => (id.to_string(), secret.trim().to_string()),
        };
        if !id.ends_with(".apps.googleusercontent.com") {
            return Err("A Google client ID ends in .apps.googleusercontent.com.".into());
        }
        Ok(Client {
            id,
            secret,
            auth_url: "https://accounts.google.com/o/oauth2/v2/auth".into(),
            token_url: "https://oauth2.googleapis.com/token".into(),
            api: "https://www.googleapis.com".into(),
        })
    }
}

fn agent() -> ureq::Agent {
    ureq::AgentBuilder::new().timeout_connect(Duration::from_secs(15)).timeout(Duration::from_secs(120)).user_agent("Mark").build()
}

/// A JSON answer, read up to 1 MB.
fn json_of(r: ureq::Response) -> Option<serde_json::Value> {
    let mut buf = Vec::new();
    r.into_reader().take(1 << 20).read_to_end(&mut buf).ok()?;
    serde_json::from_slice(&buf).ok()
}

/// Google's reason in an error answer, such as `invalid_grant`.
fn reason(e: ureq::Error) -> String {
    match e {
        ureq::Error::Status(code, r) => {
            let v = json_of(r).unwrap_or_default();
            let what = v.get("error_description").or_else(|| v.pointer("/error/message")).or_else(|| v.get("error")).and_then(|x| x.as_str()).unwrap_or("").to_string();
            if what.contains("invalid_grant") || v.get("error").and_then(|x| x.as_str()) == Some("invalid_grant") {
                "Google no longer accepts Mark's sign-in. Sign in to Google Drive again.".into()
            } else if what.is_empty() {
                format!("Google answered {code}.")
            } else {
                format!("Google answered {code}: {what}")
            }
        }
        ureq::Error::Transport(t) => format!("Could not reach Google: {t}"),
    }
}

fn b64url(b: &[u8]) -> String {
    use base64::Engine;
    base64::engine::general_purpose::URL_SAFE_NO_PAD.encode(b)
}

/// A started sign-in: the page to open, and the one-time address Google sends the browser to.
pub struct Flow {
    pub url: String,
    listener: TcpListener,
    redirect: String,
    verifier: String,
    state: String,
    client: Client,
}

/// An approved sign-in.
#[derive(Debug)]
pub struct Login {
    pub refresh_token: String,
    pub account: String,
}

/// The words the browser shows when it comes back, in the app's language.
#[derive(Clone)]
pub struct Page {
    pub done: String,
    pub failed: String,
}

/// Starts a sign-in: a one-time address on this computer, and Google's page to open.
pub fn start(client: Client) -> Result<Flow, String> {
    let listener = TcpListener::bind("127.0.0.1:0").map_err(|e| format!("Mark could not wait for Google's answer: {e}"))?;
    let port = listener.local_addr().map_err(|e| e.to_string())?.port();
    let redirect = format!("http://127.0.0.1:{port}");
    let verifier = b64url(&super::crypto::random(48));
    let challenge = b64url(&<sha2::Sha256 as sha2::Digest>::digest(verifier.as_bytes()));
    let state = b64url(&super::crypto::random(18));
    let q = |s: &str| uri_encode(s, false);
    let url = format!(
        "{}?client_id={}&redirect_uri={}&response_type=code&scope={}&code_challenge={challenge}&code_challenge_method=S256&state={state}&access_type=offline&prompt=consent",
        client.auth_url,
        q(&client.id),
        q(&redirect),
        q(SCOPE)
    );
    Ok(Flow { url, listener, redirect, verifier, state, client })
}

/// The query of a request line `GET /?code=…&state=… HTTP/1.1`, decoded.
fn query(line: &str) -> HashMap<String, String> {
    let target = line.split_whitespace().nth(1).unwrap_or("");
    let q = target.split_once('?').map_or("", |(_, q)| q);
    let decode = |s: &str| {
        let b = s.replace('+', " ");
        let bytes = b.as_bytes();
        let mut out = Vec::with_capacity(bytes.len());
        let mut i = 0;
        while i < bytes.len() {
            if bytes[i] == b'%' && i + 2 < bytes.len() + 0 && i + 2 <= bytes.len() - 1 {
                if let Ok(v) = u8::from_str_radix(&b[i + 1..i + 3], 16) {
                    out.push(v);
                    i += 3;
                    continue;
                }
            }
            out.push(bytes[i]);
            i += 1;
        }
        String::from_utf8_lossy(&out).into_owned()
    };
    q.split('&').filter_map(|kv| kv.split_once('=')).map(|(k, v)| (decode(k), decode(v))).collect()
}

fn answer(stream: &mut std::net::TcpStream, code: u16, title: &str) {
    let body = format!(
        "<!doctype html><meta charset=utf-8><title>Mark</title><style>body{{font:16px system-ui;display:grid;place-items:center;min-height:90vh;color:#2b2722;background:#f7f4ee}}</style><p>{}</p>",
        title.replace('&', "&amp;").replace('<', "&lt;")
    );
    let _ = write!(stream, "HTTP/1.1 {code} OK\r\nContent-Type: text/html; charset=utf-8\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}", body.len());
}

/// Waits, up to 15 minutes or until `stop`, for the browser to come back, then trades the code
/// for a refresh token.
pub fn wait(flow: Flow, page: Page, stop: &std::sync::atomic::AtomicBool) -> Result<Login, String> {
    flow.listener.set_nonblocking(true).map_err(|e| e.to_string())?;
    let deadline = Instant::now() + Duration::from_secs(15 * 60);
    let code = loop {
        if stop.load(std::sync::atomic::Ordering::Relaxed) {
            return Err("Sign-in cancelled.".into());
        }
        if Instant::now() > deadline {
            return Err("The sign-in took too long. Try again.".into());
        }
        let mut stream = match flow.listener.accept() {
            Ok((s, _)) => s,
            Err(e) if e.kind() == std::io::ErrorKind::WouldBlock => {
                std::thread::sleep(Duration::from_millis(100));
                continue;
            }
            Err(e) => return Err(format!("Mark could not read Google's answer: {e}")),
        };
        let _ = stream.set_nonblocking(false);
        let _ = stream.set_read_timeout(Some(Duration::from_secs(5)));
        let mut line = String::new();
        let mut r = BufReader::new(stream.try_clone().map_err(|e| e.to_string())?);
        if r.read_line(&mut line).is_err() || !line.starts_with("GET /") {
            continue;
        }
        // The rest of the request, which nobody needs.
        let mut h = String::new();
        while r.read_line(&mut h).is_ok_and(|n| n > 2) {
            h.clear();
        }
        let q = query(&line);
        // Another request (a favicon), or another sign-in's: not this one's answer.
        if q.get("state") != Some(&flow.state) {
            answer(&mut stream, 404, "");
            continue;
        }
        if let Some(err) = q.get("error") {
            answer(&mut stream, 200, &page.failed);
            return Err(if err == "access_denied" { "The sign-in was cancelled in the browser.".into() } else { format!("Google refused the sign-in: {err}") });
        }
        let Some(code) = q.get("code").cloned() else {
            answer(&mut stream, 400, &page.failed);
            return Err("Google's answer has no code.".into());
        };
        answer(&mut stream, 200, &page.done);
        break code;
    };
    let c = &flow.client;
    let v = agent()
        .post(&c.token_url)
        .send_form(&[
            ("code", code.as_str()),
            ("client_id", c.id.as_str()),
            ("client_secret", c.secret.as_str()),
            ("redirect_uri", flow.redirect.as_str()),
            ("grant_type", "authorization_code"),
            ("code_verifier", flow.verifier.as_str()),
        ])
        .map_err(reason)
        .map(json_of)?
        .ok_or("Google sent an answer Mark cannot read.")?;
    let refresh_token = v.get("refresh_token").and_then(|x| x.as_str()).unwrap_or("").to_string();
    let access = v.get("access_token").and_then(|x| x.as_str()).unwrap_or("").to_string();
    if refresh_token.is_empty() || access.is_empty() {
        return Err("Google gave Mark no lasting sign-in (refresh token). Try again.".into());
    }
    // Who signed in, for the settings to show. Not needed to work.
    let account = agent()
        .get(&format!("{}/drive/v3/about?fields=user(emailAddress)", c.api))
        .set("Authorization", &format!("Bearer {access}"))
        .call()
        .ok()
        .and_then(json_of)
        .and_then(|v| v.pointer("/user/emailAddress").and_then(|x| x.as_str()).map(str::to_string))
        .unwrap_or_default();
    Ok(Login { refresh_token, account })
}

/// A Drive query's string literal: `'` and `\` escaped.
fn lit(s: &str) -> String {
    format!("'{}'", s.replace('\\', "\\\\").replace('\'', "\\'"))
}

/// The files of a backup in Google Drive, under the remote folder in My Drive.
pub struct GDrive {
    agent: ureq::Agent,
    client: Client,
    refresh: String,
    token: Mutex<Option<(String, Instant)>>,
    prefix: String,
    /// Ids of the paths seen, `""` being My Drive.
    ids: Mutex<HashMap<String, String>>,
    /// Folders are found or made one caller at a time, so two uploads do not make two
    /// folders of one name (Drive allows that).
    making: Mutex<()>,
}

impl GDrive {
    pub fn new(client: Client, refresh: &str, prefix: &str) -> Result<GDrive, String> {
        if refresh.trim().is_empty() {
            return Err("Sign in to Google Drive first.".into());
        }
        let ids = Mutex::new(HashMap::from([(String::new(), "root".to_string())]));
        Ok(GDrive { agent: agent(), client, refresh: refresh.trim().to_string(), token: Mutex::new(None), prefix: prefix.trim_matches('/').to_string(), ids, making: Mutex::new(()) })
    }

    /// A fresh access token, from the refresh token when the last one is old.
    fn access(&self, renew: bool) -> Result<String, String> {
        let mut t = self.token.lock().unwrap_or_else(|e| e.into_inner());
        if let Some((tok, until)) = t.as_ref().filter(|(_, until)| !renew && Instant::now() < *until) {
            let _ = until;
            return Ok(tok.clone());
        }
        let c = &self.client;
        let v = self
            .agent
            .post(&c.token_url)
            .send_form(&[("client_id", c.id.as_str()), ("client_secret", c.secret.as_str()), ("refresh_token", self.refresh.as_str()), ("grant_type", "refresh_token")])
            .map_err(reason)
            .map(json_of)?
            .ok_or("Google sent an answer Mark cannot read.")?;
        let tok = v.get("access_token").and_then(|x| x.as_str()).ok_or("Google sent no access token.")?.to_string();
        let life = v.get("expires_in").and_then(|x| x.as_u64()).unwrap_or(3600).saturating_sub(120).max(60);
        *t = Some((tok.clone(), Instant::now() + Duration::from_secs(life)));
        Ok(tok)
    }

    /// One API call, tried again on a busy answer, and once with a new token on 401.
    fn call(&self, method: &str, url: &str, body: Option<(&str, &[u8])>) -> Result<(u16, Vec<u8>), String> {
        let mut renewed = false;
        let mut waits = [0.5, 1.0, 2.0, 4.0].into_iter();
        loop {
            let tok = self.access(false)?;
            let mut req = self.agent.request(method, url).set("Authorization", &format!("Bearer {tok}"));
            if let Some((ctype, _)) = body {
                req = req.set("Content-Type", ctype);
            }
            let res = match body {
                Some((_, b)) => req.send_bytes(b),
                None if method == "GET" || method == "DELETE" => req.call(),
                None => req.send_bytes(&[]),
            };
            let (code, out) = match res {
                Ok(r) => (r.status(), read_all(r)?),
                Err(ureq::Error::Status(code, r)) => (code, read_all(r).unwrap_or_default()),
                Err(ureq::Error::Transport(t)) => match waits.next() {
                    Some(w) => {
                        std::thread::sleep(Duration::from_secs_f64(w * if cfg!(test) { 0.002 } else { 1.0 }));
                        continue;
                    }
                    None => return Err(format!("Could not reach Google Drive: {t}")),
                },
            };
            if code == 401 && !renewed {
                renewed = true;
                self.access(true)?;
                continue;
            }
            // 403 with rateLimitExceeded is Drive's "slow down".
            let slow = code == 429 || code >= 500 || (code == 403 && String::from_utf8_lossy(&out).contains("ateLimitExceeded"));
            if slow {
                if let Some(w) = waits.next() {
                    std::thread::sleep(Duration::from_secs_f64(w * if cfg!(test) { 0.002 } else { 1.0 }));
                    continue;
                }
            }
            return Ok((code, out));
        }
    }

    fn fail(code: u16, body: &[u8]) -> String {
        let v: serde_json::Value = serde_json::from_slice(body).unwrap_or_default();
        let msg = v.pointer("/error/message").and_then(|x| x.as_str()).unwrap_or("");
        match code {
            403 if msg.to_lowercase().contains("quota") || msg.to_lowercase().contains("storage") => "Google Drive is full.".into(),
            _ => format!("Google Drive answered {code}. {msg}"),
        }
    }

    /// The id of `name` in the folder `parent`: a folder, or a file that is not one.
    fn find(&self, parent: &str, name: &str, folder: bool) -> Result<Option<String>, String> {
        let kind = if folder { format!("mimeType = '{FOLDER}'") } else { format!("mimeType != '{FOLDER}'") };
        let q = format!("{} in parents and name = {} and {kind} and trashed = false", lit(parent), lit(name));
        let url = format!("{}/drive/v3/files?q={}&fields=files(id)&spaces=drive&pageSize=10", self.client.api, uri_encode(&q, false));
        let (code, body) = self.call("GET", &url, None)?;
        if code != 200 {
            return Err(GDrive::fail(code, &body));
        }
        let v: serde_json::Value = serde_json::from_slice(&body).map_err(|_| "Google Drive sent a list Mark cannot read.".to_string())?;
        Ok(v.pointer("/files/0/id").and_then(|x| x.as_str()).map(str::to_string))
    }

    /// The id of the folder at `path` (inside My Drive), made with its parents when `make`.
    fn folder(&self, path: &str, make: bool) -> Result<Option<String>, String> {
        if let Some(id) = self.ids.lock().unwrap_or_else(|e| e.into_inner()).get(path) {
            return Ok(Some(id.clone()));
        }
        let _one = self.making.lock().unwrap_or_else(|e| e.into_inner());
        let mut id = "root".to_string();
        let mut at = String::new();
        for part in path.split('/').filter(|p| !p.is_empty()) {
            at = if at.is_empty() { part.to_string() } else { format!("{at}/{part}") };
            if let Some(known) = self.ids.lock().unwrap_or_else(|e| e.into_inner()).get(&at).cloned() {
                id = known;
                continue;
            }
            id = match self.find(&id, part, true)? {
                Some(found) => found,
                None if make => {
                    let meta = serde_json::json!({ "name": part, "mimeType": FOLDER, "parents": [id] });
                    let (code, body) = self.call("POST", &format!("{}/drive/v3/files?fields=id", self.client.api), Some(("application/json; charset=UTF-8", meta.to_string().as_bytes())))?;
                    if !(200..300).contains(&code) {
                        return Err(GDrive::fail(code, &body));
                    }
                    serde_json::from_slice::<serde_json::Value>(&body).ok().and_then(|v| v.get("id").and_then(|x| x.as_str()).map(str::to_string)).ok_or("Google Drive made a folder without an id.")?
                }
                None => return Ok(None),
            };
            self.ids.lock().unwrap_or_else(|e| e.into_inner()).insert(at.clone(), id.clone());
        }
        Ok(Some(id))
    }

    /// The folder and name of a key, as a path in My Drive.
    fn split(&self, key: &str) -> (String, String) {
        let full = if self.prefix.is_empty() { key.to_string() } else { format!("{}/{key}", self.prefix) };
        match full.rsplit_once('/') {
            Some((d, n)) => (d.to_string(), n.to_string()),
            None => (String::new(), full),
        }
    }

    fn file(&self, key: &str, make_dirs: bool) -> Result<(Option<String>, Option<String>), String> {
        let (dir, name) = self.split(key);
        let Some(parent) = self.folder(&dir, make_dirs)? else { return Ok((None, None)) };
        let full = if dir.is_empty() { name.clone() } else { format!("{dir}/{name}") };
        if let Some(id) = self.ids.lock().unwrap_or_else(|e| e.into_inner()).get(&full) {
            return Ok((Some(parent), Some(id.clone())));
        }
        let id = self.find(&parent, &name, false)?;
        if let Some(id) = &id {
            self.ids.lock().unwrap_or_else(|e| e.into_inner()).insert(full, id.clone());
        }
        Ok((Some(parent), id))
    }
}

fn read_all(r: ureq::Response) -> Result<Vec<u8>, String> {
    let mut out = Vec::new();
    r.into_reader().take(256 * 1024 * 1024).read_to_end(&mut out).map_err(|e| format!("The connection broke: {e}"))?;
    Ok(out)
}

impl Store for GDrive {
    fn get(&self, key: &str) -> Result<Option<Vec<u8>>, String> {
        let (_, Some(id)) = self.file(super::store::checked(key)?, false)? else { return Ok(None) };
        let (code, body) = self.call("GET", &format!("{}/drive/v3/files/{}?alt=media", self.client.api, uri_encode(&id, false)), None)?;
        match code {
            200 => Ok(Some(body)),
            404 => {
                let (dir, name) = self.split(key);
                self.ids.lock().unwrap_or_else(|e| e.into_inner()).remove(&format!("{dir}/{name}"));
                Ok(None)
            }
            _ => Err(GDrive::fail(code, &body)),
        }
    }

    fn put(&self, key: &str, data: &[u8]) -> Result<(), String> {
        let key = super::store::checked(key)?;
        let (parent, id) = self.file(key, true)?;
        let parent = parent.ok_or("Google Drive has no folder for the backup.")?;
        let (code, body) = match id {
            Some(id) => self.call("PATCH", &format!("{}/upload/drive/v3/files/{}?uploadType=media&fields=id", self.client.api, uri_encode(&id, false)), Some(("application/octet-stream", data)))?,
            None => {
                let (_, name) = self.split(key);
                let boundary = format!("mark-{}", super::sign::hex(&super::crypto::random(12)));
                let meta = serde_json::json!({ "name": name, "parents": [parent] });
                let mut b = format!("--{boundary}\r\nContent-Type: application/json; charset=UTF-8\r\n\r\n{meta}\r\n--{boundary}\r\nContent-Type: application/octet-stream\r\n\r\n").into_bytes();
                b.extend_from_slice(data);
                b.extend_from_slice(format!("\r\n--{boundary}--\r\n").as_bytes());
                let r = self.call("POST", &format!("{}/upload/drive/v3/files?uploadType=multipart&fields=id", self.client.api), Some((&format!("multipart/related; boundary={boundary}"), &b)))?;
                if (200..300).contains(&r.0) {
                    if let Some(id) = serde_json::from_slice::<serde_json::Value>(&r.1).ok().and_then(|v| v.get("id").and_then(|x| x.as_str()).map(str::to_string)) {
                        let (dir, name) = self.split(key);
                        self.ids.lock().unwrap_or_else(|e| e.into_inner()).insert(if dir.is_empty() { name } else { format!("{dir}/{name}") }, id);
                    }
                }
                r
            }
        };
        if (200..300).contains(&code) { Ok(()) } else { Err(GDrive::fail(code, &body)) }
    }

    /// Moves the file to Drive's trash, where it stays 30 days.
    fn delete(&self, key: &str) -> Result<(), String> {
        let (_, Some(id)) = self.file(super::store::checked(key)?, false)? else { return Ok(()) };
        let (code, body) = self.call("PATCH", &format!("{}/drive/v3/files/{}", self.client.api, uri_encode(&id, false)), Some(("application/json; charset=UTF-8", br#"{"trashed":true}"#)))?;
        let (dir, name) = self.split(key);
        self.ids.lock().unwrap_or_else(|e| e.into_inner()).remove(&if dir.is_empty() { name } else { format!("{dir}/{name}") });
        if (200..300).contains(&code) || code == 404 { Ok(()) } else { Err(GDrive::fail(code, &body)) }
    }

    fn place(&self) -> String {
        "Google Drive".into()
    }
}
