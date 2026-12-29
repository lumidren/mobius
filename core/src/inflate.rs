//! DEFLATE (RFC 1951) and zlib (RFC 1950) decompression with a hard limit
//! on the output size.
//!
//! An uploaded PDF is attacker-controlled. A few kilobytes of crafted
//! FlateDecode data can expand to gigabytes (a "zip bomb"); every caller
//! here passes a budget, and decompression stops with `TooLarge` the moment
//! it would be exceeded.
//!
//! Outcomes mirror Python's `zlib.decompressobj(wbits).decompress(data)`:
//! `Ok(bytes)` for a complete or cleanly truncated stream (Python returns
//! what it has), `Err(Invalid)` where zlib raises.

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Error {
    /// zlib would raise `zlib.error`.
    Invalid,
    /// The output would exceed the caller's budget.
    TooLarge,
}

struct Bits<'a> {
    data: &'a [u8],
    pos: usize,
    bit: u32,
    nbits: u32,
}

/// Input ran out in the middle of the stream (Python: partial output, no error).
struct Truncated;

impl<'a> Bits<'a> {
    fn need(&mut self, n: u32) -> Result<(), Truncated> {
        while self.nbits < n {
            let b = *self.data.get(self.pos).ok_or(Truncated)?;
            self.pos += 1;
            self.bit |= (b as u32) << self.nbits;
            self.nbits += 8;
        }
        Ok(())
    }
    fn take(&mut self, n: u32) -> Result<u32, Truncated> {
        if n == 0 {
            return Ok(0);
        }
        self.need(n)?;
        let v = self.bit & ((1u32 << n) - 1);
        self.bit >>= n;
        self.nbits -= n;
        Ok(v)
    }
    fn align(&mut self) {
        let drop = self.nbits % 8;
        self.bit >>= drop;
        self.nbits -= drop;
    }
}

/// Canonical Huffman decoding table (counts per length + symbols in order).
struct Huffman {
    counts: [u16; 16],
    symbols: Vec<u16>,
}

impl Huffman {
    fn new(lengths: &[u8]) -> Result<Huffman, Error> {
        let mut counts = [0u16; 16];
        for &l in lengths {
            counts[l as usize] += 1;
        }
        counts[0] = 0;
        // Over-subscribed code sets are invalid; incomplete ones are allowed
        // (zlib accepts a single-code distance tree, for instance).
        let mut left: i32 = 1;
        for &c in &counts[1..] {
            left = left * 2 - c as i32;
            if left < 0 {
                return Err(Error::Invalid);
            }
        }
        let mut offs = [0u16; 16];
        for i in 1..15 {
            offs[i + 1] = offs[i] + counts[i];
        }
        let mut symbols = vec![0u16; lengths.len()];
        for (sym, &l) in lengths.iter().enumerate() {
            if l != 0 {
                symbols[offs[l as usize] as usize] = sym as u16;
                offs[l as usize] += 1;
            }
        }
        Ok(Huffman { counts, symbols })
    }

    fn decode(&self, bits: &mut Bits) -> Result<Result<u16, Error>, Truncated> {
        let (mut code, mut first, mut index) = (0i32, 0i32, 0i32);
        for len in 1..16 {
            code |= bits.take(1)? as i32;
            let count = self.counts[len] as i32;
            if code - count < first {
                return Ok(Ok(self.symbols[(index + (code - first)) as usize]));
            }
            index += count;
            first += count;
            first <<= 1;
            code <<= 1;
        }
        Ok(Err(Error::Invalid))
    }
}

const LEN_BASE: [u16; 29] = [3, 4, 5, 6, 7, 8, 9, 10, 11, 13, 15, 17, 19, 23, 27, 31, 35, 43, 51, 59, 67, 83, 99, 115, 131, 163, 195, 227, 258];
const LEN_EXTRA: [u8; 29] = [0, 0, 0, 0, 0, 0, 0, 0, 1, 1, 1, 1, 2, 2, 2, 2, 3, 3, 3, 3, 4, 4, 4, 4, 5, 5, 5, 5, 0];
const DIST_BASE: [u16; 30] = [1, 2, 3, 4, 5, 7, 9, 13, 17, 25, 33, 49, 65, 97, 129, 193, 257, 385, 513, 769, 1025, 1537, 2049, 3073,
                              4097, 6145, 8193, 12289, 16385, 24577];
const DIST_EXTRA: [u8; 30] = [0, 0, 0, 0, 1, 1, 2, 2, 3, 3, 4, 4, 5, 5, 6, 6, 7, 7, 8, 8, 9, 9, 10, 10, 11, 11, 12, 12, 13, 13];

enum Step {
    More,
    Final,
}

fn push(out: &mut Vec<u8>, b: u8, limit: usize) -> Result<(), Error> {
    if out.len() >= limit {
        return Err(Error::TooLarge);
    }
    out.push(b);
    Ok(())
}

fn codes(bits: &mut Bits, out: &mut Vec<u8>, lit: &Huffman, dist: &Huffman, limit: usize) -> Result<Result<(), Error>, Truncated> {
    loop {
        let sym = match lit.decode(bits)? {
            Ok(s) => s,
            Err(e) => return Ok(Err(e)),
        };
        match sym {
            0..=255 => {
                if let Err(e) = push(out, sym as u8, limit) {
                    return Ok(Err(e));
                }
            }
            256 => return Ok(Ok(())),
            257..=285 => {
                let i = (sym - 257) as usize;
                let len = LEN_BASE[i] as usize + bits.take(LEN_EXTRA[i] as u32)? as usize;
                let d = match dist.decode(bits)? {
                    Ok(d) if (d as usize) < 30 => d as usize,
                    _ => return Ok(Err(Error::Invalid)),
                };
                let distance = DIST_BASE[d] as usize + bits.take(DIST_EXTRA[d] as u32)? as usize;
                if distance > out.len() {
                    return Ok(Err(Error::Invalid)); // "invalid distance too far back"
                }
                if out.len() + len > limit {
                    return Ok(Err(Error::TooLarge));
                }
                let start = out.len() - distance;
                for k in 0..len {
                    let b = out[start + k];
                    out.push(b);
                }
            }
            _ => return Ok(Err(Error::Invalid)),
        }
    }
}

fn block(bits: &mut Bits, out: &mut Vec<u8>, limit: usize) -> Result<Result<Step, Error>, Truncated> {
    let last = bits.take(1)? == 1;
    let kind = bits.take(2)?;
    let done = |r: Result<(), Error>| r.map(|_| if last { Step::Final } else { Step::More });
    match kind {
        0 => {
            bits.align();
            let len = bits.take(16)?;
            let nlen = bits.take(16)?;
            if len != !nlen & 0xffff {
                return Ok(Err(Error::Invalid));
            }
            for _ in 0..len {
                let b = bits.take(8)? as u8;
                if let Err(e) = push(out, b, limit) {
                    return Ok(Err(e));
                }
            }
            Ok(done(Ok(())))
        }
        1 => {
            let mut l = [0u8; 288];
            l[..144].fill(8);
            l[144..256].fill(9);
            l[256..280].fill(7);
            l[280..].fill(8);
            let lit = Huffman::new(&l).map_err(|_| Truncated);
            let dist = Huffman::new(&[5u8; 30]).map_err(|_| Truncated);
            match (lit, dist) {
                (Ok(lit), Ok(dist)) => Ok(done(codes(bits, out, &lit, &dist, limit)?)),
                _ => Ok(Err(Error::Invalid)),
            }
        }
        2 => {
            let nlen = bits.take(5)? as usize + 257;
            let ndist = bits.take(5)? as usize + 1;
            let ncode = bits.take(4)? as usize + 4;
            if nlen > 286 || ndist > 30 {
                return Ok(Err(Error::Invalid));
            }
            const ORDER: [usize; 19] = [16, 17, 18, 0, 8, 7, 9, 6, 10, 5, 11, 4, 12, 3, 13, 2, 14, 1, 15];
            let mut cl = [0u8; 19];
            for &o in ORDER.iter().take(ncode) {
                cl[o] = bits.take(3)? as u8;
            }
            let Ok(clh) = Huffman::new(&cl) else { return Ok(Err(Error::Invalid)) };
            let mut lengths = vec![0u8; nlen + ndist];
            let mut i = 0;
            while i < nlen + ndist {
                let sym = match clh.decode(bits)? {
                    Ok(s) => s,
                    Err(e) => return Ok(Err(e)),
                };
                let (value, repeat) = match sym {
                    0..=15 => (sym as u8, 1),
                    16 => {
                        if i == 0 {
                            return Ok(Err(Error::Invalid));
                        }
                        (lengths[i - 1], 3 + bits.take(2)? as usize)
                    }
                    17 => (0, 3 + bits.take(3)? as usize),
                    _ => (0, 11 + bits.take(7)? as usize),
                };
                if i + repeat > nlen + ndist {
                    return Ok(Err(Error::Invalid));
                }
                lengths[i..i + repeat].fill(value);
                i += repeat;
            }
            if lengths[256] == 0 {
                return Ok(Err(Error::Invalid)); // no end-of-block code
            }
            let (Ok(lit), Ok(dist)) = (Huffman::new(&lengths[..nlen]), Huffman::new(&lengths[nlen..])) else {
                return Ok(Err(Error::Invalid));
            };
            Ok(done(codes(bits, out, &lit, &dist, limit)?))
        }
        _ => Ok(Err(Error::Invalid)),
    }
}

/// Raw DEFLATE. Returns the output and the number of input bytes used.
fn deflate(data: &[u8], limit: usize) -> Result<(Vec<u8>, usize, bool), Error> {
    let mut bits = Bits { data, pos: 0, bit: 0, nbits: 0 };
    let mut out = Vec::new();
    loop {
        match block(&mut bits, &mut out, limit) {
            Err(Truncated) => return Ok((out, bits.pos, false)),
            Ok(Err(e)) => return Err(e),
            Ok(Ok(Step::More)) => continue,
            Ok(Ok(Step::Final)) => return Ok((out, bits.pos, true)),
        }
    }
}

fn adler32(data: &[u8]) -> u32 {
    let (mut a, mut b) = (1u32, 0u32);
    for chunk in data.chunks(5552) {
        for &x in chunk {
            a += x as u32;
            b += a;
        }
        a %= 65521;
        b %= 65521;
    }
    (b << 16) | a
}

/// `zlib.decompressobj(15).decompress(data)` with an output budget.
pub fn zlib(data: &[u8], limit: usize) -> Result<Vec<u8>, Error> {
    if data.len() < 2 {
        return Ok(Vec::new()); // Python: not enough input yet, no output, no error
    }
    let (cmf, flg) = (data[0], data[1]);
    if cmf & 0x0f != 8 || (cmf >> 4) > 7 || !((cmf as u16) << 8 | flg as u16).is_multiple_of(31) {
        return Err(Error::Invalid);
    }
    if flg & 0x20 != 0 {
        return Err(Error::Invalid); // preset dictionary: zlib needs one we never have
    }
    let (out, used, finished) = deflate(&data[2..], limit)?;
    if finished {
        let tail = &data[2 + used..];
        if tail.len() >= 4 {
            let want = u32::from_be_bytes([tail[0], tail[1], tail[2], tail[3]]);
            if want != adler32(&out) {
                return Err(Error::Invalid);
            }
        }
    }
    Ok(out)
}

/// `zlib.decompressobj(-15).decompress(data)` with an output budget.
pub fn raw(data: &[u8], limit: usize) -> Result<Vec<u8>, Error> {
    deflate(data, limit).map(|(out, _, _)| out)
}

#[cfg(test)]
mod tests {
    use super::*;

    // zlib.compress(b"hello hello hello hello"), from Python.
    const HELLO: [u8; 16] = [0x78, 0x9c, 0xcb, 0x48, 0xcd, 0xc9, 0xc9, 0x57, 0xc8, 0x40, 0x27, 0x01, 0x68, 0x03, 0x08, 0xb1];

    #[test]
    fn matches_python_zlib() {
        assert_eq!(zlib(&HELLO, 1000).unwrap(), b"hello hello hello hello");
        assert_eq!(zlib(&HELLO, 5), Err(Error::TooLarge));
        assert_eq!(zlib(&HELLO[..8], 1000).unwrap(), b"hello");          // truncated: partial output, like Python
        assert_eq!(zlib(b"\x78\x9c\xff\xff", 100), Err(Error::Invalid)); // invalid block type
        assert_eq!(zlib(b"nope", 100), Err(Error::Invalid));               // incorrect header check
        assert_eq!(zlib(b"x", 100).unwrap(), b"");
        let mut bad = HELLO;
        bad[15] ^= 1;
        assert_eq!(zlib(&bad, 1000), Err(Error::Invalid));                 // incorrect data check
    }

    #[test]
    fn stored_block() {
        let data = [0x01, 0x03, 0x00, 0xfc, 0xff, b'a', b'b', b'c'];
        assert_eq!(raw(&data, 10).unwrap(), b"abc");
    }
}
