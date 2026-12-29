//! PDF text extraction, ported from `mobius/grc/pdftext.py`.
//!
//! GRC reads regulations that users upload, so every byte here is
//! attacker-controlled. Compared with the Python reader this one:
//!   * caps decompression (64 MiB per stream, 256 MiB per file): a zip-bomb
//!     stream is refused instead of filling memory;
//!   * finds `endobj` with one precomputed index instead of re-scanning the
//!     file from every candidate object, so crafted files cannot make object
//!     discovery quadratic;
//!   * bounds the page-tree walk.
//!
//! Every regular expression of the Python reader is reproduced as a small
//! hand-written scanner with the same leftmost-first result (each one is
//! commented with the pattern it replaces), and every Python value
//! conversion that could raise, or that we do not reproduce, defers.

use crate::inflate;
use std::collections::HashMap;

pub const STREAM_LIMIT: usize = 64 * 1024 * 1024;
pub const FILE_LIMIT: usize = 256 * 1024 * 1024;
const MAX_DEPTH: usize = 400;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Outcome {
    /// Text of each page.
    Pages(Vec<String>),
    /// Python raises PDFError with this message (or the core refuses the file).
    Refused(String),
    /// Outside the proven scope: let Python read it.
    Defer,
}

#[derive(Debug)]
enum Stop {
    Refused(String),
    Defer,
}

type R<T> = Result<T, Stop>;

fn refused<T>(msg: &str) -> R<T> {
    Err(Stop::Refused(msg.to_string()))
}

// --------------------------------------------------------------- scanning

/// Python `bytes` regex classes (ASCII only).
fn is_space(b: u8) -> bool {
    matches!(b, b' ' | b'\t' | b'\n' | b'\r' | 0x0b | 0x0c)
}
fn is_digit(b: u8) -> bool {
    b.is_ascii_digit()
}
fn is_word(b: u8) -> bool {
    b.is_ascii_alphanumeric() || b == b'_'
}
fn run(data: &[u8], from: usize, pred: impl Fn(u8) -> bool) -> usize {
    data[from.min(data.len())..].iter().take_while(|&&b| pred(b)).count()
}
fn strip(data: &[u8]) -> &[u8] {
    let start = run(data, 0, is_space);
    let end = data.len() - data[start..].iter().rev().take_while(|&&b| is_space(b)).count();
    &data[start..end]
}
fn find(hay: &[u8], needle: &[u8], from: usize) -> Option<usize> {
    if needle.is_empty() || from > hay.len() {
        return None;
    }
    hay[from..].windows(needle.len()).position(|w| w == needle).map(|i| i + from)
}
fn rfind(hay: &[u8], needle: &[u8]) -> Option<usize> {
    hay.windows(needle.len()).rposition(|w| w == needle)
}

/// Python `int(b"...")` for base 10 (strip, sign, single underscores).
fn py_int(token: &[u8]) -> R<i64> {
    let text = std::str::from_utf8(token).map_err(|_| Stop::Defer)?;
    let n = crate::py::int_str(text).ok_or(Stop::Defer)?;
    n.parse::<i64>().map_err(|_| Stop::Defer)
}

/// Digits matched by `\d+` (always non-empty) as a small integer.
fn digits_value(d: &[u8]) -> R<i64> {
    if d.len() > 15 {
        return Err(Stop::Defer);
    }
    Ok(d.iter().fold(0i64, |acc, &b| acc * 10 + (b - b'0') as i64))
}

/// `(\d+)\s+(\d+)\s+R` anchored at `p`: Some((end, num, gen)).
fn ref_at(data: &[u8], p: usize) -> R<Option<(usize, i64, i64)>> {
    let d1 = run(data, p, is_digit);
    if d1 == 0 {
        return Ok(None);
    }
    let s1 = run(data, p + d1, is_space);
    if s1 == 0 {
        return Ok(None);
    }
    let q = p + d1 + s1;
    let d2 = run(data, q, is_digit);
    if d2 == 0 {
        return Ok(None);
    }
    let s2 = run(data, q + d2, is_space);
    if s2 == 0 || data.get(q + d2 + s2) != Some(&b'R') {
        return Ok(None);
    }
    Ok(Some((q + d2 + s2 + 1, digits_value(&data[p..p + d1])?, digits_value(&data[q..q + d2])?)))
}

/// `REF.finditer(data)`: object numbers of every `N G R`.
fn refs(data: &[u8]) -> R<Vec<i64>> {
    let mut out = Vec::new();
    let mut p = 0;
    while p < data.len() {
        match ref_at(data, p)? {
            Some((end, num, _)) => {
                out.push(num);
                p = end;
            }
            // A start inside the same digit run would fail the same way.
            None => p += run(data, p, is_digit).max(1),
        }
    }
    Ok(out)
}

/// `REF.fullmatch(value.strip())` -> object number.
fn ref_full(value: &[u8]) -> R<Option<i64>> {
    let v = strip(value);
    Ok(match ref_at(v, 0)? {
        Some((end, num, _)) if end == v.len() => Some(num),
        _ => None,
    })
}

/// `re.search(rb"/Key(?![A-Za-z])\s*", head)` -> end of the match.
fn key_at(head: &[u8], key: &[u8]) -> Option<usize> {
    let mut from = 0;
    while let Some(i) = find(head, b"/", from) {
        let end = i + 1 + key.len();
        if head.get(i + 1..end) == Some(key) && !head.get(end).is_some_and(|b| b.is_ascii_alphabetic()) {
            return Some(end + run(head, end, is_space));
        }
        from = i + 1;
    }
    None
}

/// `re.search(rb"/Type\s*/Name(?![a-zA-Z])", head)` (with or without the lookahead).
fn has_type(head: &[u8], name: &[u8], lookahead: bool) -> bool {
    let mut from = 0;
    while let Some(i) = find(head, b"/Type", from) {
        let j = i + 5 + run(head, i + 5, is_space);
        if head.get(j) == Some(&b'/') && head.get(j + 1..j + 1 + name.len()) == Some(name) {
            let after = j + 1 + name.len();
            if !lookahead || !head.get(after).is_some_and(|b| b.is_ascii_alphabetic()) {
                return true;
            }
        }
        from = i + 1;
    }
    false
}

fn name_char(b: u8) -> bool {
    !is_space(b) && !b"/<>[]".contains(&b)
}

// --------------------------------------------------------------- document

struct Document {
    order: Vec<i64>,
    objects: HashMap<i64, (Vec<u8>, Option<Vec<u8>>)>,
    budget: usize,
}

impl Document {
    fn insert(&mut self, num: i64, value: (Vec<u8>, Option<Vec<u8>>)) {
        if self.objects.insert(num, value).is_none() {
            self.order.push(num);
        }
    }

    fn inflate(&mut self, data: &[u8]) -> R<Vec<u8>> {
        // _inflate: zlib (wbits 15) first, then raw deflate (-15); b"" if both raise.
        let limit = STREAM_LIMIT.min(self.budget);
        let out = match inflate::zlib(data, limit) {
            Ok(v) => v,
            Err(inflate::Error::TooLarge) => return refused("a compressed stream expands beyond the size limit"),
            Err(inflate::Error::Invalid) => match inflate::raw(data, limit) {
                Ok(v) => v,
                Err(inflate::Error::TooLarge) => return refused("a compressed stream expands beyond the size limit"),
                Err(inflate::Error::Invalid) => Vec::new(),
            },
        };
        self.budget -= out.len();
        Ok(out)
    }

    /// `_split_stream(body)`
    fn split_stream(&mut self, body: &[u8]) -> R<(Vec<u8>, Option<Vec<u8>>)> {
        // re.search(rb"stream\r?\n", body)
        let mut from = 0;
        let found = loop {
            let Some(i) = find(body, b"stream", from) else { break None };
            let after = i + 6;
            if body.get(after) == Some(&b'\n') {
                break Some((i, after + 1));
            }
            if body.get(after) == Some(&b'\r') && body.get(after + 1) == Some(&b'\n') {
                break Some((i, after + 2));
            }
            from = i + 1;
        };
        let Some((start, end_m)) = found else { return Ok((body.to_vec(), None)) };
        let end = rfind(body, b"endstream").unwrap_or(body.len());
        let raw: &[u8] = if end >= end_m { &body[end_m..end] } else { &[] };
        let head = body[..start].to_vec();
        if find(&head, b"FlateDecode", 0).is_none() {
            return Ok((head, Some(raw.to_vec())));
        }
        let trimmed_len = raw.len() - raw.iter().rev().take_while(|&&b| b == b'\r' || b == b'\n').count();
        let mut out = self.inflate(&raw[..trimmed_len])?;
        if out.is_empty() {
            out = self.inflate(raw)?;
        }
        Ok((head, Some(out)))
    }

    fn new(data: &[u8]) -> R<Document> {
        if !data[run(data, 0, is_space)..].starts_with(b"%PDF") {
            return refused("not a PDF file");
        }
        let mut doc = Document { order: Vec::new(), objects: HashMap::new(), budget: FILE_LIMIT };
        // OBJ = rb"(\d+)\s+(\d+)\s+obj\b(.*?)\bendobj" (re.S), finditer.
        // Every "endobj" that sits on a word boundary, found once.
        let mut ends = Vec::new();
        let mut from = 0;
        while let Some(i) = find(data, b"endobj", from) {
            if i == 0 || !is_word(data[i - 1]) {
                ends.push(i);
            }
            from = i + 1;
        }
        let mut p = 0;
        while p < data.len() {
            let d1 = run(data, p, is_digit);
            let ok = (|| {
                if d1 == 0 {
                    return None;
                }
                let s1 = run(data, p + d1, is_space);
                if s1 == 0 {
                    return None;
                }
                let q = p + d1 + s1;
                let d2 = run(data, q, is_digit);
                let s2 = run(data, q + d2, is_space);
                if d2 == 0 || s2 == 0 {
                    return None;
                }
                let o = q + d2 + s2;
                if data.get(o..o + 3) != Some(b"obj") || data.get(o + 3).is_some_and(|&b| is_word(b)) {
                    return None;
                }
                let body_start = o + 3;
                let k = ends.partition_point(|&e| e < body_start);
                ends.get(k).map(|&e| (body_start, e))
            })();
            match ok {
                Some((body_start, e)) => {
                    let num = digits_value(&data[p..p + d1])?;
                    let body = &data[body_start..e];
                    let value = doc.split_stream(body)?;
                    doc.insert(num, value);
                    p = e + 6;
                }
                // A start inside the same digit run would fail the same way.
                None => p += d1.max(1),
            }
        }
        // Object streams (PDF 1.5+): unpack in a snapshot of the current order.
        for num in doc.order.clone() {
            let (head, stream) = doc.objects[&num].clone();
            let Some(stream) = stream.filter(|s| !s.is_empty()) else { continue };
            if find(&head, b"/ObjStm", 0).is_none() {
                continue;
            }
            let num_after = |key: &[u8]| -> Option<&[u8]> {
                // re.search(rb"/N\s+(\d+)", head)
                let mut from = 0;
                while let Some(i) = find(&head, key, from) {
                    let s = run(&head, i + key.len(), is_space);
                    let d = run(&head, i + key.len() + s, is_digit);
                    if s > 0 && d > 0 {
                        return Some(&head[i + key.len() + s..i + key.len() + s + d]);
                    }
                    from = i + 1;
                }
                None
            };
            let (Some(n), Some(first)) = (num_after(b"/N"), num_after(b"/First")) else { continue };
            let (n, first) = (digits_value(n)?, digits_value(first)?);
            let table: Vec<&[u8]> = py_slice(&stream, 0, first).split(|&b| is_space(b)).filter(|t| !t.is_empty()).collect();
            let k = (table.len() as i64).min(n.saturating_mul(2)) - 1;
            let mut pairs = Vec::new();
            let mut i = 0;
            while i < k {
                pairs.push((py_int(table[i as usize])?, py_int(table[i as usize + 1])?));
                i += 2;
            }
            for (idx, &(obj_num, offset)) in pairs.iter().enumerate() {
                let end = if idx + 1 < pairs.len() { pairs[idx + 1].1 } else { stream.len() as i64 - first };
                if doc.objects.contains_key(&obj_num) {
                    continue;
                }
                let piece = py_slice(&stream, first.saturating_add(offset), first.saturating_add(end)).to_vec();
                doc.insert(obj_num, (piece, None));
            }
        }
        if doc.objects.is_empty() {
            return refused("no PDF objects found");
        }
        Ok(doc)
    }

    fn head(&self, num: i64) -> &[u8] {
        self.objects.get(&num).map(|(h, _)| h.as_slice()).unwrap_or(&[])
    }
    fn stream(&self, num: i64) -> &[u8] {
        self.objects.get(&num).and_then(|(_, s)| s.as_deref()).unwrap_or(&[])
    }
    fn resolve<'a>(&'a self, value: &'a [u8]) -> R<&'a [u8]> {
        Ok(match ref_full(value)? {
            Some(n) => self.head(n),
            None => value,
        })
    }

    /// `Document.entry(head, key)`
    fn entry(head: &[u8], key: &[u8]) -> R<Option<Vec<u8>>> {
        let Some(at) = key_at(head, key) else { return Ok(None) };
        let rest = &head[at..];
        if let Some((end, _, _)) = ref_at(rest, 0)? {
            return Ok(Some(rest[..end].to_vec()));
        }
        if rest.first() == Some(&b'[') {
            // rest[:rest.find(b"]") + 1]  (find -1 -> rest[:0])
            return Ok(Some(match find(rest, b"]", 0) {
                Some(i) => rest[..i + 1].to_vec(),
                None => Vec::new(),
            }));
        }
        if rest.starts_with(b"<<") {
            let (mut depth, mut i) = (0i64, 0usize);
            while i < rest.len() {
                if rest[i..].starts_with(b"<<") {
                    depth += 1;
                    i += 2;
                } else if rest[i..].starts_with(b">>") {
                    depth -= 1;
                    i += 2;
                    if depth == 0 {
                        return Ok(Some(rest[..i].to_vec()));
                    }
                } else {
                    i += 1;
                }
            }
        }
        // re.match(rb"[^\s/<>\[\]]+|/[^\s/<>\[\]]+", rest)
        let plain = run(rest, 0, name_char);
        if plain > 0 {
            return Ok(Some(rest[..plain].to_vec()));
        }
        if rest.first() == Some(&b'/') {
            let n = run(rest, 1, name_char);
            if n > 0 {
                return Ok(Some(rest[..1 + n].to_vec()));
            }
        }
        Ok(None)
    }

    fn pages(&self) -> R<Vec<i64>> {
        let root = self.order.iter().copied().find(|n| has_type(self.head(*n), b"Catalog", false));
        let mut ordered = Vec::new();
        if let Some(root) = root {
            if let Some(top) = Document::entry(self.head(root), b"Pages")? {
                if let Some(num) = ref_full(&top)? {
                    let mut seen = Vec::new();
                    self.walk(num, &mut ordered, &mut seen, 0)?;
                }
            }
        }
        if ordered.is_empty() {
            let mut nums: Vec<i64> = self.order.iter().copied().filter(|n| has_type(self.head(*n), b"Page", true)).collect();
            nums.sort();
            ordered = nums;
        }
        Ok(ordered)
    }

    fn walk(&self, num: i64, out: &mut Vec<i64>, seen: &mut Vec<i64>, depth: usize) -> R<()> {
        if depth > MAX_DEPTH {
            return Err(Stop::Defer); // Python would hit its recursion limit
        }
        if seen.contains(&num) {
            return Ok(());
        }
        seen.push(num);
        let head = self.head(num);
        match Document::entry(head, b"Kids")? {
            Some(kids) if !kids.is_empty() => {
                let list = if kids.starts_with(b"[") { kids.clone() } else { self.resolve(&kids)?.to_vec() };
                for r in refs(&list)? {
                    self.walk(r, out, seen, depth + 1)?;
                }
            }
            _ => {
                if has_type(head, b"Page", true) {
                    out.push(num);
                }
            }
        }
        Ok(())
    }

    fn fonts(&self, page: i64) -> R<Vec<(Vec<u8>, Cmap)>> {
        let mut head = self.head(page).to_vec();
        let mut hops = 0;
        let mut resources = Document::entry(&head, b"Resources")?;
        while resources.is_none() && hops < 8 {
            let Some(parent) = Document::entry(&head, b"Parent")? else { break };
            if parent.is_empty() {
                break;
            }
            head = self.resolve(&parent)?.to_vec();
            hops += 1;
            resources = Document::entry(&head, b"Resources")?;
        }
        let Some(resources) = resources else { return Ok(Vec::new()) };
        let Some(font_dict) = Document::entry(self.resolve(&resources)?, b"Font")? else { return Ok(Vec::new()) };
        let dict = self.resolve(&font_dict)?.to_vec();
        let mut maps: Vec<(Vec<u8>, Cmap)> = Vec::new();
        // re.finditer(rb"/([^\s/<>\[\]]+)\s+(\d+)\s+\d+\s+R", dict)
        let mut p = 0;
        while p < dict.len() {
            let found = (|| -> R<Option<(usize, Vec<u8>, i64)>> {
                if dict[p] != b'/' {
                    return Ok(None);
                }
                let n = run(&dict, p + 1, name_char);
                if n == 0 {
                    return Ok(None);
                }
                let name = dict[p + 1..p + 1 + n].to_vec();
                let q = p + 1 + n;
                let s = run(&dict, q, is_space);
                if s == 0 {
                    return Ok(None);
                }
                Ok(ref_at(&dict, q + s)?.map(|(end, num, _)| (end, name, num)))
            })()?;
            match found {
                Some((end, name, num)) => {
                    let cmap = match Document::entry(self.head(num), b"ToUnicode")? {
                        Some(tu) => match ref_full(&tu)? {
                            Some(r) => parse_cmap(self.stream(r))?,
                            None => Cmap::default(),
                        },
                        None => Cmap::default(),
                    };
                    match maps.iter_mut().find(|(k, _)| *k == name) {
                        Some(slot) => slot.1 = cmap,
                        None => maps.push((name, cmap)),
                    }
                    p = end;
                }
                None => p += 1,
            }
        }
        Ok(maps)
    }

    fn contents(&self, page: i64) -> R<Vec<u8>> {
        let Some(value) = Document::entry(self.head(page), b"Contents")? else { return Ok(Vec::new()) };
        if value.is_empty() {
            return Ok(Vec::new());
        }
        let parts: Vec<&[u8]> = refs(&value)?.into_iter().map(|r| self.stream(r)).collect();
        Ok(parts.join(&b'\n'))
    }
}

/// Python slicing `data[start:end]` with clamping and negative indices.
fn py_slice(data: &[u8], start: i64, end: i64) -> &[u8] {
    let len = data.len() as i64;
    let norm = |i: i64| if i < 0 { (len + i).max(0) } else { i.min(len) };
    let (a, b) = (norm(start), norm(end));
    if a >= b { &[] } else { &data[a as usize..b as usize] }
}

// ------------------------------------------------------------------ cmaps

/// A ToUnicode table: code -> text. Kept as an ordered map of Python ints.
#[derive(Default, Clone, Debug)]
struct Cmap {
    table: HashMap<u64, String>,
    max: Option<u64>,
}

impl Cmap {
    fn set(&mut self, code: u64, text: String) {
        self.max = Some(self.max.map_or(code, |m| m.max(code)));
        self.table.insert(code, text);
    }
}

fn hex_value(h: &[u8]) -> R<u64> {
    if h.len() > 15 {
        return Err(Stop::Defer);
    }
    u64::from_str_radix(std::str::from_utf8(h).map_err(|_| Stop::Defer)?, 16).map_err(|_| Stop::Defer)
}

fn hex_bytes(digits: &[u8]) -> Vec<u8> {
    let mut d: Vec<u8> = digits.to_vec();
    if d.len() % 2 == 1 {
        d.push(b'0');
    }
    d.chunks(2)
        .map(|p| {
            let v = |c: u8| (c as char).to_digit(16).unwrap_or(0) as u8;
            v(p[0]) << 4 | v(p[1])
        })
        .collect()
}

/// `_hex_text`: hex digits -> UTF-16BE text, with Python's "replace" errors.
fn hex_text(h: &[u8]) -> String {
    let raw = hex_bytes(h);
    let units: Vec<u16> = raw.as_chunks::<2>().0.iter().map(|p| u16::from_be_bytes(*p)).collect();
    let mut s: String = char::decode_utf16(units).map(|r| r.unwrap_or('\u{fffd}')).collect();
    if raw.len() % 2 == 1 {
        s.push('\u{fffd}');
    }
    s
}

fn is_hex(b: u8) -> bool {
    b.is_ascii_hexdigit()
}

/// `re.findall(rb"begin(.*?)end", data, re.S)`: the blocks, non-overlapping.
fn blocks<'a>(data: &'a [u8], begin: &[u8], end: &[u8]) -> Vec<&'a [u8]> {
    let mut out = Vec::new();
    let mut from = 0;
    while let Some(b) = find(data, begin, from) {
        let start = b + begin.len();
        match find(data, end, start) {
            Some(e) => {
                out.push(&data[start..e]);
                from = e + end.len();
            }
            None => break,
        }
    }
    out
}

/// `<hex>` at p -> (end, digits); `allow_empty` for `<[0-9A-Fa-f]*>`.
fn hex_tag(data: &[u8], p: usize, allow_empty: bool) -> Option<(usize, &[u8])> {
    if data.get(p) != Some(&b'<') {
        return None;
    }
    let n = run(data, p + 1, is_hex);
    if (n == 0 && !allow_empty) || data.get(p + 1 + n) != Some(&b'>') {
        return None;
    }
    Some((p + 2 + n, &data[p + 1..p + 1 + n]))
}

fn parse_cmap(cmap: &[u8]) -> R<Cmap> {
    let mut table = Cmap::default();
    for block in blocks(cmap, b"beginbfchar", b"endbfchar") {
        // <([0-9A-Fa-f]+)>\s*<([0-9A-Fa-f]*)>
        let mut p = 0;
        while p < block.len() {
            let hit = hex_tag(block, p, false).and_then(|(e1, src)| {
                let q = e1 + run(block, e1, is_space);
                hex_tag(block, q, true).map(|(e2, dst)| (e2, src, dst))
            });
            match hit {
                Some((end, src, dst)) => {
                    table.set(hex_value(src)?, hex_text(dst));
                    p = end;
                }
                None => p += 1,
            }
        }
    }
    for block in blocks(cmap, b"beginbfrange", b"endbfrange") {
        // <([0-9A-Fa-f]+)>\s*<([0-9A-Fa-f]+)>\s*(<[0-9A-Fa-f]+>|\[[^\]]*\])
        let mut p = 0;
        while p < block.len() {
            let hit = hex_tag(block, p, false).and_then(|(e1, lo)| {
                let q = e1 + run(block, e1, is_space);
                hex_tag(block, q, false).and_then(|(e2, hi)| {
                    let r = e2 + run(block, e2, is_space);
                    if let Some((e3, _)) = hex_tag(block, r, false) {
                        Some((e3, lo, hi, &block[r..e3]))
                    } else if block.get(r) == Some(&b'[') {
                        find(block, b"]", r).map(|close| (close + 1, lo, hi, &block[r..close + 1]))
                    } else {
                        None
                    }
                })
            });
            let Some((end, lo, hi, dst)) = hit else {
                p += 1;
                continue;
            };
            let (lo_i, hi_i) = (hex_value(lo)?, hex_value(hi)?);
            if dst.starts_with(b"[") {
                // re.findall(rb"<([0-9A-Fa-f]+)>", dst)
                let mut i = 0u64;
                let mut s = 0;
                while s < dst.len() {
                    match hex_tag(dst, s, false) {
                        Some((e, item)) => {
                            table.set(lo_i.checked_add(i).ok_or(Stop::Defer)?, hex_text(item));
                            i += 1;
                            s = e;
                        }
                        None => s += 1,
                    }
                }
            } else {
                let start = hex_text(&dst[1..dst.len() - 1]);
                let count = if hi_i >= lo_i { (hi_i - lo_i + 1).min(65536) } else { 0 };
                let mut chars: Vec<char> = start.chars().collect();
                let last = chars.pop();
                let prefix: String = chars.into_iter().collect();
                for i in 0..count {
                    let text = match last {
                        None => String::new(),
                        Some(c) => {
                            let code = c as u32 + i as u32;
                            // chr() raises past U+10FFFF; surrogates cannot live in a Rust String.
                            let ch = char::from_u32(code).ok_or(Stop::Defer)?;
                            format!("{prefix}{ch}")
                        }
                    };
                    table.set(lo_i + i, text);
                }
            }
            p = end;
        }
    }
    Ok(table)
}

// ------------------------------------------------------------- page text

/// One token of `TOKEN.finditer(content)`.
fn token_at(c: &[u8], p: usize) -> Option<usize> {
    let b = c[p];
    match b {
        // \((?:\\.|[^\\()])*\)
        b'(' => {
            let mut i = p + 1;
            loop {
                match c.get(i) {
                    None => return None,
                    Some(b'\\') => {
                        if c.get(i + 1).is_some_and(|&n| n != b'\n') {
                            i += 2;
                        } else {
                            return None;
                        }
                    }
                    Some(b'(') => return None,
                    Some(b')') => return Some(i + 1),
                    Some(_) => i += 1,
                }
            }
        }
        // <[0-9A-Fa-f\s]*>
        b'<' => {
            let n = run(c, p + 1, |x| is_hex(x) || is_space(x));
            (c.get(p + 1 + n) == Some(&b'>')).then_some(p + 2 + n)
        }
        b'[' | b']' => Some(p + 1),
        // /[^\s/<>\[\]()]+
        b'/' => {
            let n = run(c, p + 1, |x| name_char(x) && x != b'(' && x != b')');
            (n > 0).then_some(p + 1 + n)
        }
        // [-+]?\d*\.?\d+
        b'-' | b'+' | b'.' | b'0'..=b'9' => {
            let s = if b == b'-' || b == b'+' { p + 1 } else { p };
            let d1 = run(c, s, is_digit);
            if c.get(s + d1) == Some(&b'.') {
                let d2 = run(c, s + d1 + 1, is_digit);
                if d2 > 0 {
                    return Some(s + d1 + 1 + d2);
                }
            }
            (d1 > 0).then_some(s + d1)
        }
        // [A-Za-z'\"*]+
        _ => {
            let n = run(c, p, |x| x.is_ascii_alphabetic() || x == b'\'' || x == b'"' || x == b'*');
            (n > 0).then_some(p + n)
        }
    }
}

fn is_number(tok: &[u8]) -> bool {
    matches!(tok.first(), Some(b'-' | b'+' | b'.' | b'0'..=b'9'))
}

/// `num(token)`: float(token), or 0.0 when Python's float() raises.
fn num(tok: &[u8]) -> f64 {
    if !is_number(tok) {
        return 0.0;
    }
    std::str::from_utf8(tok).ok().and_then(|s| s.parse::<f64>().ok()).unwrap_or(0.0)
}

const CP1252: [u32; 32] = [0x20AC, 0xFFFD, 0x201A, 0x0192, 0x201E, 0x2026, 0x2020, 0x2021, 0x02C6, 0x2030, 0x0160, 0x2039, 0x0152,
                           0xFFFD, 0x017D, 0xFFFD, 0xFFFD, 0x2018, 0x2019, 0x201C, 0x201D, 0x2022, 0x2013, 0x2014, 0x02DC, 0x2122,
                           0x0161, 0x203A, 0x0153, 0xFFFD, 0x017E, 0x0178];

/// `_decode(token, cmap)`
fn decode(token: &[u8], cmap: Option<&Cmap>) -> String {
    let data: Vec<u8> = if token.starts_with(b"<") {
        let digits: Vec<u8> = token[1..token.len() - 1].iter().copied().filter(|&b| !is_space(b)).collect();
        hex_bytes(&digits)
    } else {
        let body: &[u8] = if token.len() >= 2 { &token[1..token.len() - 1] } else { &[] };
        let mut out = Vec::new();
        let mut i = 0;
        while i < body.len() {
            let ch = body[i];
            if ch == b'\\' && i + 1 < body.len() {
                let o = body[i + 1..].iter().take(3).take_while(|b| (b'0'..=b'7').contains(b)).count();
                if o > 0 {
                    let v = body[i + 1..i + 1 + o].iter().fold(0u32, |a, &b| a * 8 + (b - b'0') as u32);
                    out.push((v & 0xff) as u8);
                    i += 1 + o;
                    continue;
                }
                let nxt = body[i + 1];
                out.push(match nxt {
                    b'n' => b'\n',
                    b'r' => b'\r',
                    b't' => b'\t',
                    b'b' => 0x08,
                    b'f' => 0x0c,
                    other => other,
                });
                i += 2;
                continue;
            }
            out.push(ch);
            i += 1;
        }
        out
    };
    match cmap {
        Some(m) if !m.table.is_empty() => {
            let width = if m.max.unwrap_or(0) > 255 { 2 } else { 1 };
            let mut s = String::new();
            let mut i = 0;
            while i + width <= data.len() {
                let code = data[i..i + width].iter().fold(0u64, |a, &b| a << 8 | b as u64);
                if let Some(t) = m.table.get(&code) {
                    s.push_str(t);
                }
                i += width;
            }
            s
        }
        _ => data
            .iter()
            .map(|&b| match b {
                0x80..=0x9f => char::from_u32(CP1252[(b - 0x80) as usize]).unwrap_or('\u{fffd}'),
                other => other as char,
            })
            .collect(),
    }
}

/// Python's `str.isspace()`.
fn py_space(c: char) -> bool {
    c.is_whitespace() || ('\u{1c}'..='\u{1f}').contains(&c)
}

fn page_text(content: &[u8], fonts: &[(Vec<u8>, Cmap)]) -> String {
    let mut out: Vec<String> = Vec::new();
    let mut stack: Vec<&[u8]> = Vec::new();
    let mut cmap: Option<&Cmap> = None;
    let (mut in_array, mut array): (bool, Vec<&[u8]>) = (false, Vec::new());
    let (mut ctm, mut saved): ((f64, f64), Vec<(f64, f64)>) = ((1.0, 0.0), Vec::new());
    let (mut tm_d, mut tm_f) = (1.0f64, 0.0f64);
    let mut last_y: Option<f64> = None;
    const ARRAY: &[u8] = b"[array]";

    fn place(out: &mut Vec<String>, last_y: &mut Option<f64>, y: f64) {
        if let (Some(ly), Some(tail)) = (*last_y, out.last()) {
            if (y - ly).abs() > 2.5 {
                if !tail.ends_with('\n') {
                    out.push("\n".into());
                }
            } else if !(tail.ends_with(' ') || tail.ends_with('\n')) {
                out.push("\u{0}".into());
            }
        }
        *last_y = Some(y);
    }
    fn emit(out: &mut Vec<String>, text: String) {
        if out.last().is_some_and(|t| t == "\u{0}") {
            let first = text.chars().next();
            let glue = first.is_none() || first.is_some_and(|c| " ,.;:)]".contains(c));
            if let Some(last) = out.last_mut() {
                *last = if glue { String::new() } else { " ".into() };
            }
        }
        out.push(text);
    }
    let lookup = |name: &[u8]| -> Option<&Cmap> { fonts.iter().find(|(k, _)| k.as_slice() == name).map(|(_, m)| m) };

    let mut p = 0;
    while p < content.len() {
        let Some(end) = token_at(content, p) else {
            p += 1;
            continue;
        };
        let tok = &content[p..end];
        p = end;
        if tok == b"[" {
            in_array = true;
            array.clear();
        } else if tok == b"]" {
            in_array = false;
            stack.push(ARRAY);
        } else if in_array {
            array.push(tok);
        } else if matches!(tok[0], b'(' | b'<' | b'/') || is_number(tok) {
            stack.push(tok);
        } else {
            let n = stack.len();
            match tok {
                b"q" => saved.push(ctm),
                b"Q" => {
                    if let Some(c) = saved.pop() {
                        ctm = c;
                    }
                }
                b"cm" if n >= 6 => {
                    let (d, f) = (num(stack[n - 3]), num(stack[n - 1]));
                    ctm = (d * ctm.0, f * ctm.0 + ctm.1);
                }
                b"BT" => {
                    tm_d = 1.0;
                    tm_f = 0.0;
                }
                b"Tm" if n >= 6 => {
                    tm_d = num(stack[n - 3]);
                    tm_f = num(stack[n - 1]);
                    place(&mut out, &mut last_y, tm_f * ctm.0 + ctm.1);
                }
                b"Td" | b"TD" if n >= 2 => {
                    if num(stack[n - 1]) != 0.0 {
                        tm_f += num(stack[n - 1]) * tm_d;
                        place(&mut out, &mut last_y, tm_f * ctm.0 + ctm.1);
                    }
                }
                b"T*" => out.push("\n".into()),
                b"Tf" if n >= 2 => cmap = lookup(stack[n - 2].get(1..).unwrap_or(&[])),
                b"Tj" if n >= 1 => emit(&mut out, decode(stack[n - 1], cmap)),
                b"TJ" => {
                    for item in &array {
                        if matches!(item[0], b'(' | b'<') {
                            emit(&mut out, decode(item, cmap));
                        } else if num(item) < -180.0 {
                            out.push(" ".into());
                        }
                    }
                }
                b"'" | b"\"" if n >= 1 => {
                    out.push("\n".into());
                    emit(&mut out, decode(stack[n - 1], cmap));
                }
                _ => {}
            }
            stack.clear();
        }
    }
    // "".join(out).replace("\x00", " ") ; re.sub(r"[ \t]+", " ") ; re.sub(r" ?\n ?", "\n") ; .strip()
    let joined = out.concat().replace('\u{0}', " ");
    let mut collapsed = String::with_capacity(joined.len());
    let mut in_gap = false;
    for ch in joined.chars() {
        if ch == ' ' || ch == '\t' {
            if !in_gap {
                collapsed.push(' ');
            }
            in_gap = true;
        } else {
            collapsed.push(ch);
            in_gap = false;
        }
    }
    let chars: Vec<char> = collapsed.chars().collect();
    let mut lines = String::with_capacity(collapsed.len());
    let mut i = 0;
    while i < chars.len() {
        if chars[i] == ' ' && chars.get(i + 1) == Some(&'\n') {
            lines.push('\n');
            i += 2;
            if chars.get(i) == Some(&' ') {
                i += 1;
            }
        } else if chars[i] == '\n' {
            lines.push('\n');
            i += 1;
            if chars.get(i) == Some(&' ') {
                i += 1;
            }
        } else {
            lines.push(chars[i]);
            i += 1;
        }
    }
    lines.trim_matches(py_space).to_string()
}

fn extract(data: &[u8]) -> R<Vec<String>> {
    let doc = Document::new(data)?;
    let mut pages = Vec::new();
    for p in doc.pages()? {
        let fonts = doc.fonts(p)?;
        pages.push(page_text(&doc.contents(p)?, &fonts));
    }
    if pages.is_empty() {
        return refused("the PDF has no pages");
    }
    Ok(pages)
}

/// `pdftext.extract_pages(data)`
pub fn extract_pages(data: &[u8]) -> Outcome {
    match extract(data) {
        Ok(p) => Outcome::Pages(p),
        Err(Stop::Refused(m)) => Outcome::Refused(m),
        Err(Stop::Defer) => Outcome::Defer,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tokens_like_the_python_regex() {
        let c = b"(a\\)b) <0A 1f> [ ] /F1 -.5 1. 12a Tj T* (x(y)";
        let mut toks = Vec::new();
        let mut p = 0;
        while p < c.len() {
            match token_at(c, p) {
                Some(e) => {
                    toks.push(String::from_utf8_lossy(&c[p..e]).into_owned());
                    p = e;
                }
                None => p += 1,
            }
        }
        assert_eq!(toks, ["(a\\)b)", "<0A 1f>", "[", "]", "/F1", "-.5", "1", "12", "a", "Tj", "T*", "x", "(y)"]);
    }

    #[test]
    fn simple_page() {
        let pdf = b"%PDF-1.4\n1 0 obj<</Type/Catalog/Pages 2 0 R>>endobj\n2 0 obj<</Type/Pages/Kids[3 0 R]>>endobj\n\
3 0 obj<</Type/Page/Contents 4 0 R>>endobj\n4 0 obj<</Length 30>>stream\nBT 10 700 Td (Hello) Tj (World) Tj ET\nendstream endobj\n";
        assert_eq!(extract_pages(pdf), Outcome::Pages(vec!["HelloWorld".into()]));
        assert_eq!(extract_pages(b"hello"), Outcome::Refused("not a PDF file".into()));
    }
}
