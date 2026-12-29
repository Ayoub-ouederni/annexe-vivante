//! DEFLATE decompression (RFC 1951).
//!
//! The output size is known from the archive, so the buffer is allocated once and nothing
//! can grow beyond it: a "zip bomb" stops at the size it announced, which has a limit.

use alloc::{vec, vec::Vec};

/// Codes up to this length are decoded with one table lookup.
const FAST_BITS: u32 = 10;
const LONGEST_CODE: usize = 15;
const END_OF_BLOCK: usize = 256;

const LENGTH_BASE: [u16; 29] = [
    3, 4, 5, 6, 7, 8, 9, 10, 11, 13, 15, 17, 19, 23, 27, 31, 35, 43, 51, 59, 67, 83, 99, 115, 131, 163, 195, 227, 258,
];
const LENGTH_EXTRA: [u8; 29] =
    [0, 0, 0, 0, 0, 0, 0, 0, 1, 1, 1, 1, 2, 2, 2, 2, 3, 3, 3, 3, 4, 4, 4, 4, 5, 5, 5, 5, 0];
const DISTANCE_BASE: [u16; 30] = [
    1, 2, 3, 4, 5, 7, 9, 13, 17, 25, 33, 49, 65, 97, 129, 193, 257, 385, 513, 769, 1025, 1537, 2049, 3073, 4097, 6145,
    8193, 12289, 16385, 24577,
];
const DISTANCE_EXTRA: [u8; 30] =
    [0, 0, 0, 0, 1, 1, 2, 2, 3, 3, 4, 4, 5, 5, 6, 6, 7, 7, 8, 8, 9, 9, 10, 10, 11, 11, 12, 12, 13, 13];
/// The order in which a block lists the lengths of its length codes.
const LENGTH_ORDER: [usize; 19] = [16, 17, 18, 0, 8, 7, 9, 6, 10, 5, 11, 4, 12, 3, 13, 2, 14, 1, 15];

/// Unpacks exactly `size` bytes. `None` if the data is damaged or gives another size.
pub fn inflate(packed: &[u8], size: usize) -> Option<Vec<u8>> {
    let mut output = Output { bytes: vec![0; size], length: 0 };
    let mut bits = Bits { source: packed, at: 0, buffer: 0, count: 0 };
    loop {
        bits.refill();
        let last = bits.take(1) == 1;
        match bits.take(2) {
            0 => stored_block(&mut bits, &mut output)?,
            1 => {
                let (literals, distances) = fixed_codes()?;
                coded_block(&mut bits, &mut output, &literals, &distances)?;
            }
            2 => {
                let (literals, distances) = dynamic_codes(&mut bits)?;
                coded_block(&mut bits, &mut output, &literals, &distances)?;
            }
            _ => return None,
        }
        if bits.overrun() {
            return None;
        }
        if last {
            return (output.length == size).then_some(output.bytes);
        }
    }
}

struct Output {
    bytes: Vec<u8>,
    length: usize,
}

struct Bits<'a> {
    source: &'a [u8],
    at: usize,
    buffer: u64,
    count: u32,
}

impl Bits<'_> {
    /// Guarantees at least 32 bits in the buffer, with zeros after the end of the data.
    #[inline(always)]
    fn refill(&mut self) {
        if self.count >= 32 {
            return;
        }
        let word = match self.source.get(self.at..self.at + 4) {
            Some(four) => u32::from_le_bytes([four[0], four[1], four[2], four[3]]),
            None => self.last_word(),
        };
        self.buffer |= (word as u64) << self.count;
        self.count += 32;
        self.at += 4;
    }

    #[inline(never)]
    fn last_word(&self) -> u32 {
        (0..4).fold(0, |word, i| word | (self.source.get(self.at + i).copied().unwrap_or(0) as u32) << (8 * i))
    }

    #[inline(always)]
    fn take(&mut self, count: u32) -> u32 {
        let value = (self.buffer & ((1 << count) - 1)) as u32;
        self.buffer >>= count;
        self.count -= count;
        value
    }

    /// True once bits after the end of the data have been used.
    fn overrun(&self) -> bool {
        self.at.saturating_sub((self.count / 8) as usize) > self.source.len()
    }
}

/// A Huffman code: a table for short codes, the canonical description for long ones.
struct Code {
    /// `symbol << 4 | length`, or 0 when the code is longer than `FAST_BITS`.
    fast: Vec<u16>,
    count: [u16; LONGEST_CODE + 1],
    symbols: Vec<u16>,
}

impl Code {
    fn new(lengths: &[u8]) -> Option<Self> {
        let mut count = [0u16; LONGEST_CODE + 1];
        for length in lengths {
            count[*length as usize] += 1;
        }
        count[0] = 0;
        let (mut next_index, mut next_code) = ([0u16; LONGEST_CODE + 1], [0u32; LONGEST_CODE + 1]);
        let mut code = 0u32;
        for length in 1..=LONGEST_CODE {
            next_index[length] = next_index[length - 1] + count[length - 1];
            code = (code + count[length - 1] as u32) << 1;
            next_code[length] = code;
            // More codes than bit patterns: the description is impossible.
            if code + count[length] as u32 > 1 << length {
                return None;
            }
        }
        let mut symbols = vec![0u16; lengths.len()];
        let mut fast = vec![0u16; 1 << FAST_BITS];
        for (symbol, length) in lengths.iter().enumerate() {
            let length = *length as usize;
            if length == 0 {
                continue;
            }
            symbols[next_index[length] as usize] = symbol as u16;
            next_index[length] += 1;
            let code = next_code[length] as u16;
            next_code[length] += 1;
            if length as u32 <= FAST_BITS {
                let mut slot = (code.reverse_bits() >> (16 - length)) as usize;
                while slot < 1 << FAST_BITS {
                    fast[slot] = (symbol as u16) << 4 | length as u16;
                    slot += 1 << length;
                }
            }
        }
        Some(Code { fast, count, symbols })
    }

    #[inline(always)]
    fn decode(&self, bits: &mut Bits) -> Option<usize> {
        let entry = self.fast[(bits.buffer & ((1 << FAST_BITS) - 1)) as usize];
        if entry == 0 {
            return self.decode_long(bits);
        }
        let length = (entry & 15) as u32;
        bits.buffer >>= length;
        bits.count -= length;
        Some((entry >> 4) as usize)
    }

    #[inline(never)]
    fn decode_long(&self, bits: &mut Bits) -> Option<usize> {
        let (mut code, mut first, mut index) = (0i32, 0i32, 0i32);
        for length in 1..=LONGEST_CODE {
            code |= bits.take(1) as i32;
            let count = self.count[length] as i32;
            if code - count < first {
                return self.symbols.get((index + code - first) as usize).map(|symbol| *symbol as usize);
            }
            index += count;
            first = (first + count) << 1;
            code <<= 1;
        }
        None
    }
}

fn fixed_codes() -> Option<(Code, Code)> {
    let mut lengths = [8u8; 288];
    lengths[144..256].fill(9);
    lengths[256..280].fill(7);
    Some((Code::new(&lengths)?, Code::new(&[5u8; 30])?))
}

#[inline(never)]
fn dynamic_codes(bits: &mut Bits) -> Option<(Code, Code)> {
    let literal_count = bits.take(5) as usize + 257;
    let distance_count = bits.take(5) as usize + 1;
    let length_count = bits.take(4) as usize + 4;
    let mut length_lengths = [0u8; 19];
    for position in &LENGTH_ORDER[..length_count] {
        bits.refill();
        length_lengths[*position] = bits.take(3) as u8;
    }
    let length_code = Code::new(&length_lengths)?;
    let total = literal_count + distance_count;
    let mut lengths = vec![0u8; total];
    let mut filled = 0;
    while filled < total {
        bits.refill();
        let symbol = length_code.decode(bits)?;
        if symbol < 16 {
            lengths[filled] = symbol as u8;
            filled += 1;
            continue;
        }
        let (value, repeat) = match symbol {
            16 => (*lengths.get(filled.checked_sub(1)?)?, 3 + bits.take(2)),
            17 => (0, 3 + bits.take(3)),
            _ => (0, 11 + bits.take(7)),
        };
        lengths.get_mut(filled..filled + repeat as usize)?.fill(value);
        filled += repeat as usize;
    }
    Some((Code::new(&lengths[..literal_count])?, Code::new(&lengths[literal_count..])?))
}

#[inline(never)]
fn stored_block(bits: &mut Bits, output: &mut Output) -> Option<()> {
    // Back to the next whole byte.
    let partial = bits.count % 8;
    bits.take(partial);
    let at = bits.at.checked_sub((bits.count / 8) as usize)?;
    let header = bits.source.get(at..at + 4)?;
    let length = u16::from_le_bytes([header[0], header[1]]);
    if u16::from_le_bytes([header[2], header[3]]) != !length {
        return None;
    }
    let (start, length) = (at + 4, length as usize);
    let from = bits.source.get(start..start + length)?;
    output.bytes.get_mut(output.length..output.length + length)?.copy_from_slice(from);
    output.length += length;
    (bits.at, bits.buffer, bits.count) = (start + length, 0, 0);
    Some(())
}

#[inline(never)]
fn coded_block(bits: &mut Bits, output: &mut Output, literals: &Code, distances: &Code) -> Option<()> {
    loop {
        bits.refill();
        let symbol = literals.decode(bits)?;
        if symbol < END_OF_BLOCK {
            *output.bytes.get_mut(output.length)? = symbol as u8;
            output.length += 1;
            continue;
        }
        if symbol == END_OF_BLOCK {
            return Some(());
        }
        copy_earlier(symbol - END_OF_BLOCK - 1, bits, output, distances)?;
        if bits.overrun() {
            return None;
        }
    }
}

/// Repeats a piece of what was already written.
#[inline(never)]
fn copy_earlier(symbol: usize, bits: &mut Bits, output: &mut Output, distances: &Code) -> Option<()> {
    let length = *LENGTH_BASE.get(symbol)? as usize + bits.take(LENGTH_EXTRA[symbol] as u32) as usize;
    bits.refill();
    let symbol = distances.decode(bits)?;
    let distance = *DISTANCE_BASE.get(symbol)? as usize + bits.take(DISTANCE_EXTRA[symbol] as u32) as usize;
    let to = output.length;
    let from = to.checked_sub(distance)?;
    if to + length > output.bytes.len() {
        return None;
    }
    if distance >= length {
        output.bytes.copy_within(from..from + length, to);
    } else {
        for i in 0..length {
            output.bytes[to + i] = output.bytes[from + i];
        }
    }
    output.length += length;
    Some(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn unpacks_every_kind_of_block() {
        // Produced by zlib, raw: stored, fixed codes, and a repetition that overlaps itself.
        // Blocks with their own codes are what every real file contains, see tests/.
        assert_eq!(inflate(&[1, 3, 0, 0xfc, 0xff, b'a', b'b', b'c'], 3).unwrap(), b"abc");
        assert_eq!(inflate(&[0x4b, 0x4c, 0x4a, 0x06, 0x00], 3).unwrap(), b"abc");
        assert_eq!(inflate(&[0x4b, 0x4c, 0x84, 0x01, 0x00], 10).unwrap(), b"aaaaaaaaaa");
    }

    #[test]
    fn refuses_damaged_data() {
        assert!(inflate(&[], 0).is_none());
        assert!(inflate(&[0x4b, 0x4c, 0x4a, 0x06, 0x00], 2).is_none());
        assert!(inflate(&[0x4b, 0x4c, 0x4a, 0x06, 0x00], 4).is_none());
        assert!(inflate(&[1, 3, 0, 0, 0, b'a', b'b', b'c'], 3).is_none());
        assert!(inflate(&[7], 0).is_none());
    }
}
