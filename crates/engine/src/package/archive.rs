//! The ZIP archive.
//!
//! ZIP readers famously disagree on odd files, and a disagreement here would mean that
//! people sign one sheet while the contract reads another. So odd files are refused:
//! duplicate names, headers that contradict each other, data outside the archive,
//! leftovers after the end, wrong checksums.

use super::inflate;
use crate::limits::{self, price};
use crate::refusal::{Reason, Refusal, Text};
use alloc::vec::Vec;

const END_RECORD: u32 = 0x0605_4b50;
const DIRECTORY_ENTRY: u32 = 0x0201_4b50;
const LOCAL_HEADER: u32 = 0x0403_4b50;
/// First bytes of an encrypted workbook, which is not a ZIP but an OLE container.
const OLE_CONTAINER: [u8; 4] = [0xd0, 0xcf, 0x11, 0xe0];

const STORED: usize = 0;
const DEFLATED: usize = 8;
const FLAG_ENCRYPTED: usize = 1;

#[derive(Clone)]
struct Part<'a> {
    name: &'a [u8],
    method: usize,
    checksum: u32,
    packed: &'a [u8],
    size: usize,
}

pub struct Archive<'a> {
    parts: Vec<Part<'a>>,
    /// How many bytes may still be unpacked.
    allowance: usize,
    /// The work it takes to read what was unpacked, see [`limits::WORK`].
    work: u32,
}

fn damaged() -> Refusal {
    Refusal::new(Reason::ArchiveDamaged)
}

fn u16_at(bytes: &[u8], at: usize) -> Result<usize, Refusal> {
    let pair = bytes.get(at..at + 2).ok_or_else(damaged)?;
    Ok(u16::from_le_bytes([pair[0], pair[1]]) as usize)
}

fn u32_at(bytes: &[u8], at: usize) -> Result<u32, Refusal> {
    let four = bytes.get(at..at + 4).ok_or_else(damaged)?;
    Ok(u32::from_le_bytes([four[0], four[1], four[2], four[3]]))
}

impl<'a> Archive<'a> {
    pub fn open(file: &'a [u8]) -> Result<Self, Refusal> {
        if file.len() > limits::FILE_BYTES {
            return Err(Reason::FileTooLarge.into());
        }
        if file.starts_with(&OLE_CONTAINER) {
            return Err(Reason::PasswordProtected.into());
        }
        if !file.starts_with(&LOCAL_HEADER.to_le_bytes()) {
            return Err(Reason::NotAWorkbook.into());
        }
        let end = find_end(file)?;
        let count = u16_at(file, end + 10)?;
        let directory_size = u32_at(file, end + 12)? as usize;
        let directory = u32_at(file, end + 16)? as usize;
        if directory.checked_add(directory_size) != Some(end) || u16_at(file, end + 8)? != count {
            return Err(damaged());
        }
        if count > limits::PARTS {
            return Err(Reason::FileTooLarge.into());
        }
        let mut parts: Vec<Part> = Vec::with_capacity(count);
        let mut at = directory;
        for _ in 0..count {
            let (part, next) = read_entry(file, at, directory)?;
            if parts.iter().any(|other| other.name.eq_ignore_ascii_case(part.name)) {
                return Err(Refusal::new(Reason::DuplicatePart).found(part.name));
            }
            parts.push(part);
            at = next;
        }
        if at != end {
            return Err(damaged());
        }
        Ok(Archive { parts, allowance: limits::UNPACKED_BYTES, work: 0 })
    }

    pub fn names(&self) -> impl Iterator<Item = &'a [u8]> + '_ {
        self.parts.iter().map(|part| part.name)
    }

    pub fn work(&self) -> u32 {
        self.work
    }

    /// Unpacks a part. `None` when the archive does not have it.
    pub fn read(&mut self, name: &[u8]) -> Result<Option<Text>, Refusal> {
        let Some(part) = self.parts.iter().find(|part| part.name.eq_ignore_ascii_case(name)) else {
            return Ok(None);
        };
        self.allowance =
            self.allowance.checked_sub(part.size).ok_or_else(|| Refusal::new(Reason::FileTooLarge).found(name))?;
        let data = match part.method {
            STORED if part.packed.len() == part.size => part.packed.to_vec(),
            DEFLATED => inflate(part.packed, part.size).ok_or_else(|| damaged().found(name))?,
            _ => return Err(damaged().found(name)),
        };
        if crc32(&data) != part.checksum {
            return Err(damaged().found(name));
        }
        // Counted before anything is understood: a part can be made of a hundred thousand
        // tiny elements.
        self.work = self.work.saturating_add(reading_work(&data) as u32);
        if self.work > limits::WORK {
            return Err(Refusal::new(Reason::TooMuchWork).found(name));
        }
        Ok(Some(data))
    }

    /// The same archive with other content in one part. The other parts keep their bytes.
    pub fn with_part(&self, name: &[u8], content: &[u8]) -> Text {
        let parts: Vec<Part> = self
            .parts
            .iter()
            .map(|part| if part.name == name { Part::stored(name, content) } else { part.clone() })
            .collect();
        write(&parts)
    }

    /// The same archive without one part.
    #[cfg(feature = "tools")]
    pub fn without_part(&self, name: &[u8]) -> Text {
        write(&self.parts.iter().filter(|part| part.name != name).cloned().collect::<Vec<Part>>())
    }
}

/// The work to read a part: its bytes, its elements and its `&codes;`.
#[inline(never)]
fn reading_work(data: &[u8]) -> usize {
    let (mut elements, mut last) = (0, 0);
    for byte in data {
        elements += (last == b'<' && *byte != b'/' || *byte == b'&') as usize;
        last = *byte;
    }
    data.len() / 4 * price::FOUR_BYTES + elements * price::XML_ELEMENT
}

impl<'a> Part<'a> {
    fn stored(name: &'a [u8], content: &'a [u8]) -> Self {
        Part { name, method: STORED, checksum: crc32(content), packed: content, size: content.len() }
    }
}

/// An archive made of uncompressed parts, in this order.
pub fn pack(parts: &[(&[u8], &[u8])]) -> Text {
    let parts: Vec<Part> = parts.iter().map(|(name, content)| Part::stored(name, content)).collect();
    write(&parts)
}

/// An archive made of parts that `deflate` made smaller, in this order.
#[cfg(feature = "tools")]
pub fn pack_small(parts: &[(&[u8], &[u8])], deflate: fn(&[u8]) -> Vec<u8>) -> Text {
    let packed: Vec<Vec<u8>> = parts.iter().map(|(_, content)| deflate(content)).collect();
    let parts = parts.iter().zip(&packed).map(|((name, content), packed)| Part {
        name,
        method: DEFLATED,
        checksum: crc32(content),
        packed,
        size: content.len(),
    });
    write(&parts.collect::<Vec<Part>>())
}

fn write(parts: &[Part]) -> Text {
    let mut file = Text::new();
    let mut directory = Text::new();
    for part in parts {
        // Version, flags, method, date (1 January 1980), then sizes: the same in both headers.
        let mut common = Text::new();
        for field in [20u16, 0, part.method as u16, 0, 0x21] {
            common.extend_from_slice(&field.to_le_bytes());
        }
        for field in [part.checksum, part.packed.len() as u32, part.size as u32, part.name.len() as u32] {
            common.extend_from_slice(&field.to_le_bytes());
        }
        let offset = file.len() as u32;
        file.extend_from_slice(&LOCAL_HEADER.to_le_bytes());
        for piece in [&common, part.name, part.packed] {
            file.extend_from_slice(piece);
        }
        directory.extend_from_slice(&DIRECTORY_ENTRY.to_le_bytes());
        directory.extend_from_slice(&20u16.to_le_bytes());
        directory.extend_from_slice(&common);
        // Comment, disk, attributes: nothing.
        directory.extend_from_slice(&[0; 10]);
        directory.extend_from_slice(&offset.to_le_bytes());
        directory.extend_from_slice(part.name);
    }
    let (count, start, size) = (parts.len() as u16, file.len() as u32, directory.len() as u32);
    file.extend_from_slice(&directory);
    file.extend_from_slice(&END_RECORD.to_le_bytes());
    for field in [0, 0, count, count] {
        file.extend_from_slice(&field.to_le_bytes());
    }
    file.extend_from_slice(&size.to_le_bytes());
    file.extend_from_slice(&start.to_le_bytes());
    file.extend_from_slice(&[0, 0]);
    file
}

/// The end record must be the very last thing in the file, comment included.
fn find_end(file: &[u8]) -> Result<usize, Refusal> {
    const RECORD: usize = 22;
    let last = file.len().checked_sub(RECORD).ok_or_else(damaged)?;
    // Spreadsheets write no comment. A short one is tolerated.
    for at in (last.saturating_sub(256)..=last).rev() {
        if u32_at(file, at)? == END_RECORD {
            let comment = u16_at(file, at + 20)?;
            return if at + RECORD + comment == file.len() { Ok(at) } else { Err(damaged()) };
        }
    }
    Err(damaged())
}

fn read_entry(file: &[u8], at: usize, data_end: usize) -> Result<(Part<'_>, usize), Refusal> {
    if u32_at(file, at)? != DIRECTORY_ENTRY {
        return Err(damaged());
    }
    let flags = u16_at(file, at + 8)?;
    let method = u16_at(file, at + 10)?;
    let checksum = u32_at(file, at + 16)?;
    let packed_size = u32_at(file, at + 20)? as usize;
    let size = u32_at(file, at + 24)? as usize;
    let name_length = u16_at(file, at + 28)?;
    let extras = u16_at(file, at + 30)? + u16_at(file, at + 32)?;
    let local = u32_at(file, at + 42)? as usize;
    let name = file.get(at + 46..at + 46 + name_length).ok_or_else(damaged)?;
    if name_length > limits::NAME_BYTES {
        return Err(Refusal::new(Reason::FileTooLarge).found(name));
    }
    if flags & FLAG_ENCRYPTED != 0 {
        return Err(Reason::PasswordProtected.into());
    }
    if name.contains(&b'\\') || name.contains(&0) || name.starts_with(b"/") {
        return Err(damaged().found(name));
    }
    // The local header must tell the same story as the directory.
    if local >= data_end || u32_at(file, local)? != LOCAL_HEADER || u16_at(file, local + 8)? != method {
        return Err(damaged().found(name));
    }
    let local_name_length = u16_at(file, local + 26)?;
    let data = local + 30 + local_name_length + u16_at(file, local + 28)?;
    if file.get(local + 30..local + 30 + local_name_length) != Some(name) {
        return Err(damaged().found(name));
    }
    let packed_end = data.checked_add(packed_size).filter(|end| *end <= data_end).ok_or_else(damaged)?;
    let packed = file.get(data..packed_end).ok_or_else(damaged)?;
    Ok((Part { name, method, checksum, packed, size }, at + 46 + name_length + extras))
}

const CRC_TABLE: [u32; 256] = {
    let mut table = [0u32; 256];
    let mut i = 0;
    while i < 256 {
        let mut value = i as u32;
        let mut bit = 0;
        while bit < 8 {
            value = if value & 1 == 1 { value >> 1 ^ 0xedb8_8320 } else { value >> 1 };
            bit += 1;
        }
        table[i] = value;
        i += 1;
    }
    table
};

pub fn crc32(data: &[u8]) -> u32 {
    !data.iter().fold(u32::MAX, |crc, byte| CRC_TABLE[((crc ^ *byte as u32) & 0xff) as usize] ^ crc >> 8)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn crc32_of_the_reference_text() {
        assert_eq!(crc32(b"123456789"), 0xcbf4_3926);
    }

    #[test]
    fn names_the_common_mistakes() {
        let reason = |file: &[u8]| Archive::open(file).err().unwrap().reason;
        assert_eq!(reason(b"hello"), Reason::NotAWorkbook);
        assert_eq!(reason(b""), Reason::NotAWorkbook);
        assert_eq!(reason(&[0xd0, 0xcf, 0x11, 0xe0, 0, 0]), Reason::PasswordProtected);
        assert_eq!(reason(b"PK\x03\x04 and nothing else, really nothing"), Reason::ArchiveDamaged);
    }
}
