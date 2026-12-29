//! `mobius-core`
//!
//!     mobius-core                 serve the framed protocol on stdin/stdout (the Python bridge)
//!     mobius-core gateway --listen HOST:PORT --upstream HOST:PORT --web DIR
//!                                 the HTTP front door of the console port
//!     mobius-core --version

#![forbid(unsafe_code)]

use std::io::{self, BufReader, BufWriter};
use std::path::PathBuf;

fn arg(args: &[String], name: &str) -> Option<String> {
    args.iter().position(|a| a == name).and_then(|i| args.get(i + 1)).cloned()
}

fn main() {
    let args: Vec<String> = std::env::args().collect();
    if args.iter().any(|a| a == "--version") {
        println!("mobius-core {}", env!("CARGO_PKG_VERSION"));
        return;
    }
    if args.get(1).map(String::as_str) == Some("gateway") {
        let (Some(listen), Some(upstream), Some(web)) = (arg(&args, "--listen"), arg(&args, "--upstream"), arg(&args, "--web")) else {
            eprintln!("usage: mobius-core gateway --listen HOST:PORT --upstream HOST:PORT --web DIR");
            std::process::exit(2);
        };
        let cfg = mobius_core::gateway::Config { upstream, web: PathBuf::from(web) };
        if let Err(e) = mobius_core::gateway::run(&listen, cfg) {
            eprintln!("mobius-core gateway: {e}");
            std::process::exit(1);
        }
        return;
    }
    let stdin = io::stdin();
    let stdout = io::stdout();
    let mut input = BufReader::with_capacity(1 << 16, stdin.lock());
    let mut output = BufWriter::with_capacity(1 << 16, stdout.lock());
    if let Err(e) = mobius_core::proto::serve(&mut input, &mut output) {
        eprintln!("mobius-core: {e}");
        std::process::exit(1);
    }
}
