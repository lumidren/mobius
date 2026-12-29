//! Mobius core: the hot, hostile-input paths of the platform in Rust.
//!
//! * `parse`  - the five vendor log parsers (every event goes through here)
//! * `waf`    - the lab perimeter's signature and virtual-patch decisions
//! * `rules`  - the deterministic correlation rules of the SOC
//! * `regex`  - a linear-time regex engine with Python `re` semantics
//! * `json`   - JSON that round-trips with Python's `json` module
//! * `proto`  - the framed stdin/stdout protocol the Python bridge speaks
//! * `gateway` - the HTTP front door: strict parsing, static files, API proxy
//! * `pdf`    - text of uploaded PDFs, with a zip-bomb budget (`inflate`)
//!
//! The crate forbids `unsafe` code and has no dependencies. Anything outside
//! the proven scope is answered with "defer", and Python handles it.

#![forbid(unsafe_code)]

pub mod gateway;
pub mod inflate;
pub mod json;
pub mod parse;
pub mod pdf;
pub mod proto;
pub mod py;
pub mod regex;
pub mod rules;
pub mod sha256;
pub mod waf;
