//! A Model Context Protocol server for one notes folder.
//!
//! `mark mcp --folder <path>` serves it over stdio, one JSON-RPC message per line. While the
//! app runs with the HTTP transport on, the same handler answers `POST /mcp` on 127.0.0.1.
//! Settings (tools, access, hidden folders) are read again for every call, so changes made in
//! the app apply at once.

use std::io::{BufRead, Read, Write};
use std::net::{TcpListener, TcpStream};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use serde_json::{Value, json};

use crate::md;
use crate::store::{self, MCP_TOOLS, Mcp};

const PROTOCOL: &str = "2025-06-18";

pub struct Ctx {
    pub root: PathBuf,
    pub mcp: Mcp,
    pub update_links: bool,
}

fn tool_schema(id: &str) -> Value {
    let path = json!({ "type": "string", "description": "Note path relative to the folder, such as Drafts/Ideas.md" });
    match id {
        "list_notes" => json!({ "type": "object", "properties": { "folder": { "type": "string", "description": "Only list notes in this folder" } } }),
        "read_note" | "get_backlinks" | "delete_note" => json!({ "type": "object", "properties": { "path": path }, "required": ["path"] }),
        "search_notes" => json!({ "type": "object", "properties": { "query": { "type": "string", "description": "Text to find, or #tag" } }, "required": ["query"] }),
        "create_note" => json!({ "type": "object", "properties": { "path": path, "content": { "type": "string" } }, "required": ["path"] }),
        "update_note" => json!({ "type": "object", "properties": { "path": path, "content": { "type": "string" }, "mode": { "type": "string", "enum": ["replace", "append"] } }, "required": ["path", "content"] }),
        "rename_note" => json!({ "type": "object", "properties": { "path": path, "new_name": { "type": "string", "description": "The new file name, without a folder" } }, "required": ["path", "new_name"] }),
        _ => json!({ "type": "object" }),
    }
}

fn visible(mcp: &Mcp, rel: &str) -> bool {
    let d = md::dir(rel);
    !mcp.hidden.iter().any(|h| if h.is_empty() { d.is_empty() } else { d == h || d.starts_with(&format!("{h}/")) })
}

/// A safe note path inside the folder: relative, no `..`, no hidden parts, no drive or stream
/// on Windows, ending in `.md`.
fn clean_path(p: &str) -> Result<String, String> {
    let p = p.trim().trim_start_matches("./").replace('\\', "/");
    if !md::safe_rel(&p) {
        return Err(format!("Not a note path inside the folder: {p}"));
    }
    Ok(if p.to_lowercase().ends_with(".md") { p } else { format!("{p}.md") })
}

fn text(t: impl Into<String>) -> Value {
    json!({ "content": [{ "type": "text", "text": t.into() }] })
}

fn fail(t: impl Into<String>) -> Value {
    json!({ "content": [{ "type": "text", "text": t.into() }], "isError": true })
}

fn arg<'a>(a: &'a Value, k: &str) -> &'a str {
    a.get(k).and_then(Value::as_str).unwrap_or("")
}

fn call(ctx: &Ctx, name: &str, a: &Value) -> Value {
    if !MCP_TOOLS.iter().any(|t| t.0 == name) || !ctx.mcp.allows(name) {
        return fail(format!("The tool {name} is turned off in Mark's settings."));
    }
    let write = MCP_TOOLS.iter().any(|t| t.0 == name && t.2);
    if write && ctx.mcp.confirm {
        return fail("Mark is set to ask before changes, and this version cannot show that prompt yet. Turn off \"Ask before changes\" in Mark's MCP settings to allow edits.");
    }
    let vault = match crate::vault::load(&ctx.root) {
        Ok(v) => v,
        Err(e) => return fail(format!("Cannot read the folder: {e}")),
    };
    let files: std::collections::BTreeMap<String, String> = vault.files.into_iter().filter(|(p, _)| visible(&ctx.mcp, p)).collect();
    let get = |p: &str| -> Result<String, Value> {
        let p = clean_path(p).map_err(fail)?;
        if files.contains_key(&p) { Ok(p) } else { Err(fail(format!("No note at {p}"))) }
    };
    match name {
        "list_notes" => {
            let f = arg(a, "folder").trim_matches('/');
            let list: Vec<&String> = files.keys().filter(|p| f.is_empty() || md::dir(p) == f || md::dir(p).starts_with(&format!("{f}/"))).collect();
            text(serde_json::to_string_pretty(&json!({ "notes": list, "folders": vault.folders.iter().filter(|d| visible(&ctx.mcp, &format!("{d}/x.md"))).collect::<Vec<_>>() })).unwrap_or_default())
        }
        "read_note" => match get(arg(a, "path")) {
            Ok(p) => text(files[&p].clone()),
            Err(e) => e,
        },
        "search_notes" => {
            let q = arg(a, "query").trim();
            if q.is_empty() {
                return fail("The query is empty.");
            }
            let mut out = String::new();
            for r in md::search(&files, q).iter().take(50) {
                out.push_str(&format!("{}\n", r.path));
                let lines: Vec<&str> = files[&r.path].split('\n').collect();
                for h in r.hits.iter().take(5) {
                    out.push_str(&format!("  {}: {}\n", h.line + 1, lines.get(h.line).unwrap_or(&"").trim()));
                }
            }
            text(if out.is_empty() { "No matches.".into() } else { out })
        }
        "get_backlinks" => match get(arg(a, "path")) {
            Ok(p) => {
                let b: Vec<String> = md::backlinks(&files, &p).into_iter().map(|(p, n)| format!("{p} ({n})")).collect();
                text(if b.is_empty() { "No notes link here.".into() } else { b.join("\n") })
            }
            Err(e) => e,
        },
        "create_note" => {
            let p = match clean_path(arg(a, "path")) {
                Ok(p) => p,
                Err(e) => return fail(e),
            };
            // A hidden folder stays out of reach for writes too, not only for reads.
            if !visible(&ctx.mcp, &p) {
                return fail(format!("Not a note path inside the folder: {p}"));
            }
            if ctx.root.join(&p).exists() {
                return fail(format!("A note already exists at {p}"));
            }
            write_file(&ctx.root, &p, arg(a, "content")).map_or_else(|e| fail(e.to_string()), |_| text(format!("Created {p}")))
        }
        "update_note" => match get(arg(a, "path")) {
            Ok(p) => {
                let content = arg(a, "content");
                let new = if arg(a, "mode") == "append" {
                    let old = &files[&p];
                    if old.is_empty() || old.ends_with('\n') { format!("{old}{content}") } else { format!("{old}\n{content}") }
                } else {
                    content.to_string()
                };
                write_file(&ctx.root, &p, &new).map_or_else(|e| fail(e.to_string()), |_| text(format!("Updated {p}")))
            }
            Err(e) => e,
        },
        "rename_note" => match get(arg(a, "path")) {
            Ok(p) => {
                let name = md::clean_name(md::strip_md(arg(a, "new_name")));
                if name.is_empty() || name.starts_with('.') || name.chars().any(char::is_control) {
                    return fail("The new name is empty or not a note name.");
                }
                let np = md::join(md::dir(&p), &format!("{name}.md"));
                if ctx.root.join(&np).exists() {
                    return fail(format!("A note already exists at {np}"));
                }
                if let Err(e) = std::fs::rename(ctx.root.join(&p), ctx.root.join(&np)) {
                    return fail(e.to_string());
                }
                let mut changed = 0;
                if ctx.update_links {
                    for (q, t) in &files {
                        let nt = md::rewrite_links(t, md::base(&p), &name);
                        if nt != *t {
                            let q = if *q == p { np.clone() } else { q.clone() };
                            if write_file(&ctx.root, &q, &nt).is_ok() {
                                changed += 1;
                            }
                        }
                    }
                }
                text(format!("Renamed {p} to {np}. Updated links in {changed} notes."))
            }
            Err(e) => e,
        },
        "delete_note" => match get(arg(a, "path")) {
            // A note with the name of one already in the trash gets a number, as in the app.
            Ok(p) => crate::vault::trash(&ctx.root, &p).map_or_else(|e| fail(e.to_string()), |_| text(format!("Moved {p} to the folder's .trash"))),
            Err(e) => e,
        },
        _ => fail("Unknown tool"),
    }
}

/// Writes a note atomically, as the app does. A folder on the way that is a link out of the
/// notes folder stops the write, so a call cannot reach files elsewhere on the computer.
fn write_file(root: &Path, rel: &str, t: &str) -> std::io::Result<()> {
    if !crate::vault::stays_inside(root, rel) {
        return Err(std::io::Error::new(std::io::ErrorKind::PermissionDenied, format!("{rel} leads out of the notes folder")));
    }
    crate::vault::write_note(root, rel, t)
}

/// Answers one JSON-RPC message. Notifications get no answer.
pub fn handle(ctx: &Ctx, msg: &Value) -> Option<Value> {
    let id = msg.get("id").cloned();
    let method = msg.get("method").and_then(Value::as_str).unwrap_or("");
    let id = id?;
    let result = match method {
        "initialize" => {
            let v = msg.pointer("/params/protocolVersion").and_then(Value::as_str).unwrap_or(PROTOCOL);
            json!({ "protocolVersion": v, "capabilities": { "tools": { "listChanged": false } }, "serverInfo": { "name": "mark", "version": env!("CARGO_PKG_VERSION") },
                "instructions": "Notes are Markdown files. Link notes with [[Note name]] and tag them with #tag." })
        }
        "ping" => json!({}),
        "tools/list" => {
            let tools: Vec<Value> = MCP_TOOLS
                .iter()
                .filter(|t| ctx.mcp.allows(t.0))
                .map(|(id, desc, write)| json!({ "name": id, "description": desc, "inputSchema": tool_schema(id), "annotations": { "readOnlyHint": !write } }))
                .collect();
            json!({ "tools": tools })
        }
        "tools/call" => {
            let name = msg.pointer("/params/name").and_then(Value::as_str).unwrap_or("");
            let empty = json!({});
            let a = msg.pointer("/params/arguments").unwrap_or(&empty);
            call(ctx, name, a)
        }
        _ => return Some(json!({ "jsonrpc": "2.0", "id": id, "error": { "code": -32601, "message": format!("Unknown method {method}") } })),
    };
    Some(json!({ "jsonrpc": "2.0", "id": id, "result": result }))
}

fn ctx_for(root: &Path) -> Ctx {
    let p = store::load();
    Ctx { root: root.to_path_buf(), mcp: p.settings.mcp, update_links: p.settings.update_links }
}

/// `mark mcp --folder <path>`: serves the folder over stdio until stdin closes.
pub fn serve_stdio(root: PathBuf) -> std::io::Result<()> {
    let stdin = std::io::stdin();
    let mut out = std::io::stdout().lock();
    for line in stdin.lock().lines() {
        let line = line?;
        if line.trim().is_empty() {
            continue;
        }
        let ctx = ctx_for(&root);
        let reply = match serde_json::from_str::<Value>(&line) {
            Ok(Value::Array(batch)) => {
                let r: Vec<Value> = batch.iter().filter_map(|m| handle(&ctx, m)).collect();
                (!r.is_empty()).then(|| Value::Array(r))
            }
            Ok(msg) => handle(&ctx, &msg),
            Err(e) => Some(json!({ "jsonrpc": "2.0", "id": null, "error": { "code": -32700, "message": e.to_string() } })),
        };
        if let Some(r) = reply {
            writeln!(out, "{r}")?;
            out.flush()?;
        }
    }
    Ok(())
}

/// What the HTTP server needs, shared with the app so changes apply at once.
#[derive(Clone, Debug, PartialEq)]
pub struct HttpCfg {
    pub root: PathBuf,
    pub mcp: Mcp,
    pub update_links: bool,
}

pub struct HttpServer {
    pub port: u16,
    pub cfg: Arc<Mutex<HttpCfg>>,
    stop: Arc<AtomicBool>,
}

impl Drop for HttpServer {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::SeqCst);
        // The server thread waits in `accept`. A connection wakes it, and it sees the flag.
        let _ = TcpStream::connect_timeout(&(std::net::Ipv4Addr::LOCALHOST, self.port).into(), Duration::from_millis(200));
    }
}

/// Connections served at once. More wait in the system's queue until one ends.
const MAX_CONNECTIONS: usize = 16;

/// Whether an `Origin` or `Host` value names this computer: `127.0.0.1`, `localhost` or
/// `[::1]`, with any port. `http://127.0.0.1.example.com` does not count.
fn is_loopback(host_port: &str) -> bool {
    let host = if let Some(rest) = host_port.strip_prefix('[') {
        match rest.split_once(']') {
            Some((h, tail)) if tail.is_empty() || tail.strip_prefix(':').is_some_and(|p| p.parse::<u16>().is_ok()) => return h == "::1",
            _ => return false,
        }
    } else {
        match host_port.split_once(':') {
            Some((h, p)) if p.parse::<u16>().is_ok() => h,
            Some(_) => return false,
            None => host_port,
        }
    };
    host == "127.0.0.1" || host.eq_ignore_ascii_case("localhost")
}

/// Serves `POST /mcp` on 127.0.0.1:`port` with the Streamable HTTP transport's JSON replies.
pub fn serve_http(port: u16, cfg: HttpCfg) -> std::io::Result<HttpServer> {
    let listener = TcpListener::bind(("127.0.0.1", port))?;
    let port = listener.local_addr()?.port();
    let cfg = Arc::new(Mutex::new(cfg));
    let stop = Arc::new(AtomicBool::new(false));
    let (c2, s2) = (cfg.clone(), stop.clone());
    let open = Arc::new(AtomicUsize::new(0));
    // A blocking `accept`: the thread sleeps until a client connects, and answers at once.
    std::thread::Builder::new().name("mark-mcp-http".into()).spawn(move || {
        for stream in listener.incoming() {
            if s2.load(Ordering::SeqCst) {
                break;
            }
            let Ok(stream) = stream else {
                std::thread::sleep(Duration::from_millis(50));
                continue;
            };
            if open.load(Ordering::SeqCst) >= MAX_CONNECTIONS {
                // Too many at once: the client can try again.
                let mut stream = stream;
                let _ = respond(&mut stream, 503, "", "");
                continue;
            }
            let Some(c) = c2.lock().map(|g| g.clone()).ok() else { continue };
            open.fetch_add(1, Ordering::SeqCst);
            let mine = open.clone();
            let spawned = std::thread::Builder::new().name("mark-mcp-conn".into()).spawn(move || {
                let _ = http_conn(stream, &c);
                mine.fetch_sub(1, Ordering::SeqCst);
            });
            if spawned.is_err() {
                // The closure never ran, so its count comes back here.
                open.fetch_sub(1, Ordering::SeqCst);
            }
        }
    })?;
    Ok(HttpServer { port, cfg, stop })
}

fn http_conn(mut stream: TcpStream, cfg: &HttpCfg) -> std::io::Result<()> {
    stream.set_nonblocking(false)?;
    stream.set_read_timeout(Some(Duration::from_secs(10)))?;
    stream.set_write_timeout(Some(Duration::from_secs(10)))?;
    let mut buf = Vec::new();
    let mut tmp = [0u8; 8192];
    let header_end = loop {
        let n = stream.read(&mut tmp)?;
        if n == 0 {
            return Ok(());
        }
        buf.extend_from_slice(&tmp[..n]);
        if let Some(i) = buf.windows(4).position(|w| w == b"\r\n\r\n") {
            break i + 4;
        }
        if buf.len() > 64 * 1024 {
            return respond(&mut stream, 431, "", "");
        }
    };
    let head = String::from_utf8_lossy(&buf[..header_end]).to_string();
    let mut lines = head.lines();
    let first = lines.next().unwrap_or("");
    let mut parts = first.split_whitespace();
    let (method, path) = (parts.next().unwrap_or(""), parts.next().unwrap_or(""));
    let mut len = 0usize;
    let mut auth = String::new();
    let mut origin = String::new();
    let mut host = String::new();
    for l in lines {
        let Some((k, v)) = l.split_once(':') else { continue };
        match k.trim().to_ascii_lowercase().as_str() {
            "content-length" => len = v.trim().parse().unwrap_or(0),
            "authorization" => auth = v.trim().to_string(),
            "origin" => origin = v.trim().to_string(),
            "host" => host = v.trim().to_string(),
            _ => {}
        }
    }
    if path.split('?').next() != Some("/mcp") {
        return respond(&mut stream, 404, "", "");
    }
    // Browsers may only reach the server from a local page, and a page that a DNS name
    // rebound to 127.0.0.1 still sends its own name as the Host.
    let local_origin = origin.is_empty() || origin.strip_prefix("http://").is_some_and(is_loopback);
    if !local_origin || (!host.is_empty() && !is_loopback(&host)) {
        return respond(&mut stream, 403, "", "");
    }
    let token = auth.strip_prefix("Bearer ").unwrap_or("");
    if cfg.mcp.token.is_empty() || !constant_eq(token.as_bytes(), cfg.mcp.token.as_bytes()) {
        return respond(&mut stream, 401, "application/json", r#"{"error":"missing or wrong token"}"#);
    }
    if method != "POST" {
        return respond(&mut stream, 405, "", "");
    }
    if len > 8 * 1024 * 1024 {
        return respond(&mut stream, 413, "", "");
    }
    let mut body = buf[header_end..].to_vec();
    while body.len() < len {
        let n = stream.read(&mut tmp)?;
        if n == 0 {
            break;
        }
        body.extend_from_slice(&tmp[..n]);
    }
    let ctx = Ctx { root: cfg.root.clone(), mcp: cfg.mcp.clone(), update_links: cfg.update_links };
    let reply = match serde_json::from_slice::<Value>(&body) {
        Ok(Value::Array(batch)) => {
            let r: Vec<Value> = batch.iter().filter_map(|m| handle(&ctx, m)).collect();
            (!r.is_empty()).then(|| Value::Array(r))
        }
        Ok(m) => handle(&ctx, &m),
        Err(e) => Some(json!({ "jsonrpc": "2.0", "id": null, "error": { "code": -32700, "message": e.to_string() } })),
    };
    match reply {
        Some(r) => respond(&mut stream, 200, "application/json", &r.to_string()),
        None => respond(&mut stream, 202, "", ""),
    }
}

fn constant_eq(a: &[u8], b: &[u8]) -> bool {
    a.len() == b.len() && a.iter().zip(b).fold(0u8, |acc, (x, y)| acc | (x ^ y)) == 0
}

fn respond(s: &mut TcpStream, code: u16, ctype: &str, body: &str) -> std::io::Result<()> {
    let reason = match code {
        200 => "OK",
        202 => "Accepted",
        401 => "Unauthorized",
        403 => "Forbidden",
        404 => "Not Found",
        405 => "Method Not Allowed",
        413 => "Payload Too Large",
        503 => "Service Unavailable",
        _ => "Error",
    };
    let mut h = format!("HTTP/1.1 {code} {reason}\r\nContent-Length: {}\r\nConnection: close\r\n", body.len());
    if !ctype.is_empty() {
        h.push_str(&format!("Content-Type: {ctype}\r\n"));
    }
    h.push_str("\r\n");
    s.write_all(h.as_bytes())?;
    s.write_all(body.as_bytes())?;
    s.flush()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ctx(root: &Path) -> Ctx {
        let mut m = Mcp::default();
        m.access = "write".into();
        m.confirm = false;
        m.tools.insert("rename_note".into(), true);
        Ctx { root: root.to_path_buf(), mcp: m, update_links: true }
    }

    #[test]
    fn lists_reads_and_renames_with_link_updates() {
        let dir = std::env::temp_dir().join(format!("mark-mcp-test-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(dir.join("Docs")).unwrap();
        std::fs::write(dir.join("A.md"), "# A\n\nSee [[B]].").unwrap();
        std::fs::write(dir.join("Docs/B.md"), "# B").unwrap();
        let c = ctx(&dir);
        let init = handle(&c, &json!({"jsonrpc":"2.0","id":1,"method":"initialize","params":{"protocolVersion":"2025-06-18"}})).unwrap();
        assert_eq!(init["result"]["serverInfo"]["name"], "mark");
        let list = handle(&c, &json!({"jsonrpc":"2.0","id":2,"method":"tools/list"})).unwrap();
        assert!(list["result"]["tools"].as_array().unwrap().iter().any(|t| t["name"] == "read_note"));
        let r = handle(&c, &json!({"jsonrpc":"2.0","id":3,"method":"tools/call","params":{"name":"read_note","arguments":{"path":"Docs/B"}}})).unwrap();
        assert_eq!(r["result"]["content"][0]["text"], "# B");
        let r = handle(&c, &json!({"jsonrpc":"2.0","id":4,"method":"tools/call","params":{"name":"rename_note","arguments":{"path":"Docs/B.md","new_name":"C"}}})).unwrap();
        assert!(r["result"].get("isError").is_none(), "{r}");
        assert_eq!(std::fs::read_to_string(dir.join("A.md")).unwrap(), "# A\n\nSee [[C]].");
        let bad = handle(&c, &json!({"jsonrpc":"2.0","id":5,"method":"tools/call","params":{"name":"read_note","arguments":{"path":"../etc/passwd"}}})).unwrap();
        assert_eq!(bad["result"]["isError"], true);
        assert!(handle(&c, &json!({"jsonrpc":"2.0","method":"notifications/initialized"})).is_none());
        let _ = std::fs::remove_dir_all(&dir);
    }

    fn call_tool(c: &Ctx, name: &str, args: Value) -> Value {
        handle(c, &json!({"jsonrpc":"2.0","id":1,"method":"tools/call","params":{"name":name,"arguments":args}})).unwrap()["result"].clone()
    }

    /// Paths that leave the folder, hidden folders, links out of the folder and the trash.
    #[test]
    fn writes_stay_inside_the_folder() {
        let dir = std::env::temp_dir().join(format!("mark-mcp-safe-{}", std::process::id()));
        let outside = std::env::temp_dir().join(format!("mark-mcp-outside-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let _ = std::fs::remove_dir_all(&outside);
        std::fs::create_dir_all(dir.join("Private")).unwrap();
        std::fs::create_dir_all(&outside).unwrap();
        let mut c = ctx(&dir);
        c.mcp.tools.insert("delete_note".into(), true);
        c.mcp.hidden = vec!["Private".into()];
        for bad in ["../x", "/etc/x", "a/../../x", ".git/x", "a//b", "a/\u{0}b"] {
            assert_eq!(call_tool(&c, "create_note", json!({"path": bad}))["isError"], true, "{bad}");
        }
        assert_eq!(call_tool(&c, "create_note", json!({"path": "Private/Spy"}))["isError"], true, "a hidden folder takes no notes");
        assert!(!dir.join("Private/Spy.md").exists());
        #[cfg(unix)]
        {
            std::os::unix::fs::symlink(&outside, dir.join("Out")).unwrap();
            assert_eq!(call_tool(&c, "create_note", json!({"path": "Out/Evil"}))["isError"], true, "a link out of the folder is no way out");
            assert!(!outside.join("Evil.md").exists());
        }
        // Two notes with one trash name: the second does not overwrite the first.
        for _ in 0..2 {
            assert!(call_tool(&c, "create_note", json!({"path": "Gone", "content": "x"})).get("isError").is_none());
            assert!(call_tool(&c, "delete_note", json!({"path": "Gone.md"})).get("isError").is_none());
        }
        assert!(dir.join(".trash/Gone.md").is_file() && dir.join(".trash/Gone 2.md").is_file());
        let _ = std::fs::remove_dir_all(&dir);
        let _ = std::fs::remove_dir_all(&outside);
    }

    #[test]
    fn only_this_computer_counts_as_local() {
        for ok in ["127.0.0.1", "127.0.0.1:3917", "localhost", "LOCALHOST:80", "[::1]", "[::1]:3917"] {
            assert!(is_loopback(ok), "{ok}");
        }
        for bad in ["127.0.0.1.evil.com", "localhost.evil.com", "localhost:80@evil.com", "evil.com", "[::1].evil", "127.0.0.1:x", ""] {
            assert!(!is_loopback(bad), "{bad}");
        }
    }

    #[test]
    fn http_needs_the_token_and_answers_json_rpc() {
        let dir = std::env::temp_dir().join(format!("mark-mcp-http-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("A.md"), "# A").unwrap();
        let mcp = Mcp::default();
        let token = mcp.token.clone();
        let srv = serve_http(0, HttpCfg { root: dir.clone(), mcp, update_links: true }).unwrap();
        let post = |auth: &str| {
            let body = r#"{"jsonrpc":"2.0","id":1,"method":"tools/list"}"#;
            let mut s = TcpStream::connect(("127.0.0.1", srv.port)).unwrap();
            write!(s, "POST /mcp HTTP/1.1\r\nHost: 127.0.0.1\r\nAuthorization: {auth}\r\nContent-Type: application/json\r\nContent-Length: {}\r\n\r\n{body}", body.len()).unwrap();
            let mut out = String::new();
            s.read_to_string(&mut out).unwrap();
            out
        };
        assert!(post("Bearer nope").starts_with("HTTP/1.1 401"));
        // A page whose name only starts like this computer's is refused before the token.
        let mut s = TcpStream::connect(("127.0.0.1", srv.port)).unwrap();
        write!(s, "POST /mcp HTTP/1.1\r\nHost: 127.0.0.1\r\nOrigin: http://127.0.0.1.evil.com\r\nAuthorization: Bearer {token}\r\nContent-Length: 0\r\n\r\n").unwrap();
        let mut out = String::new();
        s.read_to_string(&mut out).unwrap();
        assert!(out.starts_with("HTTP/1.1 403"), "{out}");
        let ok = post(&format!("Bearer {token}"));
        assert!(ok.starts_with("HTTP/1.1 200"), "{ok}");
        assert!(ok.contains("read_note"));
        drop(srv);
        let _ = std::fs::remove_dir_all(&dir);
    }
}
