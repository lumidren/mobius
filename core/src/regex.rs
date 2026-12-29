//! A small regular-expression engine with Python `re` semantics, built for
//! hostile input.
//!
//! Python's `re` is a backtracking engine: a crafted pattern/input pair can
//! make it run for exponential time (ReDoS). This engine compiles the same
//! pattern syntax to a Pike VM (Thompson NFA with thread priorities), so a
//! search is linear in the length of the input whatever the pattern, while
//! still reporting the same leftmost-first match and the same capture groups
//! as a backtracking engine.
//!
//! Scope, chosen so the results are provably the same as Python's:
//!   * the subject must be ASCII. Callers check this first and hand anything
//!     else back to Python, so Unicode case folding and Unicode `\w`/`\d`
//!     never come into play;
//!   * the pattern must be ASCII and use only the syntax below. Anything else
//!     is a compile error, and the caller falls back to Python.
//!
//! Supported: literals, `.`, `^`, `$`, `\A`, `\Z`, `\b`, `\B`, classes with
//! ranges and negation, `\d \D \w \W \s \S`, groups `( )` and `(?: )`,
//! alternation, `* + ? {n} {n,} {,m} {n,m}` and their lazy forms, and
//! case-insensitive matching (`re.I`).

use std::fmt;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Error(pub String);

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "regex: {}", self.0)
    }
}

fn err<T>(msg: &str) -> Result<T, Error> {
    Err(Error(msg.to_string()))
}

/// Upper bound on compiled program size, so `x{1000}{1000}`-style patterns
/// cannot exhaust memory. Larger patterns are refused (and fall back).
const MAX_PROGRAM: usize = 20_000;
const MAX_REPEAT: u32 = 1_000;

// ------------------------------------------------------------------ sets

/// A set of ASCII bytes, one bit per byte value 0..128.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub struct Set(u128);

impl Set {
    fn add(&mut self, b: u8) {
        if b < 128 {
            self.0 |= 1u128 << b;
        }
    }
    fn add_range(&mut self, lo: u8, hi: u8) {
        for b in lo..=hi {
            self.add(b);
        }
    }
    fn union(&mut self, other: Set) {
        self.0 |= other.0;
    }
    fn negate(self) -> Set {
        Set(!self.0)
    }
    pub fn contains(self, b: u8) -> bool {
        b < 128 && (self.0 >> b) & 1 == 1
    }
    fn fold_case(self) -> Set {
        let mut out = self;
        for b in b'a'..=b'z' {
            if self.contains(b) || self.contains(b - 32) {
                out.add(b);
                out.add(b - 32);
            }
        }
        out
    }
    fn single(b: u8) -> Set {
        let mut s = Set::default();
        s.add(b);
        s
    }
}

pub fn is_word(b: u8) -> bool {
    b.is_ascii_alphanumeric() || b == b'_'
}

fn digit_set() -> Set {
    let mut s = Set::default();
    s.add_range(b'0', b'9');
    s
}

fn word_set() -> Set {
    let mut s = Set::default();
    s.add_range(b'0', b'9');
    s.add_range(b'a', b'z');
    s.add_range(b'A', b'Z');
    s.add(b'_');
    s
}

/// Python's `\s` on str patterns is Unicode whitespace. Restricted to ASCII
/// that is tab, LF, VT, FF, CR, the four separators 0x1c..0x1f, and space.
fn space_set() -> Set {
    let mut s = Set::default();
    s.add_range(0x09, 0x0d);
    s.add_range(0x1c, 0x1f);
    s.add(b' ');
    s
}

// ------------------------------------------------------------------- AST

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Look {
    Start,
    End,
    EndAbsolute,
    WordBoundary,
    NotWordBoundary,
}

#[derive(Clone, Debug)]
enum Node {
    Empty,
    Set(Set),
    Look(Look),
    Cat(Vec<Node>),
    Alt(Vec<Node>),
    Group(Option<usize>, Box<Node>),
    Repeat { node: Box<Node>, min: u32, max: Option<u32>, greedy: bool },
}

struct Parser<'a> {
    src: &'a [u8],
    pos: usize,
    icase: bool,
    groups: usize,
}

impl<'a> Parser<'a> {
    fn peek(&self) -> Option<u8> {
        self.src.get(self.pos).copied()
    }
    fn peek_at(&self, off: usize) -> Option<u8> {
        self.src.get(self.pos + off).copied()
    }
    fn bump(&mut self) -> Option<u8> {
        let b = self.peek()?;
        self.pos += 1;
        Some(b)
    }

    fn literal(&self, b: u8) -> Node {
        let s = Set::single(b);
        Node::Set(if self.icase { s.fold_case() } else { s })
    }

    fn parse_alt(&mut self, depth: usize) -> Result<Node, Error> {
        if depth > 64 {
            return err("nesting too deep");
        }
        let mut branches = vec![self.parse_concat(depth)?];
        while self.peek() == Some(b'|') {
            self.pos += 1;
            branches.push(self.parse_concat(depth)?);
        }
        Ok(if branches.len() == 1 { branches.pop().unwrap_or(Node::Empty) } else { Node::Alt(branches) })
    }

    fn parse_concat(&mut self, depth: usize) -> Result<Node, Error> {
        let mut items = Vec::new();
        while let Some(b) = self.peek() {
            if b == b'|' || b == b')' {
                break;
            }
            let atom = self.parse_atom(depth)?;
            let atom = self.parse_quantifiers(atom)?;
            items.push(atom);
        }
        Ok(match items.len() {
            0 => Node::Empty,
            1 => items.pop().unwrap_or(Node::Empty),
            _ => Node::Cat(items),
        })
    }

    /// Mirrors sre_parse: returns Some((min, max)) when the text at `pos`
    /// is a valid `{...}` repeat, and leaves `pos` untouched otherwise.
    fn try_brace(&mut self) -> Result<Option<(u32, Option<u32>)>, Error> {
        if self.peek() != Some(b'{') || self.peek_at(1) == Some(b'}') {
            return Ok(None);
        }
        let here = self.pos;
        self.pos += 1;
        let mut lo = String::new();
        while let Some(d) = self.peek().filter(u8::is_ascii_digit) {
            lo.push(d as char);
            self.pos += 1;
        }
        let hi = if self.peek() == Some(b',') {
            self.pos += 1;
            let mut h = String::new();
            while let Some(d) = self.peek().filter(u8::is_ascii_digit) {
                h.push(d as char);
                self.pos += 1;
            }
            h
        } else {
            lo.clone()
        };
        if self.peek() != Some(b'}') {
            self.pos = here;
            return Ok(None);
        }
        self.pos += 1;
        let parse = |s: &str| -> Result<u32, Error> {
            match s.parse::<u64>() {
                Ok(n) if n <= MAX_REPEAT as u64 => Ok(n as u32),
                _ => err("repeat count too large"),
            }
        };
        let min = if lo.is_empty() { 0 } else { parse(&lo)? };
        let max = if hi.is_empty() { None } else { Some(parse(&hi)?) };
        if let Some(m) = max {
            if m < min {
                return err("min repeat greater than max repeat");
            }
        }
        Ok(Some((min, max)))
    }

    fn parse_quantifiers(&mut self, atom: Node) -> Result<Node, Error> {
        let (min, max) = match self.peek() {
            Some(b'*') => {
                self.pos += 1;
                (0, None)
            }
            Some(b'+') => {
                self.pos += 1;
                (1, None)
            }
            Some(b'?') => {
                self.pos += 1;
                (0, Some(1))
            }
            Some(b'{') => match self.try_brace()? {
                Some(q) => q,
                None => return Ok(atom),
            },
            _ => return Ok(atom),
        };
        if matches!(atom, Node::Look(_) | Node::Empty) {
            return err("nothing to repeat");
        }
        let mut greedy = true;
        match self.peek() {
            Some(b'?') => {
                self.pos += 1;
                greedy = false;
            }
            Some(b'+') => return err("possessive quantifiers are not supported"),
            _ => {}
        }
        // A second quantifier is "multiple repeat" in Python.
        match self.peek() {
            Some(b'*') | Some(b'+') | Some(b'?') => return err("multiple repeat"),
            Some(b'{') => {
                let save = self.pos;
                if self.try_brace()?.is_some() {
                    return err("multiple repeat");
                }
                self.pos = save;
            }
            _ => {}
        }
        Ok(Node::Repeat { node: Box::new(atom), min, max, greedy })
    }

    fn parse_atom(&mut self, depth: usize) -> Result<Node, Error> {
        let b = match self.bump() {
            Some(b) => b,
            None => return err("unexpected end of pattern"),
        };
        match b {
            b'(' => {
                let index = if self.peek() == Some(b'?') {
                    if self.peek_at(1) == Some(b':') {
                        self.pos += 2;
                        None
                    } else {
                        return err("unsupported group syntax");
                    }
                } else {
                    self.groups += 1;
                    Some(self.groups)
                };
                let inner = self.parse_alt(depth + 1)?;
                if self.bump() != Some(b')') {
                    return err("missing )");
                }
                Ok(Node::Group(index, Box::new(inner)))
            }
            b')' => err("unbalanced parenthesis"),
            b'[' => self.parse_class(),
            b'.' => Ok(Node::Set(Set::single(b'\n').negate())),
            b'^' => Ok(Node::Look(Look::Start)),
            b'$' => Ok(Node::Look(Look::End)),
            b'*' | b'+' | b'?' => err("nothing to repeat"),
            b'{' => {
                self.pos -= 1;
                if self.try_brace()?.is_some() {
                    return err("nothing to repeat");
                }
                self.pos += 1;
                Ok(self.literal(b'{'))
            }
            b'\\' => self.parse_escape(),
            b if b < 128 => Ok(self.literal(b)),
            _ => err("non-ASCII pattern"),
        }
    }

    fn escape_char(&mut self, c: u8, in_class: bool) -> Result<Result<u8, Set>, Error> {
        Ok(match c {
            b'd' => Err(digit_set()),
            b'D' => Err(digit_set().negate()),
            b'w' => Err(word_set()),
            b'W' => Err(word_set().negate()),
            b's' => Err(space_set()),
            b'S' => Err(space_set().negate()),
            b'n' => Ok(b'\n'),
            b't' => Ok(b'\t'),
            b'r' => Ok(b'\r'),
            b'f' => Ok(0x0c),
            b'v' => Ok(0x0b),
            b'a' => Ok(0x07),
            b'b' if in_class => Ok(0x08),
            b'x' => {
                let h = [self.bump(), self.bump()];
                match h {
                    [Some(a), Some(b)] if a.is_ascii_hexdigit() && b.is_ascii_hexdigit() => {
                        let v = u8::from_str_radix(std::str::from_utf8(&[a, b]).unwrap_or("zz"), 16)
                            .map_err(|_| Error("bad \\x".into()))?;
                        if v >= 128 {
                            return err("non-ASCII escape");
                        }
                        Ok(v)
                    }
                    _ => return err("bad \\x escape"),
                }
            }
            b'u' => {
                let mut v: u32 = 0;
                for _ in 0..4 {
                    match self.bump() {
                        Some(h) if h.is_ascii_hexdigit() => v = v * 16 + (h as char).to_digit(16).unwrap_or(0),
                        _ => return err("bad \\u escape"),
                    }
                }
                if v >= 128 {
                    return err("non-ASCII escape");
                }
                Ok(v as u8)
            }
            c if c.is_ascii_alphanumeric() => return err("unsupported escape"),
            c if c < 128 => Ok(c),
            _ => return err("non-ASCII pattern"),
        })
    }

    fn parse_escape(&mut self) -> Result<Node, Error> {
        let c = match self.bump() {
            Some(c) => c,
            None => return err("trailing backslash"),
        };
        match c {
            b'b' => return Ok(Node::Look(Look::WordBoundary)),
            b'B' => return Ok(Node::Look(Look::NotWordBoundary)),
            b'A' => return Ok(Node::Look(Look::Start)),
            b'Z' => return Ok(Node::Look(Look::EndAbsolute)),
            _ => {}
        }
        Ok(match self.escape_char(c, false)? {
            Ok(b) => self.literal(b),
            Err(set) => Node::Set(set),
        })
    }

    fn parse_class(&mut self) -> Result<Node, Error> {
        let mut set = Set::default();
        let negate = if self.peek() == Some(b'^') {
            self.pos += 1;
            true
        } else {
            false
        };
        let mut first = true;
        loop {
            let b = match self.bump() {
                Some(b) => b,
                None => return err("unterminated character set"),
            };
            if b == b']' && !first {
                break;
            }
            first = false;
            let lo = if b == b'\\' {
                let c = match self.bump() {
                    Some(c) => c,
                    None => return err("trailing backslash"),
                };
                match self.escape_char(c, true)? {
                    Ok(v) => v,
                    Err(cat) => {
                        if self.peek() == Some(b'-') && self.peek_at(1).is_some_and(|n| n != b']') {
                            return err("bad character range");
                        }
                        set.union(cat);
                        continue;
                    }
                }
            } else if b < 128 {
                b
            } else {
                return err("non-ASCII pattern");
            };
            if self.peek() == Some(b'-') && self.peek_at(1).is_some_and(|n| n != b']') {
                self.pos += 1;
                let hb = self.bump().unwrap_or(0);
                let hi = if hb == b'\\' {
                    let c = match self.bump() {
                        Some(c) => c,
                        None => return err("trailing backslash"),
                    };
                    match self.escape_char(c, true)? {
                        Ok(v) => v,
                        Err(_) => return err("bad character range"),
                    }
                } else if hb < 128 {
                    hb
                } else {
                    return err("non-ASCII pattern");
                };
                if hi < lo {
                    return err("bad character range");
                }
                set.add_range(lo, hi);
            } else {
                set.add(lo);
            }
        }
        if self.icase {
            set = set.fold_case();
        }
        Ok(Node::Set(if negate { set.negate() } else { set }))
    }
}

// --------------------------------------------------------------- program

#[derive(Clone, Copy, Debug)]
enum Inst {
    Byte(Set),
    Split(usize, usize),
    Jmp(usize),
    Save(usize),
    Assert(Look),
    Match,
}

struct Compiler {
    prog: Vec<Inst>,
}

impl Compiler {
    fn push(&mut self, i: Inst) -> Result<usize, Error> {
        if self.prog.len() >= MAX_PROGRAM {
            return err("pattern too large");
        }
        self.prog.push(i);
        Ok(self.prog.len() - 1)
    }

    fn patch(&mut self, at: usize, target: usize, second: bool) {
        if let Some(Inst::Split(a, b)) = self.prog.get_mut(at) {
            if second {
                *b = target;
            } else {
                *a = target;
            }
        } else if let Some(Inst::Jmp(t)) = self.prog.get_mut(at) {
            *t = target;
        }
    }

    fn emit(&mut self, node: &Node) -> Result<(), Error> {
        match node {
            Node::Empty => {}
            Node::Set(s) => {
                self.push(Inst::Byte(*s))?;
            }
            Node::Look(l) => {
                self.push(Inst::Assert(*l))?;
            }
            Node::Cat(items) => {
                for n in items {
                    self.emit(n)?;
                }
            }
            Node::Alt(branches) => {
                let mut jumps = Vec::new();
                for (i, br) in branches.iter().enumerate() {
                    if i + 1 < branches.len() {
                        let split = self.push(Inst::Split(0, 0))?;
                        self.patch(split, split + 1, false);
                        self.emit(br)?;
                        jumps.push(self.push(Inst::Jmp(0))?);
                        let next = self.prog.len();
                        self.patch(split, next, true);
                    } else {
                        self.emit(br)?;
                    }
                }
                let end = self.prog.len();
                for j in jumps {
                    self.patch(j, end, false);
                }
            }
            Node::Group(index, inner) => match index {
                Some(i) => {
                    self.push(Inst::Save(2 * i))?;
                    self.emit(inner)?;
                    self.push(Inst::Save(2 * i + 1))?;
                }
                None => self.emit(inner)?,
            },
            Node::Repeat { node, min, max, greedy } => {
                for _ in 0..*min {
                    self.emit(node)?;
                }
                match max {
                    None => {
                        let split = self.push(Inst::Split(0, 0))?;
                        self.emit(node)?;
                        self.push(Inst::Jmp(split))?;
                        let out = self.prog.len();
                        if *greedy {
                            self.prog[split] = Inst::Split(split + 1, out);
                        } else {
                            self.prog[split] = Inst::Split(out, split + 1);
                        }
                    }
                    Some(m) => {
                        let mut splits = Vec::new();
                        for _ in *min..*m {
                            splits.push(self.push(Inst::Split(0, 0))?);
                            self.emit(node)?;
                        }
                        let out = self.prog.len();
                        for s in splits {
                            self.prog[s] = if *greedy { Inst::Split(s + 1, out) } else { Inst::Split(out, s + 1) };
                        }
                    }
                }
            }
        }
        Ok(())
    }
}

// --------------------------------------------------------------- regex

#[derive(Debug, Clone)]
pub struct Regex {
    prog: Vec<Inst>,
    slots: usize,
    /// Bytes a match can start with (None: could start anywhere / empty).
    first: Option<Set>,
    /// The pattern begins with `^`/`\A`: it can only match at offset 0.
    anchored_start: bool,
    /// A byte string every match contains (case-sensitive patterns only).
    required: Option<Vec<u8>>,
}

/// Above this many (instruction, position) states the memo table would be
/// too large, and the search runs on the Pike VM instead (also linear).
const MAX_BACKTRACK_STATES: usize = 2_000_000;

struct Scratch {
    visited: Vec<u32>,
    generation: u32,
    stack: Vec<Job>,
}

enum Job {
    Explore(usize, usize),
    Restore(usize, Option<usize>),
}

thread_local! {
    static SCRATCH: std::cell::RefCell<Scratch> =
        const { std::cell::RefCell::new(Scratch { visited: Vec::new(), generation: 0, stack: Vec::new() }) };
}

/// The longest run of single, case-sensitive bytes in the top-level
/// sequence: a match must contain it, so a line without it is skipped with
/// one substring search.
fn required_literal(node: &Node, icase: bool) -> Option<Vec<u8>> {
    if icase {
        return None;
    }
    let items: &[Node] = match node {
        Node::Cat(items) => items,
        _ => return None,
    };
    let (mut best, mut cur): (Vec<u8>, Vec<u8>) = (Vec::new(), Vec::new());
    for item in items {
        let single = match item {
            Node::Set(s) if s.0.count_ones() == 1 => Some(s.0.trailing_zeros() as u8),
            _ => None,
        };
        match single {
            Some(b) => cur.push(b),
            None => {
                if cur.len() > best.len() {
                    best = std::mem::take(&mut cur);
                }
                cur.clear();
            }
        }
    }
    if cur.len() > best.len() {
        best = cur;
    }
    (best.len() >= 2).then_some(best)
}

fn contains(hay: &[u8], needle: &[u8]) -> bool {
    if needle.len() > hay.len() {
        return false;
    }
    let first = needle[0];
    let mut i = 0;
    while i + needle.len() <= hay.len() {
        match hay[i..hay.len() - needle.len() + 1].iter().position(|&b| b == first) {
            None => return false,
            Some(off) => {
                i += off;
                if &hay[i..i + needle.len()] == needle {
                    return true;
                }
                i += 1;
            }
        }
    }
    false
}

/// Capture positions of one match: `get(i)` is group `i` (0 = whole match).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Captures {
    slots: Vec<Option<usize>>,
}

impl Captures {
    pub fn span(&self, i: usize) -> Option<(usize, usize)> {
        match (self.slots.get(2 * i).copied().flatten(), self.slots.get(2 * i + 1).copied().flatten()) {
            (Some(a), Some(b)) => Some((a, b)),
            _ => None,
        }
    }
    pub fn get<'t>(&self, text: &'t str, i: usize) -> Option<&'t str> {
        self.span(i).and_then(|(a, b)| text.get(a..b))
    }
}

struct Threads {
    dense: Vec<usize>,
    sparse: Vec<usize>,
    caps: Vec<Option<usize>>,
    slots: usize,
}

impl Threads {
    fn new(n: usize, slots: usize) -> Threads {
        Threads { dense: Vec::with_capacity(n), sparse: vec![usize::MAX; n], caps: vec![None; n * slots], slots }
    }
    fn contains(&self, pc: usize) -> bool {
        let i = self.sparse[pc];
        i < self.dense.len() && self.dense[i] == pc
    }
    fn insert(&mut self, pc: usize) {
        self.sparse[pc] = self.dense.len();
        self.dense.push(pc);
    }
    fn clear(&mut self) {
        self.dense.clear();
    }
}

enum Frame {
    Explore(usize),
    Restore(usize, Option<usize>),
}

impl Regex {
    pub fn new(pattern: &str) -> Result<Regex, Error> {
        Regex::with_flags(pattern, false)
    }

    pub fn new_icase(pattern: &str) -> Result<Regex, Error> {
        Regex::with_flags(pattern, true)
    }

    pub fn with_flags(pattern: &str, icase: bool) -> Result<Regex, Error> {
        if !pattern.is_ascii() {
            return err("non-ASCII pattern");
        }
        let mut p = Parser { src: pattern.as_bytes(), pos: 0, icase, groups: 0 };
        let ast = p.parse_alt(0)?;
        if p.pos != p.src.len() {
            return err("unbalanced parenthesis");
        }
        let mut c = Compiler { prog: Vec::new() };
        c.push(Inst::Save(0))?;
        c.emit(&ast)?;
        c.push(Inst::Save(1))?;
        c.push(Inst::Match)?;
        let required = required_literal(&ast, icase);
        let mut re = Regex { prog: c.prog, slots: 2 * (p.groups + 1), first: None, anchored_start: false, required };
        re.anchored_start = matches!(re.prog.get(1), Some(Inst::Assert(Look::Start)));
        re.first = re.first_bytes();
        Ok(re)
    }

    /// Union of the byte sets reachable from the start without consuming
    /// input; None if an assertion or the end is reachable first.
    fn first_bytes(&self) -> Option<Set> {
        let mut seen = vec![false; self.prog.len()];
        let mut stack = vec![0usize];
        let mut set = Set::default();
        while let Some(pc) = stack.pop() {
            if std::mem::replace(&mut seen[pc], true) {
                continue;
            }
            match self.prog[pc] {
                Inst::Byte(s) => set.union(s),
                Inst::Split(a, b) => {
                    stack.push(a);
                    stack.push(b);
                }
                Inst::Jmp(t) => stack.push(t),
                Inst::Save(_) => stack.push(pc + 1),
                Inst::Assert(_) | Inst::Match => return None,
            }
        }
        Some(set)
    }

    /// Memoised backtracking from one start position. Visits each
    /// (instruction, position) state at most once per search, so the total
    /// work is bounded by program size x input length, and the first match
    /// found is exactly the one a backtracking engine like Python's reports.
    fn backtrack(&self, text: &[u8], start: usize, caps: &mut [Option<usize>], s: &mut Scratch) -> bool {
        let n = text.len();
        let width = n + 1;
        s.stack.clear();
        s.stack.push(Job::Explore(0, start));
        while let Some(job) = s.stack.pop() {
            let (mut pc, mut pos) = match job {
                Job::Restore(slot, old) => {
                    caps[slot] = old;
                    continue;
                }
                Job::Explore(pc, pos) => (pc, pos),
            };
            loop {
                let idx = pc * width + pos;
                if s.visited[idx] == s.generation {
                    break;
                }
                s.visited[idx] = s.generation;
                match self.prog[pc] {
                    Inst::Byte(set) => {
                        if pos < n && set.contains(text[pos]) {
                            pc += 1;
                            pos += 1;
                        } else {
                            break;
                        }
                    }
                    Inst::Split(a, b) => {
                        s.stack.push(Job::Explore(b, pos));
                        pc = a;
                    }
                    Inst::Jmp(t) => pc = t,
                    Inst::Save(slot) => {
                        s.stack.push(Job::Restore(slot, caps[slot]));
                        caps[slot] = Some(pos);
                        pc += 1;
                    }
                    Inst::Assert(l) => {
                        if Regex::look(l, text, pos) {
                            pc += 1;
                        } else {
                            break;
                        }
                    }
                    Inst::Match => return true,
                }
            }
        }
        false
    }

    fn search_backtrack(&self, text: &[u8], from: usize, anchored: bool) -> Option<Captures> {
        let states = self.prog.len() * (text.len() + 1);
        SCRATCH.with(|cell| {
            let mut s = cell.borrow_mut();
            if s.visited.len() < states {
                s.visited = vec![0; states];
                s.generation = 0;
            }
            s.generation = s.generation.wrapping_add(1);
            if s.generation == 0 {
                s.visited.iter_mut().for_each(|v| *v = 0);
                s.generation = 1;
            }
            let mut caps = vec![None; self.slots];
            let last = if anchored || self.anchored_start { from } else { text.len() };
            for start in from..=last {
                if let Some(first) = self.first {
                    if start >= text.len() || !first.contains(text[start]) {
                        continue;
                    }
                }
                if self.backtrack(text, start, &mut caps, &mut s) {
                    return Some(Captures { slots: caps });
                }
            }
            None
        })
    }

    pub fn groups(&self) -> usize {
        self.slots / 2 - 1
    }

    fn look(l: Look, text: &[u8], pos: usize) -> bool {
        let n = text.len();
        match l {
            Look::Start => pos == 0,
            Look::End => pos == n || (pos + 1 == n && text[n - 1] == b'\n'),
            Look::EndAbsolute => pos == n,
            Look::WordBoundary | Look::NotWordBoundary => {
                let before = pos > 0 && is_word(text[pos - 1]);
                let after = pos < n && is_word(text[pos]);
                (before != after) == (l == Look::WordBoundary)
            }
        }
    }

    fn add(&self, list: &mut Threads, stack: &mut Vec<Frame>, start_pc: usize, pos: usize, caps: &mut [Option<usize>], text: &[u8]) {
        stack.push(Frame::Explore(start_pc));
        while let Some(frame) = stack.pop() {
            match frame {
                Frame::Restore(slot, old) => caps[slot] = old,
                Frame::Explore(pc) => {
                    if list.contains(pc) {
                        continue;
                    }
                    list.insert(pc);
                    match self.prog[pc] {
                        Inst::Jmp(t) => stack.push(Frame::Explore(t)),
                        Inst::Split(a, b) => {
                            stack.push(Frame::Explore(b));
                            stack.push(Frame::Explore(a));
                        }
                        Inst::Save(slot) => {
                            stack.push(Frame::Restore(slot, caps[slot]));
                            caps[slot] = Some(pos);
                            stack.push(Frame::Explore(pc + 1));
                        }
                        Inst::Assert(l) => {
                            if Regex::look(l, text, pos) {
                                stack.push(Frame::Explore(pc + 1));
                            }
                        }
                        Inst::Byte(_) | Inst::Match => {
                            let base = pc * list.slots;
                            list.caps[base..base + list.slots].copy_from_slice(caps);
                        }
                    }
                }
            }
        }
    }

    /// Leftmost-first search starting at byte offset `start`. With
    /// `anchored`, only a match beginning exactly at `start` counts
    /// (Python's `re.match` when `start` is 0).
    pub fn search_from(&self, text: &str, start: usize, anchored: bool) -> Option<Captures> {
        let bytes = text.as_bytes();
        if start > bytes.len() || (self.anchored_start && start > 0) {
            return None;
        }
        if let Some(lit) = &self.required {
            if !contains(&bytes[start..], lit) {
                return None;
            }
        }
        if self.prog.len() * (bytes.len() + 1) <= MAX_BACKTRACK_STATES {
            return self.search_backtrack(bytes, start, anchored);
        }
        self.search_pike(bytes, start, anchored)
    }

    /// The Pike VM: threads in priority order, one pass over the input.
    /// Used for inputs too long for the backtracker's memo table.
    fn search_pike(&self, text: &[u8], start: usize, anchored: bool) -> Option<Captures> {
        let n = text.len();
        let len = self.prog.len();
        let mut clist = Threads::new(len, self.slots);
        let mut nlist = Threads::new(len, self.slots);
        let mut stack = Vec::new();
        let mut caps = vec![None; self.slots];
        let mut matched: Option<Vec<Option<usize>>> = None;
        let mut pos = start;
        loop {
            if matched.is_none() && (!anchored || pos == start) {
                caps.iter_mut().for_each(|c| *c = None);
                self.add(&mut clist, &mut stack, 0, pos, &mut caps, text);
            }
            if clist.dense.is_empty() {
                break;
            }
            nlist.clear();
            for i in 0..clist.dense.len() {
                let pc = clist.dense[i];
                let base = pc * self.slots;
                match self.prog[pc] {
                    Inst::Match => {
                        matched = Some(clist.caps[base..base + self.slots].to_vec());
                        break;
                    }
                    Inst::Byte(set) if pos < n && set.contains(text[pos]) => {
                        caps.copy_from_slice(&clist.caps[base..base + self.slots]);
                        self.add(&mut nlist, &mut stack, pc + 1, pos + 1, &mut caps, text);
                    }
                    _ => {}
                }
            }
            std::mem::swap(&mut clist, &mut nlist);
            if pos >= n {
                // Threads that reached Match at n were handled in the loop
                // above; nothing can consume input past the end.
                break;
            }
            pos += 1;
        }
        matched.map(|slots| Captures { slots })
    }

    /// Fuzzing hook: the backtracker, the Pike VM and the public search
    /// (with its prefilters) must give the same answer.
    #[doc(hidden)]
    pub fn search_engines_agree(&self, text: &str, start: usize, anchored: bool) -> bool {
        let b = text.as_bytes();
        if start > b.len() {
            return true;
        }
        let back = self.search_backtrack(b, start, anchored);
        let pike = self.search_pike(b, start, anchored);
        let public = self.search_from(text, start, anchored);
        back == pike && back == public
    }

    /// `re.search`
    pub fn search(&self, text: &str) -> Option<Captures> {
        self.search_from(text, 0, false)
    }

    /// `re.match`
    pub fn match_start(&self, text: &str) -> Option<Captures> {
        self.search_from(text, 0, true)
    }

    pub fn is_match(&self, text: &str) -> bool {
        self.search(text).is_some()
    }

    /// `re.finditer` for patterns that cannot match the empty string at a
    /// position where a previous match ended (all callers here).
    pub fn find_iter(&self, text: &str) -> Vec<Captures> {
        let mut out = Vec::new();
        let mut start = 0;
        while start <= text.len() {
            match self.search_from(text, start, false) {
                Some(c) => {
                    let (a, b) = c.span(0).unwrap_or((start, start));
                    start = if b == a { b + 1 } else { b };
                    out.push(c);
                }
                None => break,
            }
        }
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn s(re: &str, text: &str) -> Option<Vec<Option<String>>> {
        let r = Regex::new(re).unwrap();
        r.search(text).map(|c| (0..=r.groups()).map(|i| c.get(text, i).map(String::from)).collect())
    }

    #[test]
    fn literal_and_classes() {
        assert_eq!(s(r"a\d+b", "xa123b").unwrap()[0].as_deref(), Some("a123b"));
        assert!(s(r"^\d{1,3}(\.\d{1,3}){3}$", "10.0.0.1").is_some());
        assert!(s(r"^\d{1,3}(\.\d{1,3}){3}$", "10.0.0.1\n").is_some());
        assert!(s(r"^\d{1,3}(\.\d{1,3}){3}$", "10.0.0.1\n\n").is_none());
        assert!(s(r"^\d{1,3}(\.\d{1,3}){3}\Z", "10.0.0.1\n").is_none());
    }

    #[test]
    fn leftmost_first_captures() {
        assert_eq!(s(r"(a|ab)(c|bcd)", "abcd").unwrap()[1].as_deref(), Some("a"));
        assert_eq!(s(r"(a*)(a*)", "aaa").unwrap()[1].as_deref(), Some("aaa"));
        assert_eq!(s(r"(a*?)(a*)", "aaa").unwrap()[1].as_deref(), Some(""));
        assert_eq!(s(r"(\w+)=(\S+)", "  k=v x").unwrap()[2].as_deref(), Some("v"));
        assert_eq!(s(r"(?:x(\d))+", "x1x2x3").unwrap()[1].as_deref(), Some("3"));
    }

    #[test]
    fn word_boundary_and_icase() {
        let r = Regex::new_icase(r"\bon(error|load)\s*=").unwrap();
        assert!(r.is_match("<img ONERROR =x>"));
        assert!(!r.is_match("<img xonerror=x>"));
        let neg = Regex::new_icase("[^a]").unwrap();
        assert!(!neg.is_match("A"));
    }

    #[test]
    fn python_brace_rules() {
        assert!(s(r"a{", "a{").is_some());
        assert!(s(r"a{x}", "a{x}").is_some());
        assert!(s(r"a{,2}b", "aab").is_some());
        assert!(Regex::new(r"{2}").is_err());
        assert!(Regex::new(r"a**").is_err());
        assert!(Regex::new(r"a{3,2}").is_err());
    }

    #[test]
    fn linear_on_redos_pattern() {
        let r = Regex::new(r"^(a+)+$").unwrap();
        let text = "a".repeat(if cfg!(miri) { 200 } else { 5000 }) + "!";
        assert!(!r.is_match(&text));
    }
}
