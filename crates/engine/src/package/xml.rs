//! A small XML reader: elements, attributes and text, which is all a workbook uses.
//!
//! It checks that elements are balanced. It refuses document types, entities of its own and
//! CDATA, which spreadsheets never write and which other readers may understand differently.
//!
//! A workbook may hold elements that Excel is told to ignore, in a namespace of their own.
//! Reading them would show the contract a cell that nobody sees on screen. So only the
//! elements in the namespace of the first one are read; see [`Reader::strict`].

use crate::limits;
use crate::refusal::{Reason, Refusal, Text};
use alloc::vec::Vec;

pub enum Event<'a> {
    Open(Element<'a>),
    Close(&'a [u8]),
    Text(&'a [u8]),
    End,
}

/// An opening tag. An empty element (`<v/>`) is followed by its `Close`, like any other.
pub struct Element<'a> {
    /// Without its namespace prefix, which is always the one of the first element.
    pub name: &'a [u8],
    attributes: &'a [u8],
}

pub struct Reader<'a> {
    source: &'a [u8],
    at: usize,
    open: Vec<&'a [u8]>,
    /// An empty element was just opened: its `Close` comes next.
    closing: Option<&'a [u8]>,
    /// The namespace prefix of the first element, once it is known.
    prefix: Option<&'a [u8]>,
    /// Refuse the elements of other namespaces instead of passing over them.
    pub strict: bool,
}

fn damaged() -> Refusal {
    Refusal::new(Reason::XmlDamaged)
}

/// `x:row` is `x` and `row`.
fn split_name(name: &[u8]) -> (&[u8], &[u8]) {
    match name.iter().position(|c| *c == b':') {
        Some(colon) => (&name[..colon], &name[colon + 1..]),
        None => (&[], name),
    }
}

/// Whether an element gives another meaning to `prefix`, for itself and what it holds.
fn redefines(attributes: &[u8], prefix: &[u8]) -> bool {
    const MARK: &[u8] = b"xmlns";
    let mut rest = attributes;
    while let Some(at) = rest.iter().position(|c| *c == b'x') {
        rest = &rest[at..];
        if let Some(after) = rest.strip_prefix(MARK) {
            let declared = after.strip_prefix(b":").unwrap_or(after);
            let end = declared.iter().position(|c| *c == b'=' || is_space(*c)).unwrap_or(declared.len());
            if declared[..end] == *prefix {
                return true;
            }
        }
        rest = &rest[1..];
    }
    false
}

fn is_space(c: u8) -> bool {
    matches!(c, b' ' | b'\t' | b'\r' | b'\n')
}

impl<'a> Reader<'a> {
    pub fn new(source: &'a [u8]) -> Self {
        let source = source.strip_prefix(b"\xef\xbb\xbf").unwrap_or(source);
        Reader { source, at: 0, open: Vec::with_capacity(limits::XML_DEPTH), closing: None, prefix: None, strict: false }
    }

    pub fn next(&mut self) -> Result<Event<'a>, Refusal> {
        if let Some(name) = self.closing.take() {
            return Ok(Event::Close(name));
        }
        loop {
            if self.at >= self.source.len() {
                return if self.open.is_empty() { Ok(Event::End) } else { Err(damaged()) };
            }
            if self.source[self.at] != b'<' {
                let start = self.at;
                self.at += find(b'<', &self.source[start..]).unwrap_or(self.source.len() - start);
                return Ok(Event::Text(&self.source[start..self.at]));
            }
            match self.source.get(self.at + 1) {
                Some(b'?') => self.skip_past(b"?>")?,
                Some(b'!') if self.source[self.at..].starts_with(b"<!--") => self.skip_past(b"-->")?,
                Some(b'!') | None => return Err(damaged()),
                Some(b'/') => return self.close_tag(),
                Some(_) => match self.open_tag()? {
                    Some(element) => return Ok(Event::Open(element)),
                    None if self.strict => return Err(damaged()),
                    None => self.skip()?,
                },
            }
        }
    }

    /// Text up to the end of the element just opened, which holds nothing else.
    pub fn text(&mut self) -> Result<Text, Refusal> {
        let mut text = Text::new();
        loop {
            match self.next()? {
                Event::Text(part) => unescape_into(part, &mut text)?,
                Event::Close(_) => return Ok(text),
                Event::Open(_) | Event::End => return Err(damaged()),
            }
        }
    }

    /// Passes over the element just opened and everything inside.
    pub fn skip(&mut self) -> Result<(), Refusal> {
        let depth = self.depth();
        loop {
            match self.next()? {
                Event::Close(_) if self.depth() < depth => return Ok(()),
                Event::End => return Err(damaged()),
                _ => {}
            }
        }
    }

    fn depth(&self) -> usize {
        self.open.len() + self.closing.is_some() as usize
    }

    fn skip_past(&mut self, mark: &[u8]) -> Result<(), Refusal> {
        let rest = &self.source[self.at..];
        let found = rest.windows(mark.len()).position(|window| window == mark).ok_or_else(damaged)?;
        self.at += found + mark.len();
        Ok(())
    }

    fn close_tag(&mut self) -> Result<Event<'a>, Refusal> {
        let start = self.at + 2;
        let end = start + find(b'>', &self.source[start..]).ok_or_else(damaged)?;
        let mut name = &self.source[start..end];
        while let [head @ .., last] = name {
            if !is_space(*last) {
                break;
            }
            name = head;
        }
        self.at = end + 1;
        if self.open.pop() != Some(name) {
            return Err(damaged());
        }
        Ok(Event::Close(split_name(name).1))
    }

    /// `None` for an element of another namespace.
    fn open_tag(&mut self) -> Result<Option<Element<'a>>, Refusal> {
        let start = self.at + 1;
        let end = tag_end(self.source, start).ok_or_else(damaged)?;
        self.at = end + 1;
        let empty = end > start && self.source[end - 1] == b'/';
        let inside = &self.source[start..end - empty as usize];
        let split = inside.iter().position(|c| is_space(*c)).unwrap_or(inside.len());
        let (name, attributes) = inside.split_at(split);
        if name.is_empty() {
            return Err(damaged());
        }
        let (prefix, local) = split_name(name);
        if empty {
            self.closing = Some(local);
        } else {
            if self.open.len() == limits::XML_DEPTH {
                return Err(damaged());
            }
            self.open.push(name);
        }
        let known = match self.prefix {
            Some(first) => prefix == first && !redefines(attributes, first),
            None => {
                self.prefix = Some(prefix);
                true
            }
        };
        Ok(known.then_some(Element { name: local, attributes }))
    }
}

fn find(byte: u8, text: &[u8]) -> Option<usize> {
    text.iter().position(|c| *c == byte)
}

/// The position of the `>` that ends a tag. One inside quotes does not count.
fn tag_end(source: &[u8], start: usize) -> Option<usize> {
    let mut quote = 0u8;
    for (i, c) in source[start..].iter().enumerate() {
        if quote != 0 {
            if *c == quote {
                quote = 0;
            }
        } else if *c == b'>' {
            return Some(start + i);
        } else if *c == b'"' || *c == b'\'' {
            quote = *c;
        }
    }
    None
}

impl<'a> Element<'a> {
    /// The raw value of an attribute.
    pub fn attribute(&self, name: &[u8]) -> Option<&'a [u8]> {
        self.find_attribute(&|key| key == name, self.attributes).map(|found| found.0)
    }

    /// The value of `r:id`, whatever the prefix. `None` if there are two of them.
    pub fn relation_id(&self) -> Option<&'a [u8]> {
        let named = |key: &[u8]| {
            let (prefix, local) = split_name(key);
            local == b"id" && !prefix.is_empty() && prefix != b"xmlns"
        };
        let (value, rest) = self.find_attribute(&named, self.attributes)?;
        self.find_attribute(&named, rest).is_none().then_some(value)
    }

    /// The first attribute with the wanted name, and the attributes after it.
    fn find_attribute(&self, wanted: &dyn Fn(&[u8]) -> bool, from: &'a [u8]) -> Option<(&'a [u8], &'a [u8])> {
        let mut rest = from;
        while let Some(equal) = find(b'=', rest) {
            let mut key = &rest[..equal];
            while key.first().is_some_and(|c| is_space(*c)) {
                key = &key[1..];
            }
            while key.last().is_some_and(|c| is_space(*c)) {
                key = &key[..key.len() - 1];
            }
            let mut value = &rest[equal + 1..];
            while value.first().is_some_and(|c| is_space(*c)) {
                value = &value[1..];
            }
            let quote = *value.first()?;
            if quote != b'"' && quote != b'\'' {
                return None;
            }
            let length = find(quote, &value[1..])?;
            rest = &value[length + 2..];
            if wanted(key) {
                return Some((&value[1..1 + length], rest));
            }
        }
        None
    }

    pub fn number(&self, name: &[u8]) -> Option<u32> {
        parse_u32(self.attribute(name)?)
    }

    /// Whether a yes-or-no attribute is there and does not plainly say no.
    pub fn flag(&self, name: &[u8]) -> bool {
        !matches!(self.attribute(name), None | Some(b"0" | b"false"))
    }

    pub fn text(&self, name: &[u8]) -> Result<Option<Text>, Refusal> {
        self.attribute(name).map(unescape).transpose()
    }
}

pub fn parse_u32(digits: &[u8]) -> Option<u32> {
    if digits.is_empty() || digits.len() > 9 {
        return None;
    }
    digits.iter().try_fold(0u32, |n, c| c.is_ascii_digit().then(|| n * 10 + (c - b'0') as u32))
}

pub fn unescape(raw: &[u8]) -> Result<Text, Refusal> {
    let mut text = Text::with_capacity(raw.len());
    unescape_into(raw, &mut text)?;
    Ok(text)
}

fn unescape_into(raw: &[u8], text: &mut Text) -> Result<(), Refusal> {
    let mut rest = raw;
    while let Some(start) = find(b'&', rest) {
        text.extend_from_slice(&rest[..start]);
        rest = &rest[start + 1..];
        let end = find(b';', rest).ok_or_else(damaged)?;
        match &rest[..end] {
            b"lt" => text.push(b'<'),
            b"gt" => text.push(b'>'),
            b"amp" => text.push(b'&'),
            b"quot" => text.push(b'"'),
            b"apos" => text.push(b'\''),
            [b'#', code @ ..] => {
                let character = char_from_code(code).ok_or_else(damaged)?;
                text.extend_from_slice(character.encode_utf8(&mut [0; 4]).as_bytes());
            }
            _ => return Err(damaged()),
        }
        rest = &rest[end + 1..];
    }
    text.extend_from_slice(rest);
    Ok(())
}

fn char_from_code(code: &[u8]) -> Option<char> {
    let value = match code {
        [b'x', digits @ ..] if !digits.is_empty() && digits.len() <= 6 => digits
            .iter()
            .try_fold(0u32, |n, c| Some(n * 16 + (*c as char).to_digit(16)?))?,
        _ => parse_u32(code)?,
    };
    char::from_u32(value)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn opened(source: &[u8]) -> Element<'_> {
        let mut reader = Reader::new(source);
        loop {
            match reader.next().unwrap() {
                Event::Open(element) => return element,
                Event::End => panic!("no element"),
                _ => {}
            }
        }
    }

    #[test]
    fn reads_attributes_whatever_the_style() {
        let e = opened(b"<?xml version='1.0'?><!-- > --><x:c r = 'A1' t=\"s\" xmlns:q=\"u\" r:id='rId1' q:t='n' f=\"a>b\"/>");
        assert_eq!(e.name, b"c");
        assert_eq!(e.attribute(b"r"), Some(&b"A1"[..]));
        assert_eq!(e.attribute(b"t"), Some(&b"s"[..]));
        assert_eq!(e.relation_id(), Some(&b"rId1"[..]));
        assert_eq!(e.attribute(b"id"), None);
        assert_eq!(e.attribute(b"f"), Some(&b"a>b"[..]));
        assert_eq!(e.attribute(b"q"), None);
        assert_eq!(e.attribute(b"missing"), None);
    }

    #[test]
    fn collects_text() {
        let mut reader = Reader::new(b"<a>1 &lt; <!-- 3 -->2 &#233;&#x20AC;&amp;</a>");
        assert!(matches!(reader.next().unwrap(), Event::Open(_)));
        assert_eq!(reader.text().unwrap(), "1 < 2 é€&".as_bytes());
        assert!(matches!(reader.next().unwrap(), Event::End));
        let mut reader = Reader::new(b"<a>1<b>2</b></a>");
        reader.next().unwrap();
        assert!(reader.text().is_err());
    }

    #[test]
    fn passes_over_other_namespaces_or_refuses_them() {
        for (source, seen) in [
            (&b"<a><b/><q:b><b/></q:b><c/></a>"[..], "abc"),
            (b"<a><b xmlns='other'><b/></b><c/></a>", "ac"),
            (b"<a><b xmlns:q='fine'/><c/></a>", "abc"),
            (b"<x:a xmlns:x='u'><x:b/><b/><x:c xmlns:x = 'other'/></x:a>", "ab"),
            (b"<x:a><x:b xmlns='other'/><x:c/></x:a>", "abc"),
        ] {
            let read = |strict: bool| {
                let mut reader = Reader::new(source);
                reader.strict = strict;
                let mut names = Text::new();
                loop {
                    match reader.next()? {
                        Event::Open(element) => names.extend_from_slice(element.name),
                        Event::End => return Ok::<Text, Refusal>(names),
                        _ => {}
                    }
                }
            };
            assert_eq!(read(false).unwrap(), seen.as_bytes());
            assert_eq!(read(true).is_err(), seen != "abc" || source.windows(3).any(|w| w == b"<q:"));
        }
    }

    #[test]
    fn skips_whole_elements() {
        let mut reader = Reader::new(b"<a><b><b/>x</b><c/></a>");
        reader.next().unwrap();
        reader.next().unwrap();
        reader.skip().unwrap();
        assert!(matches!(reader.next().unwrap(), Event::Open(e) if e.name == b"c"));
        reader.skip().unwrap();
        assert!(matches!(reader.next().unwrap(), Event::Close(b"a")));
    }

    #[test]
    fn refuses_what_spreadsheets_never_write() {
        for source in [
            &b"<a>"[..], b"<a></b>", b"</a>", b"<a", b"<!DOCTYPE a><a/>", b"<a><![CDATA[x]]></a>", b"< a/>", b"<a>&x;</a>",
            b"<a>&#xD800;</a>", b"<a>&lt</a>",
        ] {
            let mut reader = Reader::new(source);
            let mut depth = 0;
            let failed = loop {
                match reader.next() {
                    Err(refusal) => break refusal.reason == Reason::XmlDamaged,
                    Ok(Event::End) => break false,
                    Ok(Event::Text(text)) if unescape(text).is_err() => break true,
                    Ok(_) => depth += 1,
                }
                assert!(depth < 100);
            };
            assert!(failed, "{}", core::str::from_utf8(source).unwrap());
        }
    }
}
