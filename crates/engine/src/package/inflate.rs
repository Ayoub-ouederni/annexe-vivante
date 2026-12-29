//! DEFLATE decompression (RFC 1951).
//!
//! The output size is known from the archive, so the buffer is allocated once and nothing
//! can grow beyond it: a "zip bomb" stops at the size it announced, which has a limit.
//!
//! The network charges the whole body of a loop at each turn, and 67 units for each call
//! written in it, even when the call is not made. So the inner loops here are short, and
//! what cannot happen ends in `None` rather than in a panic, which would be one more call.

use alloc::{vec, vec::Vec};

/// Codes up to this length are decoded with one table lookup: for the main alphabet, and
/// for the two small ones.
const FAST_BITS: u32 = 9;
const FAST_BITS_SMALL: u32 = 6;
const LONGEST_CODE: usize = 15;
const SMALLEST_BLOCK: usize = 512;
const FEWEST_BLOCKS: usize = 16;
const END_OF_BLOCK: usize = 256;

const LENGTH_BASE: [u16; 29] =
    [3, 4, 5, 6, 7, 8, 9, 10, 11, 13, 15, 17, 19, 23, 27, 31, 35, 43, 51, 59, 67, 83, 99, 115, 131, 163, 195, 227, 258];
const LENGTH_EXTRA: [u8; 29] = [0, 0, 0, 0, 0, 0, 0, 0, 1, 1, 1, 1, 2, 2, 2, 2, 3, 3, 3, 3, 4, 4, 4, 4, 5, 5, 5, 5, 0];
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
    // Programs start a new block every 10,000 bytes or more. Each one costs a lot to
    // prepare: a file made of empty blocks would only be there to exhaust the contract.
    for _ in 0..FEWEST_BLOCKS + size / SMALLEST_BLOCK {
        bits.refill();
        let last = bits.take(1) == 1;
        match bits.take(2) {
            0 => stored_block(&mut bits, &mut output)?,
            1 => coded_block(&mut bits, &mut output, &fixed_codes()?)?,
            2 => {
                let codes = dynamic_codes(&mut bits)?;
                coded_block(&mut bits, &mut output, &codes)?;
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
    None
}

struct Output {
    bytes: Vec<u8>,
    length: usize,
}

/// The packed data, read bit by bit. `count` stays between 0 and 64, because everyone
/// refills before taking at most 32 bits: hence the wrapping operations.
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
        if self.count < 32 {
            self.load();
        }
    }

    #[inline(never)]
    fn load(&mut self) {
        let mut word = [0; 4];
        for (i, byte) in word.iter_mut().enumerate() {
            *byte = self.source.get(self.at.wrapping_add(i)).copied().unwrap_or(0);
        }
        self.buffer |= (u32::from_le_bytes(word) as u64).wrapping_shl(self.count);
        self.count = self.count.wrapping_add(32);
        self.at = self.at.wrapping_add(4);
    }

    #[inline(always)]
    fn drop(&mut self, count: u32) {
        self.buffer = self.buffer.wrapping_shr(count);
        self.count = self.count.wrapping_sub(count);
    }

    #[inline(always)]
    fn take(&mut self, count: u32) -> u32 {
        let value = self.buffer as u32 & 1u32.wrapping_shl(count).wrapping_sub(1);
        self.drop(count);
        value
    }

    /// True once bits after the end of the data have been used.
    fn overrun(&self) -> bool {
        self.at.saturating_sub((self.count / 8) as usize) > self.source.len()
    }
}

/// A Huffman code: a table for short codes, the canonical description for long ones.
struct Code {
    /// `symbol << 4 | length`, or 0 when the code is longer than the table allows.
    fast: Vec<u16>,
    /// The bits that index the table.
    mask: u64,
    count: [u16; LONGEST_CODE + 1],
    symbols: Vec<u16>,
}

/// The two codes of a block: bytes and lengths, then distances.
type Codes = (Code, Code);

impl Code {
    #[inline(never)]
    fn new(lengths: &[u8], fast_bits: u32) -> Option<Self> {
        let mut count = [0u16; LONGEST_CODE + 1];
        for length in lengths {
            let count = &mut count[*length as usize & LONGEST_CODE];
            *count = count.wrapping_add(1);
        }
        count[0] = 0;
        let (mut next_index, mut next_code) = ([0u16; LONGEST_CODE + 1], [0u16; LONGEST_CODE + 1]);
        let (mut index, mut code) = (0u32, 0u32);
        for length in 1..=LONGEST_CODE {
            (next_index[length], next_code[length]) = (index as u16, code as u16);
            index += count[length] as u32;
            code += count[length] as u32;
            // More codes than bit patterns: the description is impossible.
            if code > 1 << length {
                return None;
            }
            code <<= 1;
        }
        let mut symbols = vec![0u16; lengths.len()];
        let mut fast = vec![0u16; 1 << fast_bits];
        for (symbol, length) in lengths.iter().enumerate() {
            let length = *length as usize & LONGEST_CODE;
            if length == 0 {
                continue;
            }
            *symbols.get_mut(next_index[length] as usize)? = symbol as u16;
            next_index[length] = next_index[length].wrapping_add(1);
            let code = next_code[length];
            next_code[length] = code.wrapping_add(1);
            if length as u32 <= fast_bits {
                // Every slot whose lower bits are this code.
                let mut slot = (code.reverse_bits() >> (16 - length)) as usize;
                while let Some(entry) = fast.get_mut(slot) {
                    *entry = (symbol as u16) << 4 | length as u16;
                    slot = slot.wrapping_add(1 << length);
                }
            }
        }
        Some(Code { fast, mask: (1 << fast_bits) - 1, count, symbols })
    }

    #[inline(always)]
    fn decode(&self, bits: &mut Bits) -> Option<usize> {
        let entry = *self.fast.get((bits.buffer & self.mask) as usize)?;
        if entry == 0 {
            return self.decode_long(bits);
        }
        bits.drop(entry as u32 & 15);
        Some((entry >> 4) as usize)
    }

    #[inline(never)]
    fn decode_long(&self, bits: &mut Bits) -> Option<usize> {
        let (mut code, mut first, mut index) = (0u32, 0u32, 0u32);
        for count in &self.count[1..] {
            code |= bits.take(1);
            let count = *count as u32;
            let place = code.wrapping_sub(first);
            if place < count {
                return self.symbols.get(index.wrapping_add(place) as usize).map(|symbol| *symbol as usize);
            }
            index = index.wrapping_add(count);
            first = first.wrapping_add(count) << 1;
            code <<= 1;
        }
        None
    }
}

fn fixed_codes() -> Option<Codes> {
    let mut lengths = [8u8; 288];
    lengths[144..256].fill(9);
    lengths[256..280].fill(7);
    Some((Code::new(&lengths, FAST_BITS)?, Code::new(&[5u8; 30], FAST_BITS_SMALL)?))
}

#[inline(never)]
fn dynamic_codes(bits: &mut Bits) -> Option<Codes> {
    let literal_count = bits.take(5) as usize + 257;
    let distance_count = bits.take(5) as usize + 1;
    let length_count = bits.take(4) as usize + 4;
    let mut length_lengths = [0u8; 19];
    for position in LENGTH_ORDER.iter().take(length_count) {
        bits.refill();
        *length_lengths.get_mut(*position)? = bits.take(3) as u8;
    }
    let length_code = Code::new(&length_lengths, FAST_BITS_SMALL)?;
    let mut lengths = vec![0u8; literal_count + distance_count];
    let mut filled = 0usize;
    let mut last = None;
    while filled < lengths.len() {
        bits.refill();
        let symbol = length_code.decode(bits)?;
        let (value, repeat) = match symbol {
            0..=15 => (symbol as u8, 1),
            16 => (last?, 3 + bits.take(2)),
            17 => (0, 3 + bits.take(3)),
            _ => (0, 11 + bits.take(7)),
        };
        last = Some(value);
        for _ in 0..repeat {
            *lengths.get_mut(filled)? = value;
            filled = filled.wrapping_add(1);
        }
    }
    let (literals, distances) = lengths.split_at_checked(literal_count)?;
    Some((Code::new(literals, FAST_BITS)?, Code::new(distances, FAST_BITS_SMALL)?))
}

#[inline(never)]
fn stored_block(bits: &mut Bits, output: &mut Output) -> Option<()> {
    // Back to the next whole byte.
    bits.take(bits.count % 8);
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
fn coded_block(bits: &mut Bits, output: &mut Output, (literals, distances): &Codes) -> Option<()> {
    loop {
        bits.refill();
        // Most symbols are plain bytes with a short code.
        while bits.count >= FAST_BITS {
            let entry = *literals.fast.get((bits.buffer & literals.mask) as usize)?;
            if entry == 0 || entry as usize >= END_OF_BLOCK << 4 {
                break;
            }
            *output.bytes.get_mut(output.length)? = (entry >> 4) as u8;
            output.length = output.length.wrapping_add(1);
            bits.drop(entry as u32 & 15);
        }
        bits.refill();
        let symbol = literals.decode(bits)?;
        if symbol == END_OF_BLOCK {
            return Some(());
        }
        match symbol.checked_sub(END_OF_BLOCK + 1) {
            Some(length) => copy_earlier(length, bits, output, distances)?,
            None => {
                *output.bytes.get_mut(output.length)? = symbol as u8;
                output.length = output.length.wrapping_add(1);
            }
        }
        if bits.overrun() {
            return None;
        }
    }
}

/// Repeats a piece of what was already written.
#[inline(never)]
fn copy_earlier(symbol: usize, bits: &mut Bits, output: &mut Output, distances: &Code) -> Option<()> {
    let length = *LENGTH_BASE.get(symbol)? as usize + bits.take(*LENGTH_EXTRA.get(symbol)? as u32) as usize;
    bits.refill();
    let symbol = distances.decode(bits)?;
    let distance = *DISTANCE_BASE.get(symbol)? as usize + bits.take(*DISTANCE_EXTRA.get(symbol)? as u32) as usize;
    let end = output.length.checked_add(length)?;
    let area = output.bytes.get_mut(output.length.checked_sub(distance)?..end)?;
    if length > 40 && length <= distance {
        area.copy_within(..length, distance);
    } else {
        // Cheaper for a few bytes. And when the piece overlaps its own copy, it repeats.
        for to in distance..area.len() {
            area[to] = area[to - distance];
        }
    }
    output.length = end;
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

    #[test]
    fn refuses_a_file_of_empty_blocks() {
        // Stored blocks of zero bytes, each one aligned on five bytes.
        let empty = |count: usize| [[0, 0, 0, 0xff, 0xff].repeat(count), vec![1, 0, 0, 0xff, 0xff]].concat();
        assert_eq!(inflate(&empty(10), 0).unwrap(), b"");
        assert!(inflate(&empty(20), 0).is_none());
    }
}
