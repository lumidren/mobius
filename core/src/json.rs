//! JSON reading and writing that matches Python's `json` module.
//!
//! The reader accepts exactly what `json.loads` accepts (including `NaN`,
//! `Infinity` and duplicate keys, where the last value wins but the first
//! position is kept) and keeps every value's source text, so a value can be
//! passed back to Python verbatim and decode to the very same object.
//! Anything it is unsure about is an error, and the caller falls back to
//! Python.

const MAX_DEPTH: usize = 200;

#[derive(Debug, Clone)]
pub enum Json<'a> {
    Null,
    Bool(bool),
    /// Source text and whether it is an integer literal.
    Num(&'a str, bool),
    /// Source text including quotes, and the decoded value if it is ASCII.
    Str(&'a str, Option<String>),
    Arr(&'a str, Vec<Json<'a>>),
    /// Source text, and entries with the decoded key (None if non-ASCII).
    Obj(&'a str, Vec<(Option<String>, Json<'a>)>),
}

impl<'a> Json<'a> {
    /// The value's source text, which Python decodes to the same object.
    pub fn raw(&self) -> String {
        match self {
            Json::Null => "null".into(),
            Json::Bool(b) => if *b { "true" } else { "false" }.into(),
            Json::Num(s, _) | Json::Str(s, _) | Json::Arr(s, _) | Json::Obj(s, _) => (*s).to_string(),
        }
    }

    /// Python `dict.get`: the LAST entry with this key.
    pub fn get(&self, key: &str) -> Option<&Json<'a>> {
        match self {
            Json::Obj(_, entries) => entries.iter().rev().find(|(k, _)| k.as_deref() == Some(key)).map(|(_, v)| v),
            _ => None,
        }
    }

    pub fn is_obj(&self) -> bool {
        matches!(self, Json::Obj(..))
    }

    /// Python truthiness of the decoded value.
    pub fn truthy(&self) -> bool {
        match self {
            Json::Null => false,
            Json::Bool(b) => *b,
            Json::Num(s, _) => match *s {
                "NaN" | "Infinity" | "-Infinity" => true,
                text => text.parse::<f64>().map(|v| v != 0.0).unwrap_or(true),
            },
            Json::Str(s, _) => s.len() > 2,
            Json::Arr(_, items) => !items.is_empty(),
            Json::Obj(_, entries) => !entries.is_empty(),
        }
    }
}

/// "Python would reject this, or we are not sure": the caller defers.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Invalid;

pub struct Reader<'a> {
    src: &'a str,
    b: &'a [u8],
    pos: usize,
}

fn is_ws(b: u8) -> bool {
    matches!(b, b' ' | b'\t' | b'\n' | b'\r')
}

impl<'a> Reader<'a> {
    /// `json.loads(text)`; Err means "not sure / invalid", never a guess.
    pub fn parse(text: &'a str) -> Result<Json<'a>, Invalid> {
        let mut r = Reader { src: text, b: text.as_bytes(), pos: 0 };
        r.ws();
        let v = r.value(0)?;
        r.ws();
        if r.pos != r.b.len() {
            return Err(Invalid);
        }
        Ok(v)
    }

    fn ws(&mut self) {
        while self.pos < self.b.len() && is_ws(self.b[self.pos]) {
            self.pos += 1;
        }
    }

    fn eat(&mut self, lit: &str) -> bool {
        if self.src[self.pos..].starts_with(lit) {
            self.pos += lit.len();
            true
        } else {
            false
        }
    }

    fn value(&mut self, depth: usize) -> Result<Json<'a>, Invalid> {
        if depth > MAX_DEPTH {
            return Err(Invalid);
        }
        let c = *self.b.get(self.pos).ok_or(Invalid)?;
        match c {
            b'{' => self.object(depth),
            b'[' => self.array(depth),
            b'"' => self.string(),
            b'n' if self.eat("null") => Ok(Json::Null),
            b't' if self.eat("true") => Ok(Json::Bool(true)),
            b'f' if self.eat("false") => Ok(Json::Bool(false)),
            b'N' if self.eat("NaN") => Ok(Json::Num(&self.src[self.pos - 3..self.pos], false)),
            b'I' if self.eat("Infinity") => Ok(Json::Num(&self.src[self.pos - 8..self.pos], false)),
            b'-' if self.src[self.pos..].starts_with("-Infinity") => {
                self.pos += 9;
                Ok(Json::Num(&self.src[self.pos - 9..self.pos], false))
            }
            b'-' | b'0'..=b'9' => self.number(),
            _ => Err(Invalid),
        }
    }

    fn digits(&mut self) -> usize {
        let start = self.pos;
        while self.pos < self.b.len() && self.b[self.pos].is_ascii_digit() {
            self.pos += 1;
        }
        self.pos - start
    }

    /// `-?(0|[1-9][0-9]*)(\.[0-9]+)?([eE][-+]?[0-9]+)?`, with Python's
    /// fallbacks: an optional part that does not complete is simply not
    /// taken (and the leftover text then fails as "extra data").
    fn number(&mut self) -> Result<Json<'a>, Invalid> {
        let start = self.pos;
        if self.b[self.pos] == b'-' {
            self.pos += 1;
        }
        match self.b.get(self.pos) {
            Some(b'0') => self.pos += 1,
            Some(b'1'..=b'9') => {
                self.digits();
            }
            _ => return Err(Invalid),
        }
        let mut is_int = true;
        if self.b.get(self.pos) == Some(&b'.') && self.b.get(self.pos + 1).is_some_and(u8::is_ascii_digit) {
            self.pos += 1;
            self.digits();
            is_int = false;
        }
        if matches!(self.b.get(self.pos), Some(b'e') | Some(b'E')) {
            let save = self.pos;
            self.pos += 1;
            if matches!(self.b.get(self.pos), Some(b'+') | Some(b'-')) {
                self.pos += 1;
            }
            if self.digits() == 0 {
                self.pos = save;
            } else {
                is_int = false;
            }
        }
        let text = &self.src[start..self.pos];
        if text.len() > 4000 {
            return Err(Invalid); // Python's int digit limit lives around here; not worth matching.
        }
        Ok(Json::Num(text, is_int))
    }

    fn hex4(&mut self) -> Result<u32, Invalid> {
        let mut v = 0u32;
        for _ in 0..4 {
            let h = *self.b.get(self.pos).ok_or(Invalid)?;
            v = v * 16 + (h as char).to_digit(16).ok_or(Invalid)?;
            self.pos += 1;
        }
        Ok(v)
    }

    fn string(&mut self) -> Result<Json<'a>, Invalid> {
        let start = self.pos;
        self.pos += 1;
        let mut out = String::new();
        let mut ascii = true;
        loop {
            let c = *self.b.get(self.pos).ok_or(Invalid)?;
            self.pos += 1;
            match c {
                b'"' => break,
                b'\\' => {
                    let e = *self.b.get(self.pos).ok_or(Invalid)?;
                    self.pos += 1;
                    match e {
                        b'"' => out.push('"'),
                        b'\\' => out.push('\\'),
                        b'/' => out.push('/'),
                        b'b' => out.push('\u{8}'),
                        b'f' => out.push('\u{c}'),
                        b'n' => out.push('\n'),
                        b'r' => out.push('\r'),
                        b't' => out.push('\t'),
                        b'u' => {
                            let v = self.hex4()?;
                            if v < 0x80 {
                                out.push(v as u8 as char);
                            } else {
                                ascii = false; // surrogates included: kept verbatim, never inspected
                            }
                        }
                        _ => return Err(Invalid),
                    }
                }
                0x00..=0x1f => return Err(Invalid),
                c if c >= 0x80 => {
                    ascii = false;
                }
                c => out.push(c as char),
            }
        }
        Ok(Json::Str(&self.src[start..self.pos], if ascii { Some(out) } else { None }))
    }

    fn array(&mut self, depth: usize) -> Result<Json<'a>, Invalid> {
        let start = self.pos;
        self.pos += 1;
        let mut items = Vec::new();
        self.ws();
        if self.b.get(self.pos) == Some(&b']') {
            self.pos += 1;
            return Ok(Json::Arr(&self.src[start..self.pos], items));
        }
        loop {
            self.ws();
            items.push(self.value(depth + 1)?);
            self.ws();
            match self.b.get(self.pos) {
                Some(b',') => self.pos += 1,
                Some(b']') => {
                    self.pos += 1;
                    return Ok(Json::Arr(&self.src[start..self.pos], items));
                }
                _ => return Err(Invalid),
            }
        }
    }

    fn object(&mut self, depth: usize) -> Result<Json<'a>, Invalid> {
        let start = self.pos;
        self.pos += 1;
        let mut entries: Vec<(Option<String>, Json<'a>)> = Vec::new();
        self.ws();
        if self.b.get(self.pos) == Some(&b'}') {
            self.pos += 1;
            return Ok(Json::Obj(&self.src[start..self.pos], entries));
        }
        loop {
            self.ws();
            if self.b.get(self.pos) != Some(&b'"') {
                return Err(Invalid);
            }
            let key = match self.string()? {
                Json::Str(_, dec) => dec,
                _ => return Err(Invalid),
            };
            self.ws();
            if self.b.get(self.pos) != Some(&b':') {
                return Err(Invalid);
            }
            self.pos += 1;
            self.ws();
            let v = self.value(depth + 1)?;
            entries.push((key, v));
            self.ws();
            match self.b.get(self.pos) {
                Some(b',') => self.pos += 1,
                Some(b'}') => {
                    self.pos += 1;
                    return Ok(Json::Obj(&self.src[start..self.pos], entries));
                }
                _ => return Err(Invalid),
            }
        }
    }
}

// --------------------------------------------------------------- writing

/// An output value. `Raw` is JSON text copied from the input.
#[derive(Debug, Clone, PartialEq, Default)]
pub enum Out {
    #[default]
    Null,
    Bool(bool),
    Str(String),
    /// A normalised decimal integer.
    Int(String),
    Raw(String),
    Obj(Vec<(String, Out)>),
}

impl Out {
    pub fn s(v: &str) -> Out {
        Out::Str(v.to_string())
    }
    pub fn opt(v: Option<&str>) -> Out {
        v.map(Out::s).unwrap_or(Out::Null)
    }
    pub fn int(v: i64) -> Out {
        Out::Int(v.to_string())
    }
}

pub fn write_str(out: &mut String, s: &str) {
    out.push('"');
    for ch in s.chars() {
        match ch {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            c if (c as u32) < 0x20 => out.push_str(&format!("\\u{:04x}", c as u32)),
            c if (c as u32) > 0xffff => {
                // JSON has no escape for astral characters: write the UTF-16 surrogate pair.
                let v = c as u32 - 0x10000;
                out.push_str(&format!("\\u{:04x}\\u{:04x}", 0xd800 + (v >> 10), 0xdc00 + (v & 0x3ff)));
            }
            c if (c as u32) >= 0x7f => out.push_str(&format!("\\u{:04x}", c as u32)),
            c => out.push(c),
        }
    }
    out.push('"');
}

pub fn write(out: &mut String, v: &Out) {
    match v {
        Out::Null => out.push_str("null"),
        Out::Bool(b) => out.push_str(if *b { "true" } else { "false" }),
        Out::Str(s) => write_str(out, s),
        Out::Int(s) | Out::Raw(s) => out.push_str(s),
        Out::Obj(entries) => {
            out.push('{');
            for (i, (k, v)) in entries.iter().enumerate() {
                if i > 0 {
                    out.push(',');
                }
                write_str(out, k);
                out.push(':');
                write(out, v);
            }
            out.push('}');
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn python_compatible_reading() {
        assert!(Reader::parse(r#"{"a": [1, 2.5, -0, NaN, -Infinity], "b": "x\u0041"}"#).is_ok());
        assert!(Reader::parse("01").is_err());
        assert!(Reader::parse("1.").is_err());
        assert!(Reader::parse("[1,]").is_err());
        assert!(Reader::parse("\"a\tb\"").is_err());
        let v = Reader::parse(r#"{"k": 1, "k": 2}"#).unwrap();
        assert_eq!(v.get("k").unwrap().raw(), "2");
        if let Json::Str(_, dec) = Reader::parse(r#""\u00e9""#).unwrap() {
            assert!(dec.is_none());
        }
    }

    #[test]
    fn truthiness() {
        for (t, want) in [("0", false), ("0.0", false), ("1e-400", false), ("\"\"", false), ("[]", false), ("{}", false),
                          ("NaN", true), ("\"0\"", true), ("[0]", true), ("-0", false)] {
            assert_eq!(Reader::parse(t).unwrap().truthy(), want, "{t}");
        }
    }
}
