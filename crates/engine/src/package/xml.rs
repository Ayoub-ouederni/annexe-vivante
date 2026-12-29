//! A small XML reader: elements, attributes and text, which is all a workbook uses.
//!
//! It checks that elements are balanced. It refuses document types, entities of its own and
//! CDATA, which spreadsheets never write and which other readers may understand differently.
//!
//! A workbook may hold elements that Excel is told to ignore, in a namespace of their own.
//! Reading them would show the contract a cell that nobody sees on screen. So only the
//! elements in the namespace of the first one are read; see [`Reader::strict`].
//!
//! Inside, `None` means "damaged". It becomes a [`Refusal`] in one place, because the
//! network charges for every call written in a function, made or not.

use crate::limits;
use crate::refusal::{Reason, Refusal, Text};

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
    /// What is left to read.
    rest: &'a [u8],
    /// The names of the elements around us, and how many there are.
    open: [&'a [u8]; limits::XML_DEPTH],
    depth: usize,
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
    cut(name, b':').unwrap_or((&[], name))
}

/// Whether an element gives another meaning to `prefix`, for itself and what it holds.
#[inline(never)]
fn redefines(attributes: &[u8], prefix: &[u8]) -> bool {
    let mut rest = attributes;
    while let Some((_, after)) = cut(rest, b'x') {
        rest = after;
        if let Some(after) = after.strip_prefix(b"mlns") {
            let declared = after.strip_prefix(b":").unwrap_or(after);
            let mut words = declared.split(|c| *c == b'=' || is_space(*c));
            if words.next() == Some(prefix) {
                return true;
            }
        }
    }
    false
}

fn is_space(c: u8) -> bool {
    matches!(c, b' ' | b'\t' | b'\r' | b'\n')
}

/// The first place where `byte` is, or the length of the text.
#[inline(never)]
fn find(byte: u8, text: &[u8]) -> usize {
    text.iter().position(|c| *c == byte).unwrap_or(text.len())
}

#[inline(never)]
fn name_end(tag: &[u8]) -> usize {
    tag.iter().position(|c| is_space(*c)).unwrap_or(tag.len())
}

/// The text before and after the first `byte`, if there is one.
#[inline(never)]
fn cut(text: &[u8], byte: u8) -> Option<(&[u8], &[u8])> {
    let (before, after) = text.split_at_checked(find(byte, text))?;
    Some((before, after.get(1..)?))
}

/// Where a tag ends, and whether there is an `x` on the way: without one, it cannot
/// declare a namespace. A `>` inside quotes does not count.
#[inline(never)]
fn tag_end(text: &[u8]) -> Option<(usize, bool)> {
    let mut quote = b'>';
    let mut declares = false;
    let end = text.iter().position(|c| {
        // Outside quotes, `quote` is the end of the tag itself.
        let found = *c == quote;
        if found {
            quote = b'>';
        } else if quote == b'>' && matches!(*c, b'"' | b'\'') {
            quote = *c;
        }
        declares |= *c == b'x';
        found && *c == b'>'
    })?;
    Some((end, declares))
}

impl<'a> Reader<'a> {
    pub fn new(source: &'a [u8]) -> Self {
        let rest = source.strip_prefix(b"\xef\xbb\xbf").unwrap_or(source);
        Reader { rest, open: [&[]; limits::XML_DEPTH], depth: 0, closing: None, prefix: None, strict: false }
    }

    pub fn event(&mut self) -> Result<Event<'a>, Refusal> {
        self.step().ok_or_else(damaged)
    }

    /// Text up to the end of the element just opened, which holds nothing else.
    pub fn text(&mut self) -> Result<Text, Refusal> {
        self.read_text().ok_or_else(damaged)
    }

    /// The text of `<v>text</v></c>`, when that is all that is left of the element just
    /// opened, and nothing in it is written with `&`. Most cells look like this, and it
    /// costs five times less than going through each event, for the same result.
    #[inline(never)]
    pub fn lone_child(&mut self, name: &[u8], opening: &[u8], closing: &[u8]) -> Option<&'a [u8]> {
        let level = self.depth.checked_sub(1)?;
        if self.closing.is_some() || *self.open.get(level)? != name {
            return None;
        }
        let inside = self.rest.strip_prefix(opening)?;
        let (text, after) = inside.split_at_checked(find(b'<', inside))?;
        let after = after.strip_prefix(closing)?;
        if text.contains(&b'&') {
            return None;
        }
        (self.rest, self.depth) = (after, level);
        Some(text)
    }

    /// Passes over the element just opened and everything inside.
    pub fn skip(&mut self) -> Result<(), Refusal> {
        self.pass().ok_or_else(damaged)
    }

    #[inline(never)]
    fn step(&mut self) -> Option<Event<'a>> {
        if let Some(name) = self.closing.take() {
            return Some(Event::Close(name));
        }
        loop {
            match self.rest {
                [] => return (self.depth == 0).then_some(Event::End),
                [b'<', b'/', rest @ ..] => return self.close_tag(rest),
                [b'<', b'?', ..] => self.skip_past(b"?>")?,
                [b'<', b'!', b'-', b'-', ..] => self.skip_past(b"-->")?,
                [b'<', b'!', ..] => return None,
                [b'<', rest @ ..] => match self.open_tag(rest)? {
                    Some(element) => return Some(Event::Open(element)),
                    None if self.strict => return None,
                    None => self.pass()?,
                },
                text => {
                    let (text, rest) = text.split_at_checked(find(b'<', text))?;
                    self.rest = rest;
                    return Some(Event::Text(text));
                }
            }
        }
    }

    #[inline(never)]
    fn read_text(&mut self) -> Option<Text> {
        let mut text = Text::new();
        loop {
            match self.step()? {
                Event::Text(part) => unescape_into(part, &mut text)?,
                Event::Close(_) => return Some(text),
                Event::Open(_) | Event::End => return None,
            }
        }
    }

    #[inline(never)]
    fn pass(&mut self) -> Option<()> {
        let level = |reader: &Self| reader.depth + reader.closing.is_some() as usize;
        let start = level(self);
        loop {
            match self.step()? {
                Event::Close(_) if level(self) < start => return Some(()),
                Event::End => return None,
                _ => {}
            }
        }
    }

    #[inline(never)]
    fn skip_past(&mut self, mark: &[u8]) -> Option<()> {
        let found = self.rest.windows(mark.len()).position(|window| window == mark)?;
        self.rest = self.rest.get(found + mark.len()..)?;
        Some(())
    }

    #[inline(never)]
    fn close_tag(&mut self, text: &'a [u8]) -> Option<Event<'a>> {
        let (name, rest) = cut(text, b'>')?;
        self.rest = rest;
        self.depth = self.depth.checked_sub(1)?;
        let name = name.trim_ascii_end();
        (self.open.get(self.depth)? == &name).then(|| Event::Close(split_name(name).1))
    }

    /// `Some(None)` for an element of another namespace.
    #[inline(never)]
    fn open_tag(&mut self, text: &'a [u8]) -> Option<Option<Element<'a>>> {
        let (end, declares) = tag_end(text)?;
        let (tag, rest) = text.split_at_checked(end)?;
        self.rest = rest.get(1..)?;
        let (inside, empty) = match tag {
            [inside @ .., b'/'] => (inside, true),
            _ => (tag, false),
        };
        let (name, attributes) = inside.split_at_checked(name_end(inside))?;
        if name.is_empty() {
            return None;
        }
        let (prefix, local) = split_name(name);
        if empty {
            self.closing = Some(local);
        } else {
            *self.open.get_mut(self.depth)? = name;
            self.depth += 1;
        }
        let known = match self.prefix.replace(self.prefix.unwrap_or(prefix)) {
            Some(first) => prefix == first && !(declares && redefines(attributes, first)),
            None => true,
        };
        Some(known.then_some(Element { name: local, attributes }))
    }
}

/// Reads the next `name="value"`.
#[inline(never)]
fn next_attribute<'a>(rest: &mut &'a [u8]) -> Option<(&'a [u8], &'a [u8])> {
    let (key, after) = rest.split_at_checked(find(b'=', rest))?;
    let [b'=', after @ ..] = after else { return None };
    let [quote @ (b'"' | b'\''), after @ ..] = after.trim_ascii_start() else { return None };
    let (value, after) = after.split_at_checked(find(*quote, after))?;
    let [_, after @ ..] = after else { return None };
    *rest = after;
    Some((key.trim_ascii(), value))
}

impl<'a> Element<'a> {
    /// The raw value of an attribute.
    #[inline(never)]
    pub fn attribute(&self, name: &[u8]) -> Option<&'a [u8]> {
        let mut rest = self.attributes;
        loop {
            let (key, value) = next_attribute(&mut rest)?;
            if key == name {
                return Some(value);
            }
        }
    }

    /// The raw values of two attributes with names of one letter.
    #[inline(never)]
    pub fn pair(&self, names: [u8; 2]) -> [Option<&'a [u8]>; 2] {
        let mut rest = self.attributes;
        let [mut first, mut second] = [None; 2];
        while let Some((key, value)) = next_attribute(&mut rest) {
            if let [letter] = key {
                if *letter == names[0] {
                    first = first.or(Some(value));
                } else if *letter == names[1] {
                    second = second.or(Some(value));
                }
            }
        }
        [first, second]
    }

    /// The value of `r:id`, whatever the prefix. `None` if there are two of them.
    pub fn relation_id(&self) -> Option<&'a [u8]> {
        let mut rest = self.attributes;
        let mut found = None;
        while let Some((key, value)) = next_attribute(&mut rest) {
            let (prefix, local) = split_name(key);
            if local == b"id" && !prefix.is_empty() && prefix != b"xmlns" && found.replace(value).is_some() {
                return None;
            }
        }
        found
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
    unescape_into(raw, &mut text).ok_or_else(damaged)?;
    Ok(text)
}

fn unescape_into(raw: &[u8], text: &mut Text) -> Option<()> {
    let mut rest = raw;
    while let Some((before, after)) = cut(rest, b'&') {
        text.extend_from_slice(before);
        let (entity, after) = cut(after, b';')?;
        rest = after;
        text.push(match entity {
            b"lt" => b'<',
            b"gt" => b'>',
            b"amp" => b'&',
            b"quot" => b'"',
            b"apos" => b'\'',
            [b'#', code @ ..] => {
                text.extend_from_slice(char_from_code(code)?.encode_utf8(&mut [0; 4]).as_bytes());
                continue;
            }
            _ => return None,
        });
    }
    text.extend_from_slice(rest);
    Some(())
}

fn char_from_code(code: &[u8]) -> Option<char> {
    let value = match code {
        [b'x', digits @ ..] if !digits.is_empty() && digits.len() <= 6 => {
            digits.iter().try_fold(0u32, |n, c| Some(n * 16 + (*c as char).to_digit(16)?))?
        }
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
            match reader.event().unwrap() {
                Event::Open(element) => return element,
                Event::End => panic!("no element"),
                _ => {}
            }
        }
    }

    #[test]
    fn reads_attributes_whatever_the_style() {
        let e = opened(
            b"<?xml version='1.0'?><!-- > --><x:c r = 'A1' t=\"s\" xmlns:q=\"u\" r:id='rId1' q:t='n' f=\"a>b\"/>",
        );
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
        assert!(matches!(reader.event().unwrap(), Event::Open(_)));
        assert_eq!(reader.text().unwrap(), "1 < 2 é€&".as_bytes());
        assert!(matches!(reader.event().unwrap(), Event::End));
        let mut reader = Reader::new(b"<a>1<b>2</b></a>");
        reader.event().unwrap();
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
                    match reader.event()? {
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
        reader.event().unwrap();
        reader.event().unwrap();
        reader.skip().unwrap();
        assert!(matches!(reader.event().unwrap(), Event::Open(e) if e.name == b"c"));
        reader.skip().unwrap();
        assert!(matches!(reader.event().unwrap(), Event::Close(b"a")));
    }

    #[test]
    fn refuses_what_spreadsheets_never_write() {
        for source in [
            &b"<a>"[..],
            b"<a></b>",
            b"</a>",
            b"<a",
            b"<!DOCTYPE a><a/>",
            b"<a><![CDATA[x]]></a>",
            b"< a/>",
            b"<a>&x;</a>",
            b"<a>&#xD800;</a>",
            b"<a>&lt</a>",
        ] {
            let mut reader = Reader::new(source);
            let mut depth = 0;
            let failed = loop {
                match reader.event() {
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
