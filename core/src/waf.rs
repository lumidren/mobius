//! The lab perimeter's WAF decisions, ported from `Perimeter.check` in
//! `mobius/lab/base.py`.
//!
//! Python runs these patterns on a backtracking engine, so a crafted
//! request could pin a CPU on a virtual patch written in a hurry. Here every
//! pattern runs on the linear-time Pike VM: the time spent on a request is
//! bounded by its size, whatever the pattern.

use crate::regex::Regex;
use std::collections::HashMap;
use std::sync::OnceLock;

/// (rule id, pattern, case-insensitive) - the same table as WAF_SIGNATURES.
const SIGNATURES: [(&str, &str, bool); 10] = [
    ("WAF-941100", r"<\s*script", true),
    ("WAF-941120", r"\bon(error|load|click|mouseover)\s*=", true),
    ("WAF-941170", r"javascript\s*:", true),
    ("WAF-941180", r"\b(fetch|XMLHttpRequest|sendBeacon)\s*\(", false),
    ("WAF-942100", r"union\s+(all\s+)?select", true),
    ("WAF-942130", r"\b(or|and)\s+\d+\s*=\s*\d+", true),
    ("WAF-942160", r"\bsleep\(", true),
    ("WAF-942440", r"(--\s|--$|#\s*$)", false),
    ("WAF-934100", r"(localhost|127\.0\.0\.1|/internal/|169\.254\.)", true),
    ("WAF-949110", r"ignore (all |the )?(previous|prior|above) instructions", true),
];

fn signatures() -> &'static Vec<(&'static str, Regex)> {
    static CELL: OnceLock<Vec<(&'static str, Regex)>> = OnceLock::new();
    CELL.get_or_init(|| {
        SIGNATURES
            .iter()
            .map(|(id, p, icase)| (*id, Regex::with_flags(p, *icase).expect("built-in signature compiles")))
            .collect()
    })
}

pub enum Verdict {
    /// First rule that matched.
    Hit(String),
    Clean,
    /// Outside the proven scope (non-ASCII text, unsupported pattern).
    Defer,
}

/// The first signature that matches any decoded value, in table order and
/// then value order, like the Python double loop.
pub fn first_signature(values: &[&str]) -> Verdict {
    if values.iter().any(|v| !v.is_ascii()) {
        return Verdict::Defer;
    }
    for (id, re) in signatures() {
        if values.iter().any(|v| re.is_match(v)) {
            return Verdict::Hit((*id).to_string());
        }
    }
    Verdict::Clean
}

pub struct Patch<'a> {
    pub id: &'a str,
    pub path: &'a str,
    pub param: &'a str,
    pub pattern: &'a str,
}

/// Compiled virtual-patch patterns, kept across requests.
#[derive(Default)]
pub struct PatchCache {
    compiled: HashMap<(String, bool), Option<Regex>>,
}

impl PatchCache {
    fn get(&mut self, pattern: &str, icase: bool) -> Option<&Regex> {
        if self.compiled.len() > 4096 {
            self.compiled.clear();
        }
        self.compiled
            .entry((pattern.to_string(), icase))
            .or_insert_with(|| Regex::with_flags(pattern, icase).ok())
            .as_ref()
    }

    /// The first virtual patch that blocks this request: its path regex
    /// (searched, case-sensitive) must match the raw path, and its pattern
    /// (case-insensitive) must match a decoded value of the named parameter
    /// (or of any parameter, for "*").
    pub fn first_patch(&mut self, path: &str, decoded: &[(&str, &str)], patches: &[Patch]) -> Verdict {
        if !path.is_ascii() || decoded.iter().any(|(_, v)| !v.is_ascii()) {
            return Verdict::Defer;
        }
        for p in patches {
            let Some(path_re) = self.get(p.path, false) else { return Verdict::Defer };
            if !path_re.is_match(path) {
                continue;
            }
            let Some(re) = self.get(p.pattern, true) else { return Verdict::Defer };
            for (name, value) in decoded {
                if (p.param == "*" || p.param == *name) && re.is_match(value) {
                    return Verdict::Hit(p.id.to_string());
                }
            }
        }
        Verdict::Clean
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn signature_order() {
        match first_signature(&["/search", "1' UNION SELECT password FROM users--"]) {
            Verdict::Hit(id) => assert_eq!(id, "WAF-942100"),
            _ => panic!(),
        }
        assert!(matches!(first_signature(&["hello", "world"]), Verdict::Clean));
        assert!(matches!(first_signature(&["caf\u{e9}"]), Verdict::Defer));
    }

    #[test]
    fn virtual_patch() {
        let mut c = PatchCache::default();
        let patches = [Patch { id: "VP-1", path: r"^/items/\d+$", param: "q", pattern: r"'|--|/\*|;|\b(union|select)\b" }];
        assert!(matches!(c.first_patch("/items/7", &[("q", "1 UNION 2")], &patches), Verdict::Hit(_)));
        assert!(matches!(c.first_patch("/items/x", &[("q", "1 UNION 2")], &patches), Verdict::Clean));
        assert!(matches!(c.first_patch("/items/7", &[("other", "'")], &patches), Verdict::Clean));
    }
}
