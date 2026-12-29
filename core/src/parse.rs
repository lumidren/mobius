//! The five vendor log parsers, ported line for line from
//! `mobius/blue/normalize.py` and using the very same regular expressions.
//!
//! Each parser returns one of three outcomes:
//!   * `Event`: the canonical event, identical to what Python builds;
//!   * `NoMatch`: Python's parser would return None for this line;
//!   * `Defer`: this line is outside the proven scope (non-ASCII text, a
//!     value Python would raise on, an unusual date format...); the caller
//!     runs the Python parser instead.
//!
//! Defer is always safe. The differential tests check that the first two
//! outcomes match Python exactly on every line we generate and fuzz.

use crate::json::{write, Json, Out, Reader};
use crate::py::{self, Instant};
use crate::regex::{Captures, Regex};
use crate::sha256;
use std::sync::OnceLock;

pub enum Outcome {
    /// The event as JSON, without its last key `raw_log` (the caller has the
    /// line already; `with_raw_log` adds it back).
    Event(String),
    NoMatch,
    Defer,
}

pub(crate) type R<T> = Result<T, Defer>;

/// Marker for "hand this line to Python".
#[derive(Debug)]
pub struct Defer;

fn re(cell: &'static OnceLock<Regex>, pattern: &str) -> &'static Regex {
    cell.get_or_init(|| Regex::new(pattern).expect("built-in pattern compiles"))
}

macro_rules! pattern {
    ($name:ident, $pat:expr) => {
        fn $name() -> &'static Regex {
            static CELL: OnceLock<Regex> = OnceLock::new();
            re(&CELL, $pat)
        }
    };
}

pattern!(run_tag, r#"exercise_run_id="([^"]+)""#);
pattern!(stage_tag, r#"attack_stage="([^"]+)""#);
pattern!(kv_re, r#"(\w+)=("([^"]*)"|\S+)"#);
pattern!(ipv4, r"^\d{1,3}(\.\d{1,3}){3}$");
pattern!(asa, r"(\w{3}) (\d{1,2}) (\d{4}) (\d\d:\d\d:\d\d) (\S+) : %ASA-(\d)-(\d+): (.*)");
pattern!(asa_conn, r"Built (inbound|outbound) TCP connection \d+ for \w+:([\d.]+)/(\d+) \([^)]*\) to \w+:([\d.]+)/(\d+)");
pattern!(asa_deny, r"Deny (\w+) src \w+:([\d.]+)/(\d+) dst \w+:([\d.]+)/(\d+)");
pattern!(ios_dai, r"(\w{3}) (\d{1,2}) (\d\d:\d\d:\d\d) (\S+) \d+: %SW_DAI-4-DHCP_SNOOPING_DENY: (\d+) Invalid ARPs \((\w+)\) on (\S+), vlan (\d+)\.\(\[([0-9a-f.]+)/([\d.]+)/");
pattern!(syslog_re, r"^(?:<\d+>)?(\w{3})\s+(\d{1,2}) (\d\d:\d\d:\d\d) (\S+) ([\w.-]+)(?:\[(\d+)\])?: (.*)$");
pattern!(audit_re, r"node=(\S+) type=(\w+) msg=audit\(([\d.]+):\d+\): (.*)");
pattern!(ssh_re, r"(Accepted|Failed) (\w+) for (?:invalid user )?(\S+) from ([\d.]+)");
pattern!(sudo_re, r"^\s*(\S+) : .*USER=(\S+) ; COMMAND=(.*)$");
pattern!(shell_re, r"(^|/)(ba|z|da)?sh\b|pty\.spawn|/bin/su\b");
pattern!(nginx_re, r#"^([\d.]+) - \S+ \[(\d{2})/(\w{3})/(\d{4}):(\d\d:\d\d:\d\d) [+-]\d{4}\] "(\w+) (\S+) [^"]*" (\d{3}) (\d+) "[^"]*" "([^"]*)"(?: host=(\S+))?"#);

const COMMON_PORTS: [&str; 20] = ["22", "25", "53", "80", "88", "123", "135", "139", "389", "443", "445", "464", "587", "636",
                                  "993", "1433", "3268", "3389", "5432", "8080"];

fn common_port(n: &str) -> bool {
    COMMON_PORTS.contains(&n)
}

fn g<'t>(c: &Captures, text: &'t str, i: usize) -> Option<&'t str> {
    c.get(text, i)
}

/// `g` for a group that always participates when the pattern matched.
fn req<'t>(c: &Captures, text: &'t str, i: usize) -> R<&'t str> {
    c.get(text, i).ok_or(Defer)
}

fn int(s: &str) -> R<String> {
    py::int_str(s).ok_or(Defer)
}

/// `{m.group(1): m.group(3) if m.group(3) is not None else m.group(2)}` over
/// finditer, with Python dict semantics (first position, last value).
fn key_values(text: &str) -> Vec<(String, String)> {
    let mut out: Vec<(String, String)> = Vec::new();
    for c in kv_re().find_iter(text) {
        let (Some(k), Some(v)) = (g(&c, text, 1), g(&c, text, 3).or_else(|| g(&c, text, 2))) else { continue };
        match out.iter_mut().find(|(ek, _)| ek == k) {
            Some(slot) => slot.1 = v.to_string(),
            None => out.push((k.to_string(), v.to_string())),
        }
    }
    out
}

fn kv_get<'a>(kv: &'a [(String, String)], key: &str) -> Option<&'a str> {
    kv.iter().find(|(k, _)| k == key).map(|(_, v)| v.as_str())
}

/// Fields of `_event(**fields)`; anything left None takes the Python default.
#[derive(Default)]
struct Fields {
    outcome: Option<&'static str>,
    src_ip: Out,
    dst_ip: Out,
    dst_port: Out,
    hostname: Out,
    user: Out,
    process: Out,
    mitre_hint: Out,
    details: Vec<(String, Out)>,
    labels: Vec<(String, Out)>,
}

fn d(k: &str, v: Out) -> (String, Out) {
    (k.to_string(), v)
}

fn set_label(labels: &mut Vec<(String, Out)>, k: String, v: Out) {
    match labels.iter_mut().find(|(ek, _)| *ek == k) {
        Some(slot) => slot.1 = v,
        None => labels.push((k, v)),
    }
}

fn event(raw: &str, ts: Instant, source: &str, vendor: &str, category: &str, action: &str, f: Fields) -> String {
    let mut labels: Vec<(String, Out)> = Vec::new();
    if let Some(c) = run_tag().search(raw) {
        if let Some(v) = g(&c, raw, 1) {
            labels.push(d("exercise_run_id", Out::s(v)));
        }
    }
    if let Some(c) = stage_tag().search(raw) {
        if let Some(v) = g(&c, raw, 1) {
            labels.push(d("attack_stage", Out::s(v)));
        }
    }
    for (k, v) in f.labels {
        set_label(&mut labels, k, v);
    }
    let id = sha256::hex(format!("{vendor}|{raw}").as_bytes());
    let doc = Out::Obj(vec![
        d("event_id", Out::s(&id[..24])),
        d("timestamp_utc", Out::Str(ts.iso_ms())),
        d("source", Out::s(source)),
        d("vendor", Out::s(vendor)),
        d("category", Out::s(category)),
        d("action", Out::s(action)),
        d("outcome", Out::s(f.outcome.unwrap_or("unknown"))),
        d("src_ip", f.src_ip),
        d("dst_ip", f.dst_ip),
        d("dst_port", f.dst_port),
        d("host_id", Out::Null),
        d("hostname", f.hostname),
        d("user", f.user),
        d("process", f.process),
        d("mitre_hint", f.mitre_hint),
        d("details", Out::Obj(f.details)),
        d("labels", Out::Obj(labels)),
    ]);
    let mut s = String::with_capacity(raw.len() * 2 + 256);
    write(&mut s, &doc);
    s
}

type Parsed = R<Option<String>>;

// ------------------------------------------------------------- FortiGate

fn parse_fortigate(raw: &str, _now: Instant) -> Parsed {
    let kv = key_values(raw);
    let get = |k: &str| kv_get(&kv, k);
    let (Some(_), Some(kind)) = (get("devname"), get("type")) else { return Ok(None) };
    let ts = match get("eventtime") {
        Some(et) if py::isdigit(et) => {
            let n: u64 = et.parse().map_err(|_| Defer)?;
            if n >= 1 << 53 {
                return Err(Defer);
            }
            Instant::from_float_timestamp(n as f64 / 1000.0).ok_or(Defer)?
        }
        _ => strict_date_time(get("date").ok_or(Defer)?, get("time").ok_or(Defer)?)?,
    };
    let opt = |k: &str| Out::opt(get(k));
    let dst_port = match get("dstport") {
        Some(p) if py::isdigit(p) => Out::Int(int(p)?),
        _ => Out::Null,
    };
    let base = |outcome: &'static str, mitre: Out, details: Vec<(String, Out)>| Fields {
        outcome: Some(outcome),
        src_ip: opt("srcip"),
        dst_ip: opt("dstip"),
        hostname: opt("devname"),
        dst_port: dst_port.clone(),
        mitre_hint: mitre,
        details,
        ..Fields::default()
    };
    let or = |k: &str, dflt: &str| Out::s(get(k).unwrap_or(dflt));
    if kind == "dns" {
        let f = base("allowed", Out::Null, vec![d("qname", or("qname", "")), d("qtype", or("qtype", "A"))]);
        return Ok(Some(event(raw, ts, "network", "fortinet", "dns", "dns_query", f)));
    }
    if kind == "utm" {
        let f = base("blocked", Out::s("T1190"),
                     vec![d("url", or("url", "")), d("rule", or("msg", "")), d("method", or("httpmethod", ""))]);
        return Ok(Some(event(raw, ts, "network", "fortinet", "web", "waf_block", f)));
    }
    let blocked = matches!(get("action"), Some("deny") | Some("blocked") | Some("close-by-policy"));
    // int(kv.get("sentbyte", 0) or 0)
    let bytes = |k: &str| -> R<Out> {
        match get(k) {
            None | Some("") => Ok(Out::int(0)),
            Some(v) => Ok(Out::Int(int(v)?)),
        }
    };
    let details = vec![d("url", or("url", "")), d("service", or("service", "")), d("method", or("httpmethod", "")),
                       d("bytes_out", bytes("sentbyte")?), d("bytes_in", bytes("rcvdbyte")?)];
    let f = base(if blocked { "blocked" } else { "allowed" }, Out::Null, details);
    Ok(Some(event(raw, ts, "network", "fortinet", "network",
                  if blocked { "connection_denied" } else { "connection_allowed" }, f)))
}

/// `strptime(f"{date} {time}", "%Y-%m-%d %H:%M:%S")`, accepted only in its
/// strict two-digit form; anything looser goes back to Python.
fn strict_date_time(date: &str, time: &str) -> R<Instant> {
    let db = date.as_bytes();
    let tb = time.as_bytes();
    let digits = |b: &[u8], idx: &[usize]| idx.iter().all(|&i| b.get(i).is_some_and(u8::is_ascii_digit));
    if db.len() != 10 || db[4] != b'-' || db[7] != b'-' || !digits(db, &[0, 1, 2, 3, 5, 6, 8, 9])
        || tb.len() != 8 || tb[2] != b':' || tb[5] != b':' || !digits(tb, &[0, 1, 3, 4, 6, 7]) {
        return Err(Defer);
    }
    let n = |s: &str| s.parse::<i64>().map_err(|_| Defer);
    Instant::from_parts(n(&date[0..4])?, n(&date[5..7])?, n(&date[8..10])?, n(&time[0..2])?, n(&time[3..5])?, n(&time[6..8])?, 0)
        .ok_or(Defer)
}

// ----------------------------------------------------------------- Cisco

fn parse_cisco(raw: &str, now: Instant) -> Parsed {
    if let Some(m) = asa().search(raw) {
        let ts = py::syslog_time(req(&m, raw, 1)?, req(&m, raw, 2)?, req(&m, raw, 4)?, Some(req(&m, raw, 3)?), now).ok_or(Defer)?;
        let (host, msg_id, text) = (req(&m, raw, 5)?, req(&m, raw, 7)?, req(&m, raw, 8)?);
        if let Some(c) = asa_conn().search(text) {
            let port = int(req(&c, text, 5)?)?;
            let f = Fields {
                outcome: Some("allowed"), hostname: Out::s(host), src_ip: Out::s(req(&c, text, 2)?),
                dst_ip: Out::s(req(&c, text, 4)?), dst_port: Out::Int(port.clone()),
                details: vec![d("direction", Out::s(req(&c, text, 1)?)), d("msg_id", Out::s(msg_id)),
                              d("rare_port", Out::Bool(!common_port(&port)))],
                ..Fields::default()
            };
            return Ok(Some(event(raw, ts, "network", "cisco", "network", "connection_allowed", f)));
        }
        if let Some(c) = asa_deny().search(text) {
            let f = Fields {
                outcome: Some("blocked"), hostname: Out::s(host), src_ip: Out::s(req(&c, text, 2)?),
                dst_ip: Out::s(req(&c, text, 4)?), dst_port: Out::Int(int(req(&c, text, 5)?)?),
                details: vec![d("msg_id", Out::s(msg_id))],
                ..Fields::default()
            };
            return Ok(Some(event(raw, ts, "network", "cisco", "network", "connection_denied", f)));
        }
        let f = Fields { hostname: Out::s(host), details: vec![d("text", Out::s(py::head(text, 200)))], ..Fields::default() };
        return Ok(Some(event(raw, ts, "network", "cisco", "system", &format!("asa_{msg_id}"), f)));
    }
    if let Some(m) = ios_dai().search(raw) {
        let ts = py::syslog_time(req(&m, raw, 1)?, req(&m, raw, 2)?, req(&m, raw, 3)?, None, now).ok_or(Defer)?;
        let f = Fields {
            outcome: Some("blocked"), hostname: Out::s(req(&m, raw, 4)?), src_ip: Out::s(req(&m, raw, 10)?),
            mitre_hint: Out::s("T1557.002"),
            details: vec![d("mac", Out::s(req(&m, raw, 9)?)), d("claimed_ip", Out::s(req(&m, raw, 10)?)),
                          d("port", Out::s(req(&m, raw, 7)?)), d("vlan", Out::Int(int(req(&m, raw, 8)?)?)),
                          d("count", Out::Int(int(req(&m, raw, 5)?)?))],
            ..Fields::default()
        };
        return Ok(Some(event(raw, ts, "network", "cisco", "arp", "arp_inspection_violation", f)));
    }
    Ok(None)
}

// --------------------------------------------------------------- Windows

/// `str(value)` for the JSON values Python would turn into text we can
/// reproduce; anything else defers.
fn py_str(v: Option<&Json>, dflt: &str) -> R<String> {
    match v {
        None => Ok(dflt.to_string()),
        Some(Json::Str(_, Some(s))) => Ok(s.clone()),
        Some(Json::Null) => Ok("None".into()),
        Some(Json::Bool(b)) => Ok(if *b { "True" } else { "False" }.into()),
        Some(Json::Num(t, true)) => int(t),
        _ => Err(Defer),
    }
}

/// `data.get(key)` passed through unchanged.
fn pass(v: Option<&Json>, dflt: Out) -> Out {
    v.map(|j| Out::Raw(j.raw())).unwrap_or(dflt)
}

/// `int(value)` for a JSON value.
fn py_int_value(v: &Json) -> R<String> {
    match v {
        Json::Num(t, true) => int(t),
        Json::Str(_, Some(s)) => int(s),
        Json::Bool(b) => Ok(if *b { "1" } else { "0" }.into()),
        _ => Err(Defer),
    }
}

/// `strptime(s, "%Y-%m-%dT%H:%M:%S.%fZ")` in its strict form.
pub(crate) fn strict_win_time(s: &str) -> R<Instant> {
    let b = s.as_bytes();
    let n = b.len();
    if !(22..=27).contains(&n) || b[n - 1] != b'Z' || b[19] != b'.' {
        return Err(Defer);
    }
    strict_date_time(&s[0..10], &s[11..19]).and_then(|base| {
        if b[10] != b'T' {
            return Err(Defer);
        }
        let frac = &s[20..n - 1];
        if frac.is_empty() || frac.len() > 6 || !py::isdigit(frac) {
            return Err(Defer);
        }
        let us: i64 = format!("{frac:0<6}").parse().map_err(|_| Defer)?;
        Ok(Instant { micros: base.micros + us })
    })
}

fn lower_last(s: &str, sep: char) -> String {
    s.rsplit(sep).next().unwrap_or("").to_ascii_lowercase()
}

fn parse_windows(raw: &str, _now: Instant) -> Parsed {
    let doc = Reader::parse(raw).map_err(|_| Defer)?;
    let win = match &doc {
        Json::Obj(..) => match doc.get("winlog") {
            Some(w) => w,
            None => return Ok(None),          // KeyError -> None
        },
        _ => return Ok(None),                 // TypeError -> None
    };
    if !win.is_obj() {
        return Err(Defer);                    // AttributeError escapes in Python
    }
    let empty = Json::Obj("{}", Vec::new());
    let data = win.get("event_data").unwrap_or(&empty);
    let ts = match doc.get("@timestamp") {
        None => return Ok(None),
        Some(Json::Str(_, Some(s))) => strict_win_time(s)?,
        Some(Json::Str(_, None)) => return Err(Defer),
        Some(_) => return Ok(None),           // strptime(non-str) -> TypeError -> None
    };
    if !data.is_obj() {
        return Err(Defer);
    }
    let eid = py_int_value(win.get("event_id").unwrap_or(&Json::Num("0", true)))?;
    let host = py_str(win.get("computer_name"), "")?;
    let host = host.split('.').next().unwrap_or("").to_ascii_lowercase();
    let labels: Vec<(String, Out)> = match doc.get("labels") {
        None => Vec::new(),
        Some(l) if !l.truthy() => Vec::new(),
        Some(Json::Obj(_, entries)) => {
            let mut out = Vec::new();
            for (k, v) in entries {
                set_label(&mut out, k.clone().ok_or(Defer)?, Out::Raw(v.raw()));
            }
            out
        }
        Some(_) => return Err(Defer),
    };
    let ip = data.get("IpAddress");
    let src_ip = match ip {
        Some(Json::Str(_, Some(s))) if !s.is_empty() && ipv4().match_start(s).is_some() => Out::s(s),
        Some(Json::Str(_, None)) => return Err(Defer),
        _ => Out::Null,
    };
    let get = |k: &str| data.get(k);
    let base = |f: Fields| Fields { hostname: Out::s(&host), labels: labels.clone(), src_ip: src_ip.clone(), ..f };
    let eid_out = || d("event_id", Out::Int(eid.clone()));
    let e = |category: &str, action: &str, f: Fields| Ok(Some(event(raw, ts, "windows", "microsoft", category, action, base(f))));
    match eid.as_str() {
        "4624" | "4625" => {
            let ok = eid == "4624";
            let logon_type = match get("LogonType") {
                Some(v) if v.truthy() => py_int_value(v)?,
                _ => "0".into(),
            };
            e("authentication", if ok { "logon_success" } else { "logon_failure" }, Fields {
                outcome: Some(if ok { "success" } else { "failure" }),
                user: pass(get("TargetUserName"), Out::Null),
                mitre_hint: if ok { Out::Null } else { Out::s("T1110") },
                details: vec![eid_out(), d("logon_type", Out::Int(logon_type)), d("status", pass(get("Status"), Out::s("")))],
                ..Fields::default()
            })
        }
        "4769" => {
            let etype = py_str(get("TicketEncryptionType"), "")?.to_ascii_lowercase();
            let user = py_str(get("TargetUserName"), "")?;
            let rc4 = etype == "0x17";
            e("kerberos", "service_ticket_request", Fields {
                outcome: Some("success"),
                user: Out::s(user.split('@').next().unwrap_or("")),
                mitre_hint: if rc4 { Out::s("T1558.003") } else { Out::Null },
                details: vec![eid_out(), d("service", pass(get("ServiceName"), Out::s(""))), d("encryption", Out::Str(etype)),
                              d("rc4", Out::Bool(rc4))],
                ..Fields::default()
            })
        }
        "4688" => e("process", "process_created", Fields {
            outcome: Some("success"),
            user: pass(get("SubjectUserName"), Out::Null),
            process: Out::Str(lower_last(&py_str(get("NewProcessName"), "")?, '\\')),
            details: vec![eid_out(), d("command_line", pass(get("CommandLine"), Out::s(""))),
                          d("parent", Out::Str(lower_last(&py_str(get("ParentProcessName"), "")?, '\\')))],
            ..Fields::default()
        }),
        "19" | "20" | "21" => {
            let action = match eid.as_str() { "19" => "wmi_filter", "20" => "wmi_consumer", _ => "wmi_binding" };
            let name = match get("Name") {
                Some(v) if v.truthy() => Out::Raw(v.raw()),
                _ => pass(get("Consumer"), Out::s("")),
            };
            e("persistence", action, Fields {
                outcome: Some("success"), user: pass(get("User"), Out::Null), mitre_hint: Out::s("T1546.003"),
                details: vec![eid_out(), d("name", name)],
                ..Fields::default()
            })
        }
        "13" => {
            let key = py_str(get("TargetObject"), "")?;
            let run_key = key.to_ascii_lowercase().contains("currentversion\\run");
            e(if run_key { "persistence" } else { "system" }, "registry_value_set", Fields {
                outcome: Some("success"), user: pass(get("User"), Out::Null),
                process: Out::Str(lower_last(&py_str(get("Image"), "")?, '\\')),
                mitre_hint: if run_key { Out::s("T1547.001") } else { Out::Null },
                details: vec![eid_out(), d("key", Out::Str(key)), d("value", pass(get("Details"), Out::s("")))],
                ..Fields::default()
            })
        }
        _ => e("system", &format!("event_{eid}"), Fields { details: vec![eid_out()], ..Fields::default() }),
    }
}

// ----------------------------------------------------------------- Linux

fn parse_linux(raw: &str, now: Instant) -> Parsed {
    if let Some(a) = audit_re().search(raw) {
        let (host, body) = (req(&a, raw, 1)?, req(&a, raw, 4)?);
        let t: f64 = req(&a, raw, 3)?.parse().map_err(|_| Defer)?;
        let ts = Instant::from_float_timestamp(t).ok_or(Defer)?;
        let kv = key_values(body);
        let get = |k: &str| kv_get(&kv, k);
        let key = get("key").unwrap_or("");
        let uid = || -> R<Out> { Ok(Out::Int(match get("uid") { Some(v) => int(v)?, None => "-1".into() })) };
        let comm = Out::opt(get("comm"));
        if key == "cron_persist" || key == "systemd_persist" {
            let f = Fields {
                outcome: Some("success"), hostname: Out::s(host), process: comm,
                mitre_hint: Out::s(if key == "cron_persist" { "T1053.003" } else { "T1543.002" }),
                details: vec![d("path", Out::s(get("path").unwrap_or(""))), d("uid", uid()?), d("exe", Out::s(get("exe").unwrap_or("")))],
                ..Fields::default()
            };
            return Ok(Some(event(raw, ts, "linux", "linux", "persistence", key, f)));
        }
        if key == "outbound_conn" {
            let port = match get("dport") { Some(p) if py::isdigit(p) => Some(int(p)?), _ => None };
            let rare = port.as_deref().is_none_or(|p| !common_port(p));
            let from_shell = matches!(get("comm"), Some("bash") | Some("sh") | Some("python3") | Some("nc") | Some("perl"));
            let f = Fields {
                outcome: Some("success"), hostname: Out::s(host), process: comm, dst_ip: Out::opt(get("daddr")),
                dst_port: port.map(Out::Int).unwrap_or(Out::Null), mitre_hint: Out::s("T1071"),
                details: vec![d("exe", Out::s(get("exe").unwrap_or(""))), d("uid", uid()?), d("rare_port", Out::Bool(rare)),
                              d("from_shell", Out::Bool(from_shell))],
                ..Fields::default()
            };
            return Ok(Some(event(raw, ts, "linux", "linux", "network", "outbound_connection", f)));
        }
        let action = if key.is_empty() { format!("audit_{}", req(&a, raw, 2)?.to_ascii_lowercase()) } else { format!("audit_{key}") };
        let f = Fields { hostname: Out::s(host), process: comm, ..Fields::default() };
        return Ok(Some(event(raw, ts, "linux", "linux", "system", &action, f)));
    }
    let Some(m) = syslog_re().match_start(raw) else { return Ok(None) };
    let ts = py::syslog_time(req(&m, raw, 1)?, req(&m, raw, 2)?, req(&m, raw, 3)?, None, now).ok_or(Defer)?;
    let (host, prog, text) = (req(&m, raw, 4)?, req(&m, raw, 5)?, req(&m, raw, 7)?);
    if prog == "sshd" {
        if let Some(s) = ssh_re().search(text) {
            let ok = req(&s, text, 1)? == "Accepted";
            let f = Fields {
                outcome: Some(if ok { "success" } else { "failure" }), hostname: Out::s(host), user: Out::s(req(&s, text, 3)?),
                src_ip: Out::s(req(&s, text, 4)?), process: Out::s("sshd"),
                mitre_hint: if ok { Out::Null } else { Out::s("T1110") },
                details: vec![d("method", Out::s(req(&s, text, 2)?)), d("logon_type", Out::int(10))],
                ..Fields::default()
            };
            return Ok(Some(event(raw, ts, "linux", "linux", "authentication", if ok { "logon_success" } else { "logon_failure" }, f)));
        }
    }
    if prog == "sudo" {
        if let Some(s) = sudo_re().search(text) {
            let command = req(&s, text, 3)?;
            let shell = shell_re().is_match(command);
            let target = req(&s, text, 2)?;
            let f = Fields {
                outcome: Some("success"), hostname: Out::s(host), user: Out::s(req(&s, text, 1)?), process: Out::s("sudo"),
                mitre_hint: if shell { Out::s("T1548.003") } else { Out::Null },
                details: vec![d("target_user", Out::s(target)), d("command", Out::s(py::head(command, 200))),
                              d("root_shell", Out::Bool(shell && target == "root"))],
                ..Fields::default()
            };
            return Ok(Some(event(raw, ts, "linux", "linux", "privilege", "sudo_command", f)));
        }
    }
    if prog == "CRON" {
        let f = Fields { outcome: Some("success"), hostname: Out::s(host), process: Out::s("cron"),
                         details: vec![d("text", Out::s(py::head(text, 160)))], ..Fields::default() };
        return Ok(Some(event(raw, ts, "linux", "linux", "system", "cron_job_run", f)));
    }
    let f = Fields { hostname: Out::s(host), process: Out::s(prog), details: vec![d("text", Out::s(py::head(text, 160)))], ..Fields::default() };
    Ok(Some(event(raw, ts, "linux", "linux", "system", &format!("syslog_{}", prog.to_ascii_lowercase()), f)))
}

// ----------------------------------------------------------------- nginx

fn parse_nginx(raw: &str, now: Instant) -> Parsed {
    let Some(m) = nginx_re().match_start(raw) else { return Ok(None) };
    let ts = py::syslog_time(req(&m, raw, 3)?, req(&m, raw, 2)?, req(&m, raw, 5)?, Some(req(&m, raw, 4)?), now).ok_or(Defer)?;
    let status = int(req(&m, raw, 8)?)?;
    let failed = py::small(&status).ok_or(Defer)? >= 400;
    let f = Fields {
        outcome: Some(if failed { "failure" } else { "success" }), src_ip: Out::s(req(&m, raw, 1)?),
        hostname: Out::s(g(&m, raw, 11).filter(|h| !h.is_empty()).unwrap_or("web01")), dst_port: Out::int(443),
        details: vec![d("method", Out::s(req(&m, raw, 6)?)), d("url", Out::s(req(&m, raw, 7)?)), d("status", Out::Int(status)),
                      d("bytes", Out::Int(int(req(&m, raw, 9)?)?)), d("user_agent", Out::s(req(&m, raw, 10)?))],
        ..Fields::default()
    };
    Ok(Some(event(raw, ts, "web", "nginx", "web", "http_request", f)))
}

// ------------------------------------------------------------------ entry

/// Append the `raw_log` key that `Outcome::Event` leaves out.
pub fn with_raw_log(event: &str, raw: &str) -> String {
    let mut s = String::with_capacity(event.len() + raw.len() + 16);
    s.push_str(&event[..event.len() - 1]);
    s.push_str(",\"raw_log\":");
    crate::json::write_str(&mut s, raw);
    s.push('}');
    s
}

/// Parse one raw line (already `rstrip("\r\n")`-ed by the caller) of the
/// given source type.
pub fn parse(source_type: &str, raw: &str) -> Outcome {
    parse_at(source_type, raw, Instant::now())
}

pub fn parse_at(source_type: &str, raw: &str, now: Instant) -> Outcome {
    if !raw.is_ascii() {
        return Outcome::Defer;
    }
    let result = match source_type {
        "fortigate" => parse_fortigate(raw, now),
        "cisco" => parse_cisco(raw, now),
        "windows" => parse_windows(raw, now),
        "linux" => parse_linux(raw, now),
        "nginx" => parse_nginx(raw, now),
        _ => Err(Defer),
    };
    match result {
        Ok(Some(e)) => Outcome::Event(e),
        Ok(None) => Outcome::NoMatch,
        Err(Defer) => Outcome::Defer,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ev(src: &str, raw: &str) -> String {
        match parse_at(src, raw, Instant::from_parts(2026, 12, 29, 12, 0, 0, 0).unwrap()) {
            Outcome::Event(e) => with_raw_log(&e, raw),
            Outcome::NoMatch => "NOMATCH".into(),
            Outcome::Defer => "DEFER".into(),
        }
    }

    #[test]
    fn fortigate_traffic() {
        let e = ev("fortigate", r#"<189>date=2026-12-29 time=10:00:00 devname="fw-edge01" eventtime=1767002400000 type="traffic" srcip=203.0.113.9 dstip=10.0.2.10 dstport=443 action="accept" sentbyte=300 rcvdbyte=12 url="/x""#);
        assert!(e.contains(r#""action":"connection_allowed""#), "{e}");
        assert!(e.contains(r#""dst_port":443"#));
        assert!(e.contains(r#""timestamp_utc":"2025-12-29T10:00:00.000Z""#), "{e}");
    }

    #[test]
    fn nomatch_and_defer() {
        assert_eq!(ev("nginx", "garbage"), "NOMATCH");
        assert_eq!(ev("nginx", "caf\u{e9}"), "DEFER");
    }
}
