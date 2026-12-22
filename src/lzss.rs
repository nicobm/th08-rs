#![deny(
    clippy::disallowed_methods,
    clippy::disallowed_types,
    clippy::disallowed_macros
)]

//! LZSS codec: decompressor (Lzss_Decompress 0x4740E0) and encoder for the archive, replay and score writers.

use std::collections::HashMap;

struct Bits<'a> {
    data: &'a [u8],
    pos: usize,
    mask: u8,
    cur: u8,
}

impl Bits<'_> {
    fn bit(&mut self) -> u32 {
        if self.mask == 0x80 {
            self.cur = self.data.get(self.pos).copied().unwrap_or(0);
            self.pos += 1;
        }
        let b = u32::from(self.cur & self.mask != 0);
        self.mask >>= 1;
        if self.mask == 0 {
            self.mask = 0x80;
        }
        b
    }

    fn bits(&mut self, n: u32) -> u32 {
        (0..n).fold(0, |a, _| (a << 1) | self.bit())
    }
}

// Lzss_Decompress 0x4740E0: 0x2000-byte dictionary, cursor starts at 1, 13-bit offset / 4-bit length+3.
// The original never re-clears its global dictionary; clearing it per call is byte-exact.
pub fn lzss_decompress(input: &[u8], size_hint: usize) -> Vec<u8> {
    let mut ring = [0u8; 0x2000];
    let mut rp = 1usize;
    // One input bit yields at most one output byte, so the hint from a length field is capped by that.
    let mut out = Vec::with_capacity(size_hint.min(input.len().saturating_mul(8)));
    let mut bs = Bits {
        data: input,
        pos: 0,
        mask: 0x80,
        cur: 0,
    };
    loop {
        // Past the end the spec reads 0 bits, i.e. a 0 flag and offset 0 = end of stream; stopping here is equivalent.
        if bs.pos > input.len() {
            break;
        }
        if bs.bit() != 0 {
            let c = bs.bits(8) as u8;
            out.push(c);
            ring[rp] = c;
            rp = (rp + 1) & 0x1fff;
        } else {
            let p = bs.bits(13) as usize;
            if p == 0 {
                break;
            }
            let l = bs.bits(4) as usize + 3;
            for i in 0..l {
                let c = ring[(p + i) & 0x1fff];
                out.push(c);
                ring[rp] = c;
                rp = (rp + 1) & 0x1fff;
            }
        }
    }
    out
}

struct BitWriter {
    out: Vec<u8>,
    cur: u8,
    mask: u8,
}

impl BitWriter {
    fn bits(&mut self, v: u32, n: u32) {
        for i in (0..n).rev() {
            if v >> i & 1 != 0 {
                self.cur |= self.mask;
            }
            self.mask >>= 1;
            if self.mask == 0 {
                self.out.push(self.cur);
                (self.cur, self.mask) = (0, 0x80);
            }
        }
    }
}

// LZSS encoder producing streams `lzss_decompress` reads back (greedy, hash chains over 3-byte prefixes).
// Any valid stream is compatible with the decoder; byte-identical output is not required.
pub fn lzss_compress(input: &[u8]) -> Vec<u8> {
    const WINDOW: usize = 0x2000 - 18;
    let mut w = BitWriter {
        out: Vec::new(),
        cur: 0,
        mask: 0x80,
    };
    let key =
        |i: usize| (input[i] as usize) << 16 | (input[i + 1] as usize) << 8 | input[i + 2] as usize;
    let mut head: HashMap<usize, Vec<usize>> = HashMap::new();
    let mut i = 0;
    while i < input.len() {
        let mut best = (0, 0);
        if i + 3 <= input.len()
            && let Some(c) = head.get(&key(i))
        {
            for &j in c.iter().rev() {
                if i - j > WINDOW {
                    break;
                }
                // Offset 0 is the end marker, so a match at dictionary position 0 cannot be coded.
                if (j + 1) & 0x1fff == 0 {
                    continue;
                }
                let n = (0..18.min(input.len() - i))
                    .take_while(|&k| input[j + k] == input[i + k])
                    .count();
                if n > best.1 {
                    best = (j, n);
                    if n == 18 {
                        break;
                    }
                }
            }
        }
        let n = if best.1 >= 3 {
            w.bits(0, 1);
            w.bits(((best.0 + 1) & 0x1fff) as u32, 13);
            w.bits(best.1 as u32 - 3, 4);
            best.1
        } else {
            w.bits(1, 1);
            w.bits(u32::from(input[i]), 8);
            1
        };
        for k in i..i + n {
            if k + 3 <= input.len() {
                head.entry(key(k)).or_default().push(k);
            }
        }
        i += n;
    }
    w.bits(0, 1);
    w.bits(0, 13);
    if w.mask != 0x80 {
        w.out.push(w.cur);
    }
    w.out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lzss_round_trip() {
        let data: Vec<u8> = (0..8192u32)
            .map(|i| (i.wrapping_mul(31) >> 2) as u8)
            .collect();
        let compressed = lzss_compress(&data);
        assert_eq!(lzss_decompress(&compressed, data.len()), data);
        let out = lzss_decompress(&[0x80, 0x40, 0x00, 0x00], usize::MAX);
        assert!(out.capacity() <= 32);
    }
}

