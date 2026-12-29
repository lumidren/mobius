//! The deterministic correlation rules, ported from `mobius/blue/rules.py`.
//!
//! Input: one entity's window of canonical events (JSON, as Python's
//! `json.dumps` writes them) and the detection context. Output: the hits, in
//! rule order, with the same evidence and the same explanation text, or
//! Defer when an event holds something Python would treat in a way we do not
//! reproduce (an unhashable value, a float to print, non-ASCII text...).

use crate::json::{write, Json, Out, Reader};
use crate::parse::{strict_win_time, Defer, R};
use crate::py::{self, Instant};
use crate::regex::Regex;
use std::sync::OnceLock;

fn web_signature() -> &'static Regex {
    static CELL: OnceLock<Regex> = OnceLock::new();
    CELL.get_or_init(|| {
        Regex::new_icase(concat!(
            r"(<script|%3Cscript|union(\s|/\*\*/|%20|\+)+(all(\s|%20)+)?select|sleep(\s|%20)*\(|ontoggle|onerror|onfocus|\.\./|%252|/internal",
            r"|'(\s|%20)*(or|and)\b|%27|/debug|/actuator|\\u00|%5Cu00|/\.git|/backup|x/[0-9a-f]{8,}|fetch\(|/\*\*/)"
        ))
        .expect("WEB_SIGNATURE compiles")
    })
}

pub struct Hit {
    rule_id: &'static str,
    technique: &'static str,
    title: &'static str,
    because: String,
    event_ids: Vec<String>,
    confidence: &'static str,
}

/// One event, with the fields every rule reads checked up front.
struct Ev<'a> {
    j: &'a Json<'a>,
    ts: &'a str,
    category: &'a str,
    action: &'a str,
    details: &'a Json<'a>,
    id: String,
}

fn ascii_str<'a>(v: &'a Json) -> Option<&'a str> {
    match v {
        Json::Str(_, Some(s)) => Some(s.as_str()),
        _ => None,
    }
}

impl<'a> Ev<'a> {
    fn new(j: &'a Json<'a>) -> R<Ev<'a>> {
        if !j.is_obj() {
            return Err(Defer);
        }
        let s = |k: &str| j.get(k).and_then(ascii_str).ok_or(Defer);
        let details = j.get("details").ok_or(Defer)?;
        if !details.is_obj() {
            return Err(Defer);
        }
        Ok(Ev { j, ts: s("timestamp_utc")?, category: s("category")?, action: s("action")?, details,
                id: j.get("event_id").ok_or(Defer)?.raw() })
    }
    fn get(&self, k: &str) -> Option<&'a Json<'a>> {
        self.j.get(k)
    }
    fn d(&self, k: &str) -> Option<&'a Json<'a>> {
        self.details.get(k)
    }
    fn d_truthy(&self, k: &str) -> bool {
        self.d(k).is_some_and(Json::truthy)
    }
}

/// A value Python can hash and compare as a dict key / set member: strings
/// and None. Anything else defers (numbers would need Python's 1 == 1.0 ==
/// True rules; lists and dicts raise).
#[derive(PartialEq, Eq, Clone, Debug)]
enum Key {
    None,
    Str(String),
}

fn key(v: Option<&Json>) -> R<Key> {
    match v {
        None | Some(Json::Null) => Ok(Key::None),
        Some(Json::Str(_, Some(s))) => Ok(Key::Str(s.clone())),
        _ => Err(Defer),
    }
}

/// `x in {strings}` without raising: unhashable values defer.
fn in_strings(v: Option<&Json>, set: &[String]) -> R<bool> {
    match v {
        None | Some(Json::Null) | Some(Json::Bool(_)) | Some(Json::Num(..)) => Ok(false),
        Some(Json::Str(_, Some(s))) => Ok(set.iter().any(|x| x == s)),
        _ => Err(Defer),
    }
}

/// `v == n` for an integer constant, with Python's numeric equality.
fn eq_int(v: Option<&Json>, n: i64) -> bool {
    match v {
        Some(Json::Num(t, true)) => py::int_str(t).as_deref() == Some(n.to_string().as_str()),
        Some(Json::Num(t, false)) => t.parse::<f64>().is_ok_and(|f| f == n as f64),
        Some(Json::Bool(b)) => i64::from(*b) == n,
        _ => false,
    }
}

/// `str(v)` / f-string formatting for the values we can reproduce.
fn fmt(v: Option<&Json>) -> R<String> {
    match v {
        None | Some(Json::Null) => Ok("None".into()),
        Some(Json::Str(_, Some(s))) => Ok(s.clone()),
        Some(Json::Bool(b)) => Ok(if *b { "True" } else { "False" }.into()),
        Some(Json::Num(t, true)) => py::int_str(t).ok_or(Defer),
        _ => Err(Defer),
    }
}

/// `str(e.get(k, ""))`
fn str_or_empty(v: Option<&Json>) -> R<String> {
    match v {
        None => Ok(String::new()),
        other => fmt(other),
    }
}

/// `_within(events, seconds)`: the events no older than `seconds` before
/// the newest one (string comparison on the canonical timestamp).
fn within<'e, 'a>(events: &'e [Ev<'a>], seconds: i64) -> R<Vec<&'e Ev<'a>>> {
    let Some(last) = events.iter().map(|e| e.ts).max() else { return Ok(Vec::new()) };
    let t = strict_win_time(last)?;
    let floor = Instant { micros: t.micros - seconds * 1_000_000 };
    let (y, ..) = floor.parts();
    if !(1000..=3000).contains(&y) {
        return Err(Defer);
    }
    let floor = floor.iso_ms();
    Ok(events.iter().filter(|e| e.ts >= floor.as_str()).collect())
}

fn ids(events: &[&Ev]) -> Vec<String> {
    events.iter().map(|e| e.id.clone()).collect()
}

fn entropy(text: &str) -> f64 {
    if text.is_empty() {
        return 0.0;
    }
    // Counter(text) iterates in first-occurrence order; the sum follows it.
    let mut order: Vec<u8> = Vec::new();
    let mut counts = [0usize; 128];
    for b in text.bytes() {
        if counts[b as usize] == 0 {
            order.push(b);
        }
        counts[b as usize] += 1;
    }
    let n = text.len() as f64;
    let mut sum = 0.0;
    for b in order {
        let p = counts[b as usize] as f64 / n;
        sum += p * p.log2();
    }
    -sum
}

pub struct Ctx {
    pub entity: String,
    pub protected_ips: Vec<String>,
    pub linux_admins: Vec<String>,
    pub expected_fanout: Vec<String>,
    pub authorised_scanners: Vec<String>,
}

type Rule = fn(&[Ev], &Ctx) -> R<Option<Hit>>;

fn kerberoasting(events: &[Ev], _ctx: &Ctx) -> R<Option<Hit>> {
    let tickets: Vec<&Ev> = within(events, 120)?.into_iter().filter(|e| e.category == "kerberos" && e.d_truthy("rc4")).collect();
    let mut services: Vec<Key> = Vec::new();
    for e in &tickets {
        let k = key(e.d("service"))?;
        if !services.contains(&k) {
            services.push(k);
        }
    }
    if tickets.len() >= 5 && services.len() >= 4 {
        return Ok(Some(Hit {
            rule_id: "R-KERB-001", technique: "T1558.003", title: "Kerberoasting",
            because: format!("{} service tickets with RC4 (0x17) encryption for {} different services within 120 seconds",
                             tickets.len(), services.len()),
            event_ids: ids(&tickets), confidence: "0.95",
        }));
    }
    Ok(None)
}

fn password_spraying(events: &[Ev], _ctx: &Ctx) -> R<Option<Hit>> {
    let fails: Vec<&Ev> = within(events, 300)?.into_iter()
        .filter(|e| e.category == "authentication" && e.action == "logon_failure").collect();
    let mut per_user: Vec<(Key, usize)> = Vec::new();
    for e in &fails {
        let k = key(e.get("user"))?;
        match per_user.iter_mut().find(|(u, _)| *u == k) {
            Some(slot) => slot.1 += 1,
            None => per_user.push((k, 1)),
        }
    }
    let most = per_user.iter().map(|(_, c)| *c).max().unwrap_or(0);
    if per_user.len() >= 8 && most <= 3 {
        return Ok(Some(Hit {
            rule_id: "R-SPRAY-001", technique: "T1110.003", title: "Password spraying",
            because: format!("logon failures for {} different accounts from one source within 300 seconds, at most {} attempt(s) per account (many accounts, few guesses each)",
                             per_user.len(), most),
            event_ids: ids(&fails), confidence: "0.93",
        }));
    }
    Ok(None)
}

fn arp_spoofing(events: &[Ev], ctx: &Ctx) -> R<Option<Hit>> {
    let arps: Vec<&Ev> = within(events, 120)?.into_iter().filter(|e| e.category == "arp").collect();
    let mut claims = Vec::new();
    for e in &arps {
        if in_strings(e.d("claimed_ip"), &ctx.protected_ips)? {
            claims.push(*e);
        }
    }
    if arps.len() >= 2 && !claims.is_empty() {
        let ip = fmt(claims[0].d("claimed_ip"))?;
        return Ok(Some(Hit {
            rule_id: "R-ARP-001", technique: "T1557.002", title: "ARP spoofing of the gateway",
            because: format!("{} ARP inspection violations in 120 seconds from MAC {} on port {}, claiming the protected address {}",
                             arps.len(), fmt(arps[0].d("mac"))?, fmt(arps[0].d("port"))?, ip),
            event_ids: ids(&arps), confidence: "0.95",
        }));
    }
    Ok(None)
}

fn dns_tunneling(events: &[Ev], _ctx: &Ctx) -> R<Option<Hit>> {
    let queries: Vec<&Ev> = within(events, 120)?.into_iter().filter(|e| e.category == "dns").collect();
    let mut by_parent: Vec<(String, Vec<(String, &Ev)>)> = Vec::new();
    for e in queries {
        let qname = str_or_empty(e.d("qname"))?;
        let mut parts = qname.split('.');
        let first = parts.next().unwrap_or("").to_string();
        let parent = parts.collect::<Vec<_>>().join(".");
        match by_parent.iter_mut().find(|(p, _)| *p == parent) {
            Some(slot) => slot.1.push((first, e)),
            None => by_parent.push((parent, vec![(first, e)])),
        }
    }
    for (parent, items) in &by_parent {
        let n = items.len() as f64;
        let mut ent_sum = 0.0;
        let mut len_sum = 0usize;
        for (label, _) in items {
            ent_sum += entropy(label);
            len_sum += label.len();
        }
        let ent = ent_sum / n;
        let length = len_sum as f64 / n;
        if items.len() >= 25 && ent >= 3.5 && length >= 24.0 {
            let evs: Vec<&Ev> = items.iter().map(|(_, e)| *e).collect();
            let mut event_ids = ids(&evs);
            event_ids.truncate(60);
            return Ok(Some(Hit {
                rule_id: "R-DNS-001", technique: "T1071.004", title: "DNS tunnelling",
                because: format!("{} DNS queries to subdomains of {} within 120 seconds, average first-label length {} characters and entropy {} bits per character (names that long and random carry data)",
                                 items.len(), parent, py_fixed(length, 0)?, py_fixed(ent, 2)?),
                event_ids, confidence: "0.92",
            }));
        }
    }
    Ok(None)
}

/// Python's `f"{x:.{digits}f}"`: the exact binary value, rounded half to
/// even. Rust's `{:.N}` formats the exact value too; ties are the only
/// place they could differ, so an exact tie defers.
fn py_fixed(x: f64, digits: usize) -> R<String> {
    let scaled = x * 10f64.powi(digits as i32);
    if !x.is_finite() || (scaled - scaled.trunc()).abs() == 0.5 {
        return Err(Defer);
    }
    Ok(format!("{x:.digits$}"))
}

fn lateral_movement(events: &[Ev], ctx: &Ctx) -> R<Option<Hit>> {
    let w = within(events, 120)?;
    let logons: Vec<&Ev> = w.iter().copied().filter(|e| e.category == "authentication" && e.action == "logon_success"
        && eq_int(e.d("logon_type"), 3) && e.get("hostname").is_some_and(Json::truthy)).collect();
    let smb: Vec<&Ev> = w.iter().copied().filter(|e| e.category == "network" && eq_int(e.get("dst_port"), 445)).collect();
    let mut hosts: Vec<String> = Vec::new();
    for e in &logons {
        let h = e.get("hostname").and_then(ascii_str).ok_or(Defer)?.to_string();
        if !hosts.contains(&h) {
            hosts.push(h);
        }
    }
    if hosts.len() >= 4 && !ctx.expected_fanout.contains(&ctx.entity) {
        hosts.sort();
        let mut because = format!("network logons to {} different hosts within 120 seconds ({})", hosts.len(), hosts.join(", "));
        if !smb.is_empty() {
            because.push_str(&format!(", confirmed by {} firewall connection log(s) to port 445", smb.len()));
        }
        let mut evs = logons.clone();
        evs.extend(smb.iter().copied());
        return Ok(Some(Hit { rule_id: "R-LAT-001", technique: "T1021.002", title: "Lateral movement over SMB", because,
                             event_ids: ids(&evs), confidence: "0.9" }));
    }
    Ok(None)
}

fn linux_privesc_persistence(events: &[Ev], ctx: &Ctx) -> R<Option<Hit>> {
    let mut recent = within(events, 300)?;
    recent.sort_by(|a, b| a.ts.cmp(b.ts)); // stable, like sorted()
    let mut shell = None;
    for e in &recent {
        if e.category == "privilege" && e.d_truthy("root_shell") && !in_strings(e.get("user"), &ctx.linux_admins)? {
            shell = Some(*e);
            break;
        }
    }
    let Some(shell) = shell else { return Ok(None) };
    let Some(persist) = recent.iter().find(|e| e.category == "persistence" && e.ts >= shell.ts) else { return Ok(None) };
    let secs = (strict_win_time(persist.ts)?.micros - strict_win_time(shell.ts)?.micros) / 1_000_000;
    Ok(Some(Hit {
        rule_id: "R-LNX-001", technique: "T1053.003", title: "Linux privilege escalation followed by persistence",
        because: format!("user '{}' (not an administrator) opened a root shell with sudo, and {} seconds later {} was written ({})",
                         fmt(shell.get("user"))?, secs, fmt(persist.d("path"))?, persist.action),
        event_ids: vec![shell.id.clone(), persist.id.clone()], confidence: "0.95",
    }))
}

fn reverse_shell(events: &[Ev], _ctx: &Ctx) -> R<Option<Hit>> {
    let recent = within(events, 300)?;
    let external = |e: &Ev| -> R<bool> { Ok(!str_or_empty(e.get("dst_ip"))?.starts_with("10.")) };
    let mut host_side = Vec::new();
    let mut net_side = Vec::new();
    for e in &recent {
        if e.action == "outbound_connection" && e.d_truthy("from_shell") && external(e)? {
            host_side.push(*e);
        }
    }
    for e in &recent {
        if e.action == "connection_allowed" && e.d("direction").and_then(ascii_str) == Some("outbound") && external(e)? {
            net_side.push(*e);
        }
    }
    if host_side.is_empty() || net_side.is_empty() {
        return Ok(None);
    }
    let e = host_side[0];
    let mut evs = host_side.clone();
    evs.extend(net_side);
    Ok(Some(Hit {
        rule_id: "R-LNX-002", technique: "T1059.004", title: "Outbound shell connection",
        because: format!("process '{}' on the host opened a connection to external address {}:{} (host audit log), and the core firewall logged the same outbound connection (network log)",
                         fmt(e.get("process"))?, fmt(e.get("dst_ip"))?, fmt(e.get("dst_port"))?),
        event_ids: ids(&evs), confidence: "0.9",
    }))
}

fn wmi_persistence(events: &[Ev], _ctx: &Ctx) -> R<Option<Hit>> {
    let wmi: Vec<&Ev> = within(events, 120)?.into_iter()
        .filter(|e| matches!(e.action, "wmi_filter" | "wmi_consumer" | "wmi_binding")).collect();
    let all = ["wmi_filter", "wmi_consumer", "wmi_binding"].iter().all(|a| wmi.iter().any(|e| e.action == *a));
    if all {
        return Ok(Some(Hit {
            rule_id: "R-WMI-001", technique: "T1546.003", title: "WMI event-subscription persistence",
            because: "a WMI event filter, a consumer and the binding that joins them (Sysmon events 19, 20, 21) were all created on the same host within 120 seconds".into(),
            event_ids: ids(&wmi), confidence: "0.95",
        }));
    }
    Ok(None)
}

fn web_attack(events: &[Ev], ctx: &Ctx) -> R<Option<Hit>> {
    let recent = within(events, 60)?;
    let blocks: Vec<&Ev> = recent.iter().copied().filter(|e| e.action == "waf_block").collect();
    let mut probes = Vec::new();
    for e in &recent {
        if e.action == "http_request" && !e.d_truthy("self_request") && web_signature().is_match(&str_or_empty(e.d("url"))?) {
            probes.push(*e);
        }
    }
    if ctx.authorised_scanners.contains(&ctx.entity) {
        return Ok(None);
    }
    if probes.len() >= 5 || blocks.len() >= 3 {
        let mut evs = probes.clone();
        evs.extend(blocks.iter().copied());
        let mut event_ids = ids(&evs);
        event_ids.truncate(60);
        return Ok(Some(Hit {
            rule_id: "R-WEB-001", technique: "T1190", title: "Web application attack",
            because: format!("{} request(s) carrying injection patterns and {} WAF block(s) from one source within 60 seconds",
                             probes.len(), blocks.len()),
            event_ids, confidence: "0.9",
        }));
    }
    Ok(None)
}

fn ssrf_internal(events: &[Ev], _ctx: &Ctx) -> R<Option<Hit>> {
    let mut hits = Vec::new();
    for e in within(events, 120)? {
        if e.action == "http_request" && e.d_truthy("self_request") && str_or_empty(e.d("url"))?.starts_with("/internal")
            && eq_int(e.d("status"), 200) {
            hits.push(e);
        }
    }
    let Some(first) = hits.first() else { return Ok(None) };
    let url = first.d("url").and_then(ascii_str).ok_or(Defer)?;
    Ok(Some(Hit {
        rule_id: "R-SSRF-001", technique: "T1552.005", title: "Server requested its own internal metadata endpoint",
        because: format!("the web server itself fetched {} {} time(s) and got HTTP 200. An application has no reason to call its internal-only endpoint through the public listener: this is what server-side request forgery looks like from the inside",
                         url.split('?').next().unwrap_or(""), hits.len()),
        event_ids: ids(&hits), confidence: "0.88",
    }))
}

const RULES: [(&str, Rule); 10] = [
    ("R-KERB-001", kerberoasting),
    ("R-SPRAY-001", password_spraying),
    ("R-ARP-001", arp_spoofing),
    ("R-DNS-001", dns_tunneling),
    ("R-LAT-001", lateral_movement),
    ("R-LNX-001", linux_privesc_persistence),
    ("R-LNX-002", reverse_shell),
    ("R-WMI-001", wmi_persistence),
    ("R-WEB-001", web_attack),
    ("R-SSRF-001", ssrf_internal),
];

fn strings(v: Option<&Json>) -> R<Vec<String>> {
    match v {
        Some(Json::Arr(_, items)) => items.iter().map(|i| ascii_str(i).map(String::from).ok_or(Defer)).collect(),
        _ => Err(Defer),
    }
}

/// `rules.evaluate(window, ctx, disabled)`; Ok(JSON array of hits) or Defer.
pub fn evaluate(ctx_json: &str, events_json: &str) -> R<String> {
    if !ctx_json.is_ascii() || !events_json.is_ascii() {
        return Err(Defer);
    }
    let cj = Reader::parse(ctx_json).map_err(|_| Defer)?;
    let ctx = Ctx {
        entity: cj.get("entity").and_then(ascii_str).ok_or(Defer)?.to_string(),
        protected_ips: strings(cj.get("protected_ips"))?,
        linux_admins: strings(cj.get("linux_admins"))?,
        expected_fanout: strings(cj.get("expected_fanout"))?,
        authorised_scanners: strings(cj.get("authorised_scanners"))?,
    };
    let disabled = strings(cj.get("disabled"))?;
    let ej = Reader::parse(events_json).map_err(|_| Defer)?;
    let Json::Arr(_, items) = &ej else { return Err(Defer) };
    let events: Vec<Ev> = items.iter().map(Ev::new).collect::<R<_>>()?;
    let mut out = String::from("[");
    let mut first = true;
    for (id, rule) in RULES {
        if disabled.iter().any(|d| d == id) {
            continue;
        }
        if let Some(h) = rule(&events, &ctx)? {
            if !first {
                out.push(',');
            }
            first = false;
            let mut ids_json = String::from("[");
            ids_json.push_str(&h.event_ids.join(","));
            ids_json.push(']');
            let doc = Out::Obj(vec![
                ("rule_id".into(), Out::s(h.rule_id)),
                ("technique".into(), Out::s(h.technique)),
                ("title".into(), Out::s(h.title)),
                ("because".into(), Out::Str(h.because)),
                ("event_ids".into(), Out::Raw(ids_json)),
                ("confidence".into(), Out::Raw(h.confidence.into())),
            ]);
            write(&mut out, &doc);
        }
    }
    out.push(']');
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn python_float_format() {
        assert_eq!(py_fixed(3.14159, 2).unwrap(), "3.14");
        assert_eq!(py_fixed(25.6, 0).unwrap(), "26");
        assert!(py_fixed(2.5, 0).is_err());
        assert!((entropy("aabb") - 1.0).abs() < 1e-12);
    }

    #[test]
    fn wmi_rule() {
        let ev = |a: &str, i: u32| format!(r#"{{"event_id":"e{i}","timestamp_utc":"2026-12-29T10:00:0{i}.000Z","category":"persistence","action":"{a}","details":{{}}}}"#);
        let events = format!("[{},{},{}]", ev("wmi_filter", 1), ev("wmi_consumer", 2), ev("wmi_binding", 3));
        let ctx = r#"{"entity":"ws01","protected_ips":[],"linux_admins":[],"expected_fanout":[],"authorised_scanners":[],"disabled":[]}"#;
        let out = evaluate(ctx, &events).unwrap();
        assert!(out.contains("R-WMI-001"), "{out}");
    }
}
