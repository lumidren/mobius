//! Dependency-free fuzzing of the core.
//!
//! Three properties, each over many generated inputs:
//!   1. the two regex engines (memoised backtracker and Pike VM) agree on
//!      every match and every capture group, for every Mobius pattern;
//!   2. no parser panics on any input, valid or garbage;
//!   3. the protocol decoder never panics on malformed frames.
//!
//! The Python-side differential test (tools/core_diff.py) separately checks
//! that the core's answers equal Python's.
//!
//!     cargo test --release --test fuzz                  default iterations
//!     MOBIUS_FUZZ_ITERS=2000000 cargo test --release --test fuzz

use mobius_core::{parse, proto, regex::Regex, waf};

struct Rng(u64);

impl Rng {
    fn next(&mut self) -> u64 {
        // xorshift64*
        self.0 ^= self.0 >> 12;
        self.0 ^= self.0 << 25;
        self.0 ^= self.0 >> 27;
        self.0.wrapping_mul(0x2545_f491_4f6c_dd1d)
    }
    fn below(&mut self, n: usize) -> usize {
        (self.next() % n.max(1) as u64) as usize
    }
    fn pick<'a>(&mut self, items: &[&'a str]) -> &'a str {
        items[self.below(items.len())]
    }
}

fn iterations() -> usize {
    std::env::var("MOBIUS_FUZZ_ITERS").ok().and_then(|v| v.parse().ok()).unwrap_or(20_000)
}

const SEEDS: &[&str] = &[
    r#"<189>date=2026-12-29 time=10:00:00 devname="fw-edge01" eventtime=1767002400000 type="traffic" srcip=203.0.113.9 dstip=10.0.2.10 dstport=443 action="accept" sentbyte=300 rcvdbyte=12 url="/x" exercise_run_id="r1" attack_stage="recon""#,
    r#"<185>date=2026-12-29 time=10:00:00 devname="fw-edge01" type="utm" subtype="waf" srcip=1.2.3.4 url="/search?q=%27" msg="WAF-942100" httpmethod="GET""#,
    "Dec 29 2026 10:00:00 fw-core01 : %ASA-6-302013: Built outbound TCP connection 77 for inside:10.0.3.5/51515 (10.0.3.5/51515) to outside:198.51.100.7/4444 (198.51.100.7/4444)",
    "Dec 29 2026 10:00:00 fw-core01 : %ASA-4-106023: Deny tcp src outside:203.0.113.9/5555 dst inside:10.0.2.10/445 by access-group",
    "Dec 29 10:00:00 sw-access01 812: %SW_DAI-4-DHCP_SNOOPING_DENY: 3 Invalid ARPs (Res) on Gi1/0/7, vlan 20.([00aa.bbcc.ddee/10.0.0.1/ffff.ffff.ffff/10.0.0.9/10:00:00 UTC Dec 29 2026])",
    r#"{"@timestamp": "2026-12-29T10:00:00.123Z", "winlog": {"event_id": 4769, "computer_name": "DC01.corp.local", "event_data": {"TargetUserName": "svc@CORP", "ServiceName": "MSSQL", "TicketEncryptionType": "0x17", "IpAddress": "10.0.1.20"}}, "labels": {"exercise_run_id": "r9"}}"#,
    r#"{"@timestamp": "2026-12-29T10:00:00.5Z", "winlog": {"event_id": "13", "computer_name": "ws07", "event_data": {"TargetObject": "HKLM\\Software\\Microsoft\\Windows\\CurrentVersion\\Run\\x", "Image": "C:\\Windows\\a.exe"}}}"#,
    "node=web01 type=SYSCALL msg=audit(1767002400.250:812): arch=c000003e syscall=42 comm=\"bash\" exe=\"/bin/bash\" uid=1001 key=\"outbound_conn\" daddr=198.51.100.7 dport=4444",
    "Dec 29 10:00:00 web01 sshd[812]: Failed password for invalid user admin from 203.0.113.9 port 5555 ssh2",
    "Dec 29 10:00:00 web01 sudo:   alice : TTY=pts/0 ; PWD=/home/alice ; USER=root ; COMMAND=/bin/bash -i",
    r#"203.0.113.9 - - [29/Dec/2026:10:00:00 +0000] "GET /search?q=1'+OR+1=1-- HTTP/1.1" 200 512 "-" "curl/8" host=web01"#,
];

const FRAGMENTS: &[&str] = &["\"", "'", "=", " ", "\\", "\n", "\0", "9999999999999999999999", "-", "_", "{", "}", "[", "]", ":",
                             ",", "NaN", "1e999", "null", "\u{e9}", "%ASA-", "type=", "(", ")", "/", ".", "\u{1e}", "\u{1f}"];

fn mutate(rng: &mut Rng, s: &str) -> String {
    let mut out: Vec<char> = s.chars().collect();
    for _ in 0..1 + rng.below(4) {
        let pos = rng.below(out.len() + 1);
        match rng.below(5) {
            0 if pos < out.len() => {
                out.remove(pos);
            }
            1 => out.splice(pos..pos, rng.pick(FRAGMENTS).chars()).for_each(drop),
            2 if pos < out.len() => out[pos] = (32 + rng.below(95) as u8) as char,
            3 => {
                let cut = rng.below(out.len() + 1);
                out.truncate(cut.max(pos.min(out.len())));
            }
            _ => out.splice(pos..pos, rng.pick(SEEDS).chars().take(rng.below(60))).for_each(drop),
        }
    }
    out.into_iter().collect()
}

const PATTERNS: &[(&str, bool)] = &[
    (r#"(\w+)=("([^"]*)"|\S+)"#, false),
    (r"(\w{3}) (\d{1,2}) (\d{4}) (\d\d:\d\d:\d\d) (\S+) : %ASA-(\d)-(\d+): (.*)", false),
    (r"^(?:<\d+>)?(\w{3})\s+(\d{1,2}) (\d\d:\d\d:\d\d) (\S+) ([\w.-]+)(?:\[(\d+)\])?: (.*)$", false),
    (r"(Accepted|Failed) (\w+) for (?:invalid user )?(\S+) from ([\d.]+)", false),
    (r"^\s*(\S+) : .*USER=(\S+) ; COMMAND=(.*)$", false),
    (r"(^|/)(ba|z|da)?sh\b|pty\.spawn|/bin/su\b", false),
    (r"^\d{1,3}(\.\d{1,3}){3}$", false),
    (r#"[<>\"'`]|\bon\w+\s*=|javascript:"#, true),
    (r"'|--|/\*|;|\b(union|select|sleep|benchmark)\b", true),
    (r"^\s*(https?:)?//|^\s*%|\\", true),
    (r"(a*)*b|(x+x+)+y|(\d+)+$", false),
    (r"union\s+(all\s+)?select|\b(or|and)\s+\d+\s*=\s*\d+", true),
    (r"a{2,5}?b{,3}c{2,}", false),
];

#[test]
fn backtracker_and_pike_vm_agree() {
    let mut rng = Rng(0x4d6f_6269_7573);
    let compiled: Vec<Regex> = PATTERNS.iter().map(|(p, i)| Regex::with_flags(p, *i).unwrap()).collect();
    for _ in 0..iterations() / 4 {
        let seed = rng.pick(SEEDS);
        let text = mutate(&mut rng, seed);
        if !text.is_ascii() {
            continue;
        }
        for re in &compiled {
            let start = rng.below(text.len() + 1);
            for anchored in [false, true] {
                assert!(re.search_engines_agree(&text, start, anchored), "pattern {re:?}\ntext {text:?}");
            }
        }
    }
}

#[test]
fn parsers_never_panic() {
    let mut rng = Rng(0x7061_7273_6572);
    let sources = ["fortigate", "cisco", "windows", "linux", "nginx", "unknown"];
    for _ in 0..iterations() {
        let seed = rng.pick(SEEDS);
        let line = mutate(&mut rng, seed);
        let _ = parse::parse(rng.pick(&sources), &line);
    }
}

#[test]
fn waf_never_panics_and_is_linear() {
    let mut rng = Rng(0x7761_6621);
    let mut cache = waf::PatchCache::default();
    for _ in 0..iterations() / 10 {
        let (sa, sb) = (rng.pick(SEEDS), rng.pick(SEEDS));
        let a = mutate(&mut rng, sa);
        let b = mutate(&mut rng, sb);
        let _ = waf::first_signature(&[&a, &b]);
        let patches = [waf::Patch { id: "VP", path: rng.pick(&["^/x$", "/", "(", r"\d+"]), param: "*",
                                    pattern: PATTERNS[rng.below(PATTERNS.len())].0 }];
        let _ = cache.first_patch("/x", &[("q", &a)], &patches);
    }
    // Catastrophic for a backtracking engine without memoisation.
    let evil = "a".repeat(if cfg!(miri) { 300 } else { 20_000 }) + "!";
    let started = std::time::Instant::now();
    assert!(!Regex::new(r"^(a+)+$").unwrap().is_match(&evil));
    assert!(started.elapsed().as_secs() < 5);
}

#[test]
fn protocol_decoder_never_panics() {
    let mut rng = Rng(0x70_726f_746f);
    let mut core = proto::Core::default();
    for _ in 0..iterations() {
        let len = rng.below(64);
        let bytes: Vec<u8> = (0..len).map(|_| (rng.next() & 0xff) as u8).collect();
        let reply = core.handle(&bytes);
        assert!(!reply.is_empty());
    }
}

#[test]
fn http_parser_never_panics() {
    use mobius_core::gateway::read_request;
    let mut rng = Rng(0x6874_7470);
    let seeds = [
        "GET / HTTP/1.1\r\nHost: a\r\n\r\n",
        "POST /api/v1/blue/ingest HTTP/1.1\r\nContent-Type: application/json\r\nContent-Length: 5\r\n\r\n{\"a\"}",
        "GET /api/v1/health?x=1 HTTP/1.0\r\nConnection: keep-alive\r\n\r\n",
        "POST / HTTP/1.1\r\nTransfer-Encoding: chunked\r\nContent-Length: 3\r\n\r\nabc",
    ];
    for _ in 0..iterations() {
        let seed = seeds[rng.below(seeds.len())];
        let text = mutate(&mut rng, seed);
        let mut reader = std::io::BufReader::new(text.as_bytes());
        for _ in 0..3 {
            if read_request(&mut reader).is_err() {
                break;
            }
        }
    }
}

#[test]
fn pdf_reader_never_panics() {
    use mobius_core::{inflate, pdf};
    let mut rng = Rng(0x7064_6621);
    let page: &[u8] = b"%PDF-1.4\n1 0 obj<</Type/Catalog/Pages 2 0 R>>endobj\n2 0 obj<</Type/Pages/Kids[3 0 R]>>endobj\n\
3 0 obj<</Type/Page/Resources<</Font<</F1 5 0 R>>>>/Contents 4 0 R>>endobj\n4 0 obj<</Length 9>>stream\n\
BT /F1 12 Tf 72 700 Td (Hi \\(x\\) \\101) Tj [(a)-300(b)] TJ <4869> Tj ET\nendstream endobj\n\
5 0 obj<</ToUnicode 6 0 R>>endobj\n6 0 obj<<>>stream\n1 beginbfchar <48> <0048> endbfchar 1 beginbfrange <61> <62> <0061> endbfrange\nendstream endobj\n";
    let iters = iterations() / 20;
    for _ in 0..iters {
        let mut b = page.to_vec();
        for _ in 0..1 + rng.below(6) {
            if b.is_empty() {
                break;
            }
            let pos = rng.below(b.len());
            match rng.below(4) {
                0 => b[pos] = (rng.next() & 0xff) as u8,
                1 => {
                    b.truncate(pos.max(1));
                }
                2 => {
                    let frag: &[u8] = [&b"endobj"[..], b" 0 R", b"stream\n", b"(", b"\\", b"<<", b">>", b"999999999999999999"][rng.below(8)];
                    b.splice(pos..pos, frag.iter().copied());
                }
                _ => {
                    let end = (pos + rng.below(40)).min(b.len());
                    b.drain(pos..end);
                }
            }
        }
        let _ = pdf::extract_pages(&b);
        let _ = inflate::zlib(&b, 1 << 20);
        let _ = inflate::raw(&b[b.len() / 2..], 1 << 20);
    }
}
