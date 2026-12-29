//! `mobius-core`: serves the framed protocol on stdin/stdout.
//!
//!     mobius-core            serve (the Python bridge starts it this way)
//!     mobius-core --version  print the version and exit

#![forbid(unsafe_code)]

use std::io::{self, BufReader, BufWriter};

fn main() {
    if std::env::args().any(|a| a == "--version") {
        println!("mobius-core {}", env!("CARGO_PKG_VERSION"));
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
