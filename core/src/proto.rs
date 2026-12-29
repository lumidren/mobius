//! The wire protocol between the Python platform and the Rust core.
//!
//! The core runs as its own process and talks over stdin/stdout, so it
//! needs no `unsafe` FFI, and a fault in the core can never corrupt the
//! Python process: the bridge just falls back to Python.
//!
//! Every message is a frame: `u32 length (little endian)` then the payload.
//! A request payload is `op: u8`, `count: u32`, then `count` fields, each a
//! `u32 length` and that many bytes. A reply payload is `status: u8` then
//! the body bytes.

use crate::parse::{self, Outcome};
use crate::waf::{self, Patch, PatchCache, Verdict};
use std::io::{self, Read, Write};

pub const OP_PING: u8 = b'?';
pub const OP_PARSE: u8 = b'P';
pub const OP_PARSE_MANY: u8 = b'M';
pub const OP_WAF_SIGNATURES: u8 = b'S';
pub const OP_WAF_PATCHES: u8 = b'V';
pub const OP_BENCH: u8 = b'B';
pub const OP_RULES: u8 = b'R';
pub const OP_PDF: u8 = b'D';

pub const ST_OK: u8 = 0;
pub const ST_NONE: u8 = 1;
pub const ST_DEFER: u8 = 2;
pub const ST_ERROR: u8 = 3;
/// The input is refused, with a message (Python raises the same error).
pub const ST_REFUSED: u8 = 4;

/// Frames larger than this are refused: the platform never sends them, and
/// a bound keeps a confused peer from making the core allocate gigabytes.
pub const MAX_FRAME: usize = 64 * 1024 * 1024;

fn read_u32(buf: &[u8], pos: &mut usize) -> Option<u32> {
    let b = buf.get(*pos..*pos + 4)?;
    *pos += 4;
    Some(u32::from_le_bytes([b[0], b[1], b[2], b[3]]))
}

/// Splits a request payload into (op, fields). None if it is malformed.
pub fn decode(payload: &[u8]) -> Option<(u8, Vec<&[u8]>)> {
    let op = *payload.first()?;
    let mut pos = 1;
    let count = read_u32(payload, &mut pos)? as usize;
    if count > payload.len() {
        return None;
    }
    let mut fields = Vec::with_capacity(count);
    for _ in 0..count {
        let len = read_u32(payload, &mut pos)? as usize;
        fields.push(payload.get(pos..pos.checked_add(len)?)?);
        pos += len;
    }
    if pos != payload.len() {
        return None;
    }
    Some((op, fields))
}

fn text(field: &[u8]) -> Option<&str> {
    std::str::from_utf8(field).ok()
}

fn parse_reply(source: &str, raw: &str) -> (u8, Vec<u8>) {
    match parse::parse(source, raw) {
        Outcome::Event(e) => (ST_OK, parse::with_raw_log(&e, raw).into_bytes()),
        Outcome::NoMatch => (ST_NONE, Vec::new()),
        Outcome::Defer => (ST_DEFER, Vec::new()),
    }
}

fn verdict_reply(v: Verdict) -> (u8, Vec<u8>) {
    match v {
        Verdict::Hit(id) => (ST_OK, id.into_bytes()),
        Verdict::Clean => (ST_NONE, Vec::new()),
        Verdict::Defer => (ST_DEFER, Vec::new()),
    }
}

#[derive(Default)]
pub struct Core {
    patches: PatchCache,
}

impl Core {
    /// Handle one request payload and return the reply payload.
    pub fn handle(&mut self, payload: &[u8]) -> Vec<u8> {
        let (status, body) = self.dispatch(payload).unwrap_or((ST_ERROR, b"malformed request".to_vec()));
        let mut out = Vec::with_capacity(body.len() + 1);
        out.push(status);
        out.extend_from_slice(&body);
        out
    }

    fn dispatch(&mut self, payload: &[u8]) -> Option<(u8, Vec<u8>)> {
        let (op, fields) = decode(payload)?;
        match op {
            OP_PING => Some((ST_OK, concat!("mobius-core ", env!("CARGO_PKG_VERSION")).as_bytes().to_vec())),
            OP_PARSE => {
                let [source, raw] = fields.as_slice() else { return None };
                match (text(source), text(raw)) {
                    (Some(s), Some(r)) => Some(parse_reply(s, r)),
                    _ => Some((ST_DEFER, Vec::new())),
                }
            }
            OP_PARSE_MANY => {
                // One field: records joined by 0x1e, each "source 0x1f line".
                // Reply: a JSON array with, per record, the event (without
                // raw_log), null for "no match" or 0 for "defer".
                let [batch] = fields.as_slice() else { return None };
                let batch = text(batch)?;
                let mut body = String::with_capacity(batch.len() * 2 + 2);
                body.push('[');
                if !batch.is_empty() {
                    for (i, record) in batch.split('\u{1e}').enumerate() {
                        if i > 0 {
                            body.push(',');
                        }
                        match record.split_once('\u{1f}') {
                            Some((source, raw)) => match parse::parse(source, raw) {
                                Outcome::Event(e) => body.push_str(&e),
                                Outcome::NoMatch => body.push_str("null"),
                                Outcome::Defer => body.push('0'),
                            },
                            None => body.push('0'),
                        }
                    }
                }
                body.push(']');
                Some((ST_OK, body.into_bytes()))
            }
            OP_WAF_SIGNATURES => {
                let values: Option<Vec<&str>> = fields.iter().map(|f| text(f)).collect();
                Some(match values {
                    Some(v) => verdict_reply(waf::first_signature(&v)),
                    None => (ST_DEFER, Vec::new()),
                })
            }
            OP_WAF_PATCHES => {
                // fields: path, n_values, (name, value)*, (id, path_re, param, pattern)*
                let path = text(fields.first()?)?;
                let n: usize = text(fields.get(1)?)?.parse().ok()?;
                // n comes from the peer: checked arithmetic, never trusted.
                let values_end = n.checked_mul(2)?.checked_add(2)?;
                if fields.len() < values_end || !(fields.len() - values_end).is_multiple_of(4) {
                    return None;
                }
                let mut decoded = Vec::with_capacity(n);
                for pair in fields[2..values_end].as_chunks::<2>().0 {
                    match (text(pair[0]), text(pair[1])) {
                        (Some(k), Some(v)) => decoded.push((k, v)),
                        _ => return Some((ST_DEFER, Vec::new())),
                    }
                }
                let mut patches = Vec::new();
                for p in fields[values_end..].as_chunks::<4>().0 {
                    patches.push(Patch { id: text(p[0])?, path: text(p[1])?, param: text(p[2])?, pattern: text(p[3])? });
                }
                Some(verdict_reply(self.patches.first_patch(path, &decoded, &patches)))
            }
            OP_RULES => {
                let [ctx, events] = fields.as_slice() else { return None };
                Some(match (text(ctx), text(events)) {
                    (Some(c), Some(e)) => match crate::rules::evaluate(c, e) {
                        Ok(hits) => (ST_OK, hits.into_bytes()),
                        Err(_) => (ST_DEFER, Vec::new()),
                    },
                    _ => (ST_DEFER, Vec::new()),
                })
            }
            OP_PDF => {
                let [data] = fields.as_slice() else { return None };
                Some(match crate::pdf::extract_pages(data) {
                    crate::pdf::Outcome::Pages(pages) => {
                        let mut body = String::from("[");
                        for (i, p) in pages.iter().enumerate() {
                            if i > 0 {
                                body.push(',');
                            }
                            crate::json::write_str(&mut body, p);
                        }
                        body.push(']');
                        (ST_OK, body.into_bytes())
                    }
                    crate::pdf::Outcome::Refused(msg) => (ST_REFUSED, msg.into_bytes()),
                    crate::pdf::Outcome::Defer => (ST_DEFER, Vec::new()),
                })
            }
            OP_BENCH => {
                // fields: repeat, (source, line)*. Reply: lines parsed per second.
                let repeat: usize = text(fields.first()?)?.parse().ok()?;
                let pairs: Vec<(&str, &str)> = fields[1..]
                    .as_chunks::<2>()
                    .0
                    .iter()
                    .filter_map(|p| Some((text(p[0])?, text(p[1])?)))
                    .collect();
                let started = std::time::Instant::now();
                let mut n = 0usize;
                for _ in 0..repeat.min(10_000) {
                    for (s, r) in &pairs {
                        let _ = std::hint::black_box(parse::parse(s, r));
                        n += 1;
                    }
                }
                let rate = n as f64 / started.elapsed().as_secs_f64().max(1e-9);
                Some((ST_OK, format!("{rate:.0}").into_bytes()))
            }
            _ => None,
        }
    }
}

/// Serve requests until the peer closes the pipe.
pub fn serve(input: &mut impl Read, output: &mut impl Write) -> io::Result<()> {
    let mut core = Core::default();
    let mut header = [0u8; 4];
    loop {
        match input.read_exact(&mut header) {
            Ok(()) => {}
            Err(e) if e.kind() == io::ErrorKind::UnexpectedEof => return Ok(()),
            Err(e) => return Err(e),
        }
        let len = u32::from_le_bytes(header) as usize;
        if len > MAX_FRAME {
            return Err(io::Error::new(io::ErrorKind::InvalidData, "frame too large"));
        }
        let mut payload = vec![0u8; len];
        input.read_exact(&mut payload)?;
        let reply = core.handle(&payload);
        output.write_all(&(reply.len() as u32).to_le_bytes())?;
        output.write_all(&reply)?;
        output.flush()?;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn frame(op: u8, fields: &[&[u8]]) -> Vec<u8> {
        let mut p = vec![op];
        p.extend_from_slice(&(fields.len() as u32).to_le_bytes());
        for f in fields {
            p.extend_from_slice(&(f.len() as u32).to_le_bytes());
            p.extend_from_slice(f);
        }
        p
    }

    #[test]
    fn malformed_requests_never_panic() {
        let mut core = Core::default();
        for bad in [&b""[..], b"P", b"P\xff\xff\xff\xff", b"P\x01\x00\x00\x00\x09\x00\x00\x00ab", b"Z\x00\x00\x00\x00"] {
            assert_eq!(core.handle(bad)[0], ST_ERROR);
        }
        assert_eq!(core.handle(&frame(OP_PARSE, &[b"nginx", b"\xff\xfe"]))[0], ST_DEFER);
        // A parameter count chosen to overflow `2 + 2 * n` must be refused, not panic.
        for n in ["9223372036854775807", "18446744073709551615", "9223372036854775806"] {
            assert_eq!(core.handle(&frame(OP_WAF_PATCHES, &[b"/x", n.as_bytes()]))[0], ST_ERROR);
        }
    }

    #[test]
    fn round_trip_over_pipe() {
        let mut input = Vec::new();
        let req = frame(OP_PING, &[]);
        input.extend_from_slice(&(req.len() as u32).to_le_bytes());
        input.extend_from_slice(&req);
        let mut out = Vec::new();
        serve(&mut &input[..], &mut out).unwrap();
        assert!(out.len() > 5 && out[4] == ST_OK);
    }
}
