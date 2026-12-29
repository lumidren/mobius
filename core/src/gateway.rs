//! The HTTP front door of the console port.
//!
//! The gateway terminates every client connection, so the bytes an attacker
//! sends meet safe Rust first. It:
//!
//!   * parses requests strictly and refuses what HTTP servers disagree on
//!     (the raw material of request smuggling): `Transfer-Encoding`, two
//!     different `Content-Length`s, folded or malformed header lines,
//!     control characters in the target;
//!   * bounds everything: header size and count, body size, idle and
//!     read timeouts (slowloris), connections in flight;
//!   * serves the console's static files itself, with the same headers as
//!     the Python server;
//!   * forwards `/api/...` to the Python API on a private loopback port,
//!     stripping hop-by-hop headers, one upstream connection per request.
//!
//!     mobius-core gateway --listen 127.0.0.1:8418 --upstream 127.0.0.1:41234 --web mobius/web

use crate::py::Instant;
use std::io::{self, BufRead, BufReader, Read, Write};
use std::net::{Shutdown, TcpListener, TcpStream, ToSocketAddrs};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::Arc;
use std::time::Duration;

pub const MAX_HEAD: usize = 64 * 1024;
pub const MAX_HEADERS: usize = 100;
pub const MAX_TARGET: usize = 8 * 1024;
pub const MAX_BODY: usize = 64 * 1024 * 1024;
pub const MAX_CONNECTIONS: usize = 512;
pub const MAX_REQUESTS_PER_CONNECTION: usize = 1000;
const HEAD_TIMEOUT: Duration = Duration::from_secs(15);
const BODY_TIMEOUT: Duration = Duration::from_secs(60);
const UPSTREAM_TIMEOUT: Duration = Duration::from_secs(600);

const CSP: &str = "default-src 'self'; img-src 'self' data:; style-src 'self' 'unsafe-inline'; font-src 'self'; script-src 'self'; frame-ancestors 'none'";

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Request {
    pub method: String,
    pub target: String,
    pub version: String,
    /// (name as sent, value) in order.
    pub headers: Vec<(String, String)>,
    pub body: Vec<u8>,
}

impl Request {
    pub fn header(&self, name: &str) -> Option<&str> {
        self.headers.iter().find(|(n, _)| n.eq_ignore_ascii_case(name)).map(|(_, v)| v.as_str())
    }
    pub fn path(&self) -> &str {
        self.target.split('?').next().unwrap_or("")
    }
    pub fn keep_alive(&self) -> bool {
        let conn = self.header("connection").map(|v| v.to_ascii_lowercase());
        match self.version.as_str() {
            "HTTP/1.1" => !conn.is_some_and(|c| c.split(',').any(|t| t.trim() == "close")),
            _ => conn.is_some_and(|c| c.split(',').any(|t| t.trim() == "keep-alive")),
        }
    }
}

/// Why a request was refused before it reached the application.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Reject {
    /// The client closed the connection cleanly between requests.
    Closed,
    Status(u16, &'static str),
}

fn token_char(b: u8) -> bool {
    b.is_ascii_alphanumeric() || b"!#$%&'*+-.^_`|~".contains(&b)
}

/// Read one line (LF or CRLF), counting it against the head budget.
fn read_line(r: &mut impl BufRead, budget: &mut usize) -> Result<Option<Vec<u8>>, Reject> {
    let mut line = Vec::new();
    loop {
        let buf = match r.fill_buf() {
            Ok(b) => b,
            Err(e) if e.kind() == io::ErrorKind::Interrupted => continue,
            Err(_) => return Err(Reject::Status(408, "request timeout")),
        };
        if buf.is_empty() {
            return Ok(if line.is_empty() { None } else { Some(line) });
        }
        let (take, done) = match buf.iter().position(|&b| b == b'\n') {
            Some(i) => (i + 1, true),
            None => (buf.len(), false),
        };
        if take > *budget {
            return Err(Reject::Status(431, "request header too large"));
        }
        *budget -= take;
        line.extend_from_slice(&buf[..take]);
        r.consume(take);
        if done {
            line.pop();
            if line.last() == Some(&b'\r') {
                line.pop();
            }
            return Ok(Some(line));
        }
    }
}

/// Parse one request from the stream. Pure over `BufRead`, so it is fuzzed
/// directly (see tests/fuzz.rs).
pub fn read_request(r: &mut impl BufRead) -> Result<Request, Reject> {
    let mut budget = MAX_HEAD;
    // Tolerate empty lines before a request (RFC 9112 2.2), within budget.
    let line = loop {
        let first = budget == MAX_HEAD;
        match read_line(r, &mut budget) {
            // An idle keep-alive connection timing out is a normal close.
            Err(Reject::Status(408, _)) if first => return Err(Reject::Closed),
            Err(e) => return Err(e),
            Ok(None) => return Err(Reject::Closed),
            Ok(Some(l)) if l.is_empty() => continue,
            Ok(Some(l)) => break l,
        }
    };
    let line = String::from_utf8(line).map_err(|_| Reject::Status(400, "bad request line"))?;
    let mut parts = line.split(' ');
    let (Some(method), Some(target), Some(version), None) = (parts.next(), parts.next(), parts.next(), parts.next()) else {
        return Err(Reject::Status(400, "bad request line"));
    };
    if method.is_empty() || !method.bytes().all(token_char) {
        return Err(Reject::Status(400, "bad method"));
    }
    if version != "HTTP/1.1" && version != "HTTP/1.0" {
        return Err(Reject::Status(505, "HTTP version not supported"));
    }
    if target.len() > MAX_TARGET {
        return Err(Reject::Status(414, "URI too long"));
    }
    if !target.starts_with('/') || !target.bytes().all(|b| (0x21..0x7f).contains(&b)) {
        return Err(Reject::Status(400, "bad request target"));
    }
    let mut headers: Vec<(String, String)> = Vec::new();
    loop {
        let Some(l) = read_line(r, &mut budget)? else { return Err(Reject::Status(400, "incomplete request")) };
        if l.is_empty() {
            break;
        }
        if headers.len() >= MAX_HEADERS {
            return Err(Reject::Status(431, "too many headers"));
        }
        if l[0] == b' ' || l[0] == b'\t' {
            return Err(Reject::Status(400, "folded header line"));
        }
        let colon = l.iter().position(|&b| b == b':').ok_or(Reject::Status(400, "header without colon"))?;
        let (name, value) = (&l[..colon], &l[colon + 1..]);
        if name.is_empty() || !name.iter().all(|&b| token_char(b)) {
            return Err(Reject::Status(400, "bad header name"));
        }
        if value.iter().any(|&b| (b < 0x20 && b != b'\t') || b == 0x7f) {
            return Err(Reject::Status(400, "control character in header"));
        }
        let value = String::from_utf8_lossy(value).trim_matches([' ', '\t']).to_string();
        headers.push((String::from_utf8_lossy(name).into_owned(), value));
    }
    let mut req = Request { method: method.into(), target: target.into(), version: version.into(), headers, body: Vec::new() };
    if req.header("transfer-encoding").is_some() {
        // The Python server reads Content-Length only. Accepting chunked
        // here would let the two disagree about where a request ends.
        return Err(Reject::Status(501, "transfer-encoding is not supported"));
    }
    let lengths: Vec<&str> = req.headers.iter().filter(|(n, _)| n.eq_ignore_ascii_case("content-length")).map(|(_, v)| v.as_str()).collect();
    let length = match lengths.as_slice() {
        [] => 0,
        [first, rest @ ..] => {
            if rest.iter().any(|v| v != first) || first.is_empty() || !first.bytes().all(|b| b.is_ascii_digit()) || first.len() > 12 {
                return Err(Reject::Status(400, "bad content-length"));
            }
            first.parse::<usize>().map_err(|_| Reject::Status(400, "bad content-length"))?
        }
    };
    if length > MAX_BODY {
        return Err(Reject::Status(413, "request body too large"));
    }
    let mut body = vec![0u8; length];
    r.read_exact(&mut body).map_err(|_| Reject::Status(400, "incomplete body"))?;
    req.body = body;
    Ok(req)
}

// ----------------------------------------------------------------- output

fn http_date() -> String {
    let now = Instant::now();
    let (y, m, d, h, mi, s, _) = now.parts();
    let days = now.micros.div_euclid(86_400_000_000);
    let wd = ["Thu", "Fri", "Sat", "Sun", "Mon", "Tue", "Wed"][days.rem_euclid(7) as usize];
    let mon = ["Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec"][(m - 1) as usize];
    format!("{wd}, {d:02} {mon} {y} {h:02}:{mi:02}:{s:02} GMT")
}

fn reason(status: u16) -> &'static str {
    match status {
        200 => "OK",
        400 => "Bad Request",
        404 => "Not Found",
        408 => "Request Timeout",
        413 => "Content Too Large",
        414 => "URI Too Long",
        431 => "Request Header Fields Too Large",
        501 => "Not Implemented",
        502 => "Bad Gateway",
        503 => "Service Unavailable",
        505 => "HTTP Version Not Supported",
        _ => "Error",
    }
}

/// A response with the security headers every Mobius response carries.
pub fn response(status: u16, content_type: &str, body: &[u8], extra: &[(&str, &str)], keep_alive: bool) -> Vec<u8> {
    let mut head = format!(
        "HTTP/1.1 {status} {}\r\nServer: Mobius\r\nDate: {}\r\nContent-Type: {content_type}\r\nContent-Length: {}\r\n\
         X-Content-Type-Options: nosniff\r\nX-Frame-Options: DENY\r\nReferrer-Policy: no-referrer\r\nCache-Control: no-store\r\n",
        reason(status), http_date(), body.len());
    for (k, v) in extra {
        head.push_str(&format!("{k}: {v}\r\n"));
    }
    head.push_str(if keep_alive { "Connection: keep-alive\r\n\r\n" } else { "Connection: close\r\n\r\n" });
    let mut out = head.into_bytes();
    out.extend_from_slice(body);
    out
}

fn json_error(status: u16, message: &str, keep_alive: bool) -> Vec<u8> {
    let mut body = String::from("{\"error\": ");
    crate::json::write_str(&mut body, message);
    body.push('}');
    response(status, "application/json; charset=utf-8", body.as_bytes(), &[], keep_alive)
}

// ----------------------------------------------------------------- static

fn content_type(path: &Path) -> String {
    let ext = path.extension().and_then(|e| e.to_str()).unwrap_or("").to_ascii_lowercase();
    let base = match ext.as_str() {
        "html" => "text/html",
        "js" => "text/javascript",
        "css" => "text/css",
        "svg" => "image/svg+xml",
        "json" => "application/json",
        "png" => "image/png",
        "ico" => "image/vnd.microsoft.icon",
        "md" => "text/markdown",
        "woff2" => "font/woff2",
        _ => "application/octet-stream",
    };
    if matches!(ext.as_str(), "js" | "css" | "html" | "svg" | "json") {
        format!("{base}; charset=utf-8")
    } else {
        base.to_string()
    }
}

/// The file for a console path, or index.html (single-page app fallback).
/// Stricter than the Python version: any odd component (`..`, `.`,
/// backslash, drive letter, NUL) falls back instead of being resolved.
pub fn static_file(web: &Path, path: &str) -> PathBuf {
    let index = web.join("index.html");
    let rel = path.trim_start_matches('/');
    if rel.is_empty() {
        return index;
    }
    let mut target = web.to_path_buf();
    for part in rel.split('/') {
        if part.is_empty() || part == "." || part == ".." || part.contains(['\\', ':', '\0']) {
            return index;
        }
        target.push(part);
    }
    match (target.canonicalize(), web.canonicalize()) {
        (Ok(t), Ok(w)) if t.starts_with(&w) && t.is_file() => t,
        _ => index,
    }
}

fn serve_static(web: &Path, req: &Request, keep_alive: bool) -> Vec<u8> {
    let file = static_file(web, req.path());
    let body = std::fs::read(&file).unwrap_or_default();
    let ctype = content_type(&file);
    let ext = file.extension().and_then(|e| e.to_str()).unwrap_or("");
    let mut extra = vec![("Content-Security-Policy", CSP)];
    if ext == "woff2" || ext == "svg" {
        extra.push(("Cache-Control", "public, max-age=31536000, immutable"));
    }
    response(200, &ctype, &body, &extra, keep_alive)
}

// ------------------------------------------------------------------ proxy

const HOP_BY_HOP: [&str; 8] = ["connection", "keep-alive", "proxy-connection", "te", "trailer", "upgrade", "transfer-encoding",
                               "proxy-authorization"];

fn forward(upstream: &str, req: &Request, keep_alive: bool) -> Vec<u8> {
    let attempt = || -> io::Result<Vec<u8>> {
        let addr = upstream.to_socket_addrs()?.next().ok_or_else(|| io::Error::other("no upstream address"))?;
        let mut up = TcpStream::connect_timeout(&addr, Duration::from_secs(5))?;
        up.set_read_timeout(Some(UPSTREAM_TIMEOUT))?;
        up.set_write_timeout(Some(UPSTREAM_TIMEOUT))?;
        let mut head = format!("{} {} HTTP/1.1\r\n", req.method, req.target);
        for (n, v) in &req.headers {
            if !HOP_BY_HOP.iter().any(|h| n.eq_ignore_ascii_case(h)) && !n.eq_ignore_ascii_case("content-length") {
                head.push_str(&format!("{n}: {v}\r\n"));
            }
        }
        if !req.body.is_empty() || req.header("content-length").is_some() {
            head.push_str(&format!("Content-Length: {}\r\n", req.body.len()));
        }
        head.push_str("Connection: close\r\n\r\n");
        up.write_all(head.as_bytes())?;
        up.write_all(&req.body)?;
        up.flush()?;
        let mut reader = BufReader::new(up);
        // Status line and headers from a trusted peer, still bounded.
        let mut budget = MAX_HEAD;
        let status = read_line(&mut reader, &mut budget).map_err(|_| io::Error::other("bad upstream head"))?
            .ok_or_else(|| io::Error::other("upstream closed"))?;
        let mut out_head = String::from_utf8(status).map_err(|_| io::Error::other("bad status"))?;
        out_head.push_str("\r\n");
        let mut length: Option<usize> = None;
        loop {
            let l = read_line(&mut reader, &mut budget).map_err(|_| io::Error::other("bad upstream head"))?
                .ok_or_else(|| io::Error::other("upstream closed"))?;
            if l.is_empty() {
                break;
            }
            let text = String::from_utf8_lossy(&l).into_owned();
            let name = text.split(':').next().unwrap_or("").trim().to_ascii_lowercase();
            if name == "content-length" {
                length = text.split_once(':').and_then(|(_, v)| v.trim().parse().ok());
            }
            if HOP_BY_HOP.contains(&name.as_str()) {
                continue;
            }
            out_head.push_str(&text);
            out_head.push_str("\r\n");
        }
        let mut body = Vec::new();
        match length {
            Some(n) if n <= 512 * 1024 * 1024 => {
                body.resize(n, 0);
                reader.read_exact(&mut body)?;
            }
            Some(_) => return Err(io::Error::other("upstream body too large")),
            None => {
                reader.read_to_end(&mut body)?;
                out_head.push_str(&format!("Content-Length: {}\r\n", body.len()));
            }
        }
        out_head.push_str(if keep_alive { "Connection: keep-alive\r\n\r\n" } else { "Connection: close\r\n\r\n" });
        let mut out = out_head.into_bytes();
        out.extend_from_slice(&body);
        Ok(out)
    };
    attempt().unwrap_or_else(|_| json_error(502, "the API service is not answering", keep_alive))
}

// ------------------------------------------------------------- connection

pub struct Config {
    pub upstream: String,
    pub web: PathBuf,
}

/// Answer one already-parsed request.
pub fn answer(cfg: &Config, req: &Request) -> Vec<u8> {
    let keep_alive = req.keep_alive();
    if !matches!(req.method.as_str(), "GET" | "POST" | "PUT" | "DELETE") {
        return json_error(501, &format!("unsupported method ({})", req.method), keep_alive);
    }
    let path = req.path();
    if path.starts_with("/api/") {
        return forward(&cfg.upstream, req, keep_alive);
    }
    if req.method == "GET" {
        return serve_static(&cfg.web, req, keep_alive);
    }
    json_error(404, "not found", keep_alive)
}

fn handle(cfg: &Config, stream: TcpStream) {
    let _ = stream.set_nodelay(true);
    let _ = stream.set_write_timeout(Some(BODY_TIMEOUT));
    let Ok(read_half) = stream.try_clone() else { return };
    let mut reader = BufReader::with_capacity(16 * 1024, read_half);
    let mut writer = stream;
    for _ in 0..MAX_REQUESTS_PER_CONNECTION {
        let _ = writer.set_read_timeout(Some(HEAD_TIMEOUT));
        let reply = match read_request(&mut reader) {
            Ok(req) => {
                let ka = req.keep_alive();
                let r = answer(cfg, &req);
                if writer.write_all(&r).is_err() || !ka {
                    break;
                }
                continue;
            }
            Err(Reject::Closed) => break,
            Err(Reject::Status(code, msg)) => json_error(code, msg, false),
        };
        let _ = writer.write_all(&reply);
        break;
    }
    let _ = writer.flush();
    let _ = writer.shutdown(Shutdown::Both);
}

/// Accept connections until the process is stopped.
pub fn run(listen: &str, cfg: Config) -> io::Result<()> {
    let listener = TcpListener::bind(listen)?;
    let cfg = Arc::new(cfg);
    let active = Arc::new(AtomicUsize::new(0));
    println!("mobius-core gateway listening on {}", listener.local_addr()?);
    let _ = io::stdout().flush();
    for stream in listener.incoming() {
        let Ok(mut stream) = stream else { continue };
        if active.load(Ordering::SeqCst) >= MAX_CONNECTIONS {
            let _ = stream.write_all(&json_error(503, "too many connections", false));
            continue;
        }
        active.fetch_add(1, Ordering::SeqCst);
        let (worker_cfg, worker_active) = (Arc::clone(&cfg), Arc::clone(&active));
        let spawned = std::thread::Builder::new().stack_size(256 * 1024).spawn(move || {
            handle(&worker_cfg, stream);
            worker_active.fetch_sub(1, Ordering::SeqCst);
        });
        if spawned.is_err() {
            active.fetch_sub(1, Ordering::SeqCst); // the worker never ran
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn parse(raw: &str) -> Result<Request, Reject> {
        read_request(&mut BufReader::new(raw.as_bytes()))
    }

    #[test]
    fn strict_parsing() {
        let ok = parse("POST /api/v1/x?y=1 HTTP/1.1\r\nHost: a\r\nContent-Length: 2\r\n\r\nhi").unwrap();
        assert_eq!(ok.body, b"hi");
        assert_eq!(ok.path(), "/api/v1/x");
        assert!(ok.keep_alive());
        let rej = |raw: &str| match parse(raw) {
            Err(Reject::Status(c, _)) => c,
            other => panic!("{other:?}"),
        };
        assert_eq!(rej("POST / HTTP/1.1\r\nTransfer-Encoding: chunked\r\n\r\n0\r\n\r\n"), 501);
        assert_eq!(rej("POST / HTTP/1.1\r\nContent-Length: 1\r\nContent-Length: 2\r\n\r\nab"), 400);
        assert_eq!(rej("GET / HTTP/1.1\r\nX: a\r\n folded\r\n\r\n"), 400);
        assert_eq!(rej("GET / HTTP/1.1\r\nBad Name: a\r\n\r\n"), 400);
        assert_eq!(rej("GET http://evil/ HTTP/1.1\r\n\r\n"), 400);
        assert_eq!(rej("GET / HTTP/2.0\r\n\r\n"), 505);
        assert_eq!(rej("GET /\x01 HTTP/1.1\r\n\r\n"), 400);
        assert_eq!(rej("POST / HTTP/1.1\r\nContent-Length: +5\r\n\r\n"), 400);
        let big = format!("GET / HTTP/1.1\r\nX: {}\r\n\r\n", "a".repeat(MAX_HEAD));
        assert_eq!(rej(&big), 431);
        assert!(matches!(parse(""), Err(Reject::Closed)));
    }

    #[test]
    fn static_paths_stay_inside() {
        let web = std::env::temp_dir();
        let index = web.join("index.html");
        for p in ["/../secret", "/a/../../b", "/..\\x", "/C:/Windows/win.ini", "/%2e%2e/x", "/./x", "//etc/passwd"] {
            let f = static_file(&web, p);
            assert!(f == index || f.starts_with(web.canonicalize().unwrap()), "{p} -> {f:?}");
        }
    }
}
