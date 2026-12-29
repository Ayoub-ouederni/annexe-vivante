//! Cuts a formula into tokens, and rewrites the cell references inside a formula.

use crate::limits;
use crate::refusal::{column_name, push_number, Text};

/// One corner of a reference: `$B9` is column 2 (fixed), row 9. `B:B` has no row.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Corner {
    pub row: Option<Line>,
    pub column: Option<Line>,
}

/// A row or a column number, and whether a `$` holds it in place.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Line {
    pub index: u32,
    pub fixed: bool,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Token<'a> {
    Number(&'a [u8]),
    Text(Text),
    /// `Terms!` or `'My terms'!`
    Sheet(Text),
    /// The name before an opening parenthesis, which is consumed too.
    Function(&'a [u8]),
    Corner(Corner),
    /// `TRUE`, or a name given to a cell.
    Word(&'a [u8]),
    /// `#N/A` and friends.
    Error(&'a [u8]),
    /// One of `+ - * / ^ & % ( ) , : = < >`.
    Symbol(u8),
    /// `<>`, `<=`, `>=`.
    Pair(u8, u8),
    End,
}

pub struct Tokens<'a> {
    source: &'a [u8],
    /// What is left to read.
    rest: &'a [u8],
    /// The previous token was half of `B:B` or `4:9`, waiting for its other half.
    line_pending: bool,
}

fn is_space(c: &u8) -> bool {
    matches!(c, b' ' | b'\t' | b'\r' | b'\n')
}

fn is_part_of_a_word(c: &u8) -> bool {
    matches!(c, b'0'..=b'9' | b'A'..=b'Z' | b'a'..=b'z' | b'$' | b'_' | b'\\' | b'.' | b'?' | 0x80..)
}

/// How many bytes at the start are of some kind.
#[inline(always)]
fn count(text: &[u8], kind: fn(&u8) -> bool) -> usize {
    text.iter().take_while(|c| kind(c)).count()
}

impl<'a> Tokens<'a> {
    pub fn new(source: &'a [u8]) -> Self {
        Tokens { source, rest: source, line_pending: false }
    }

    /// Where we are in the formula.
    pub fn at(&self) -> usize {
        self.source.len() - self.rest.len()
    }

    /// The next byte, or 0 at the end.
    fn peek(&self) -> u8 {
        self.rest.first().copied().unwrap_or(0)
    }

    /// Moves forward and gives back what was passed over.
    #[inline(never)]
    fn pass(&mut self, length: usize) -> Option<&'a [u8]> {
        let (passed, rest) = self.rest.split_at_checked(length)?;
        self.rest = rest;
        Some(passed)
    }

    /// The next token, or `None` if the text is not a formula we know how to read.
    #[inline(never)]
    pub fn token(&mut self) -> Option<Token<'a>> {
        if is_space(&self.peek()) {
            self.pass(count(self.rest, is_space))?;
        }
        let [first, ..] = self.rest else { return Some(Token::End) };
        let second_half = *first != b':' && core::mem::take(&mut self.line_pending);
        match first {
            b'0'..=b'9' | b'.' => self.number_or_row(second_half),
            b'$' | b'_' | b'\\' | b'A'..=b'Z' | b'a'..=b'z' | 0x80.. => self.word(second_half),
            b'"' | b'\'' | b'#' => self.marked(*first),
            _ => self.symbol(*first),
        }
    }

    /// `"text"`, `'My terms'!`, `#N/A`.
    #[inline(never)]
    fn marked(&mut self, mark: u8) -> Option<Token<'a>> {
        if mark == b'#' {
            let rest = self.rest;
            let known = crate::value::Error::ALL.into_iter().find(|error| rest.starts_with(error.text()))?;
            return self.pass(known.text().len()).map(Token::Error);
        }
        let text = self.quoted(mark)?;
        if mark == b'"' {
            return Some(Token::Text(text));
        }
        (self.pass(1)? == b"!").then_some(Token::Sheet(text))
    }

    /// Inside quotes, a double quote stands for one.
    fn quoted(&mut self, quote: u8) -> Option<Text> {
        let mut text = Text::new();
        self.pass(1)?;
        loop {
            text.extend_from_slice(self.pass(self.rest.iter().position(|c| *c == quote)?)?);
            self.pass(1)?;
            if self.peek() != quote {
                return Some(text);
            }
            text.push(quote);
            self.pass(1)?;
        }
    }

    #[inline(never)]
    fn number_or_row(&mut self, second_half: bool) -> Option<Token<'a>> {
        let digits = |text: &[u8]| count(text, u8::is_ascii_digit);
        let rest = self.rest;
        let mut length = digits(rest);
        if second_half || rest.get(length) == Some(&b':') {
            self.line_pending = !second_half;
            return parse_corner(self.pass(length)?).map(Token::Corner);
        }
        if let Some([b'.', decimals @ ..]) = rest.get(length..) {
            length += 1 + digits(decimals);
        }
        if let Some([b'e' | b'E', power @ ..]) = rest.get(length..) {
            let signed = matches!(power, [b'+' | b'-', ..]) as usize;
            let power = power.get(signed..).map_or(0, digits);
            if power > 0 {
                length += 1 + signed + power;
            }
        }
        self.pass(length).map(Token::Number)
    }

    #[inline(never)]
    fn word(&mut self, second_half: bool) -> Option<Token<'a>> {
        let word = self.pass(count(self.rest, is_part_of_a_word))?;
        match self.peek() {
            b'!' => {
                self.pass(1)?;
                return Some(Token::Sheet(word.to_vec()));
            }
            b'(' => {
                self.pass(1)?;
                return Some(Token::Function(word));
            }
            // `Table1[Amount]`, `[1]Sheet!A1`
            b'[' => return None,
            _ => {}
        }
        match parse_corner(word) {
            Some(corner) if corner.row.is_some() && corner.column.is_some() => Some(Token::Corner(corner)),
            Some(corner) if second_half || self.peek() == b':' => {
                self.line_pending = !second_half;
                Some(Token::Corner(corner))
            }
            _ => Some(Token::Word(word)),
        }
    }

    #[inline(never)]
    fn symbol(&mut self, first: u8) -> Option<Token<'a>> {
        self.pass(1)?;
        let second = self.peek();
        if matches!((first, second), (b'<', b'>' | b'=') | (b'>', b'=')) {
            self.pass(1)?;
            return Some(Token::Pair(first, second));
        }
        b"+-*/^&%(),:=<>".contains(&first).then_some(Token::Symbol(first))
    }
}

/// Reads `B9`, `$B$9`, `B`, `$9`. `None` if it is something else.
pub fn parse_corner(word: &[u8]) -> Option<Corner> {
    let mut rest = word;
    let dollar = |rest: &mut &[u8]| match rest.split_first() {
        Some((b'$', tail)) => {
            *rest = tail;
            true
        }
        _ => false,
    };
    let mut fixed = dollar(&mut rest);
    let letters = rest.iter().take_while(|c| c.is_ascii_alphabetic()).count();
    let mut column = None;
    if letters > 0 {
        if letters > 3 {
            return None;
        }
        let index = rest[..letters].iter().fold(0, |n, c| n * 26 + (c.to_ascii_uppercase() - b'A') as u32 + 1);
        if index > limits::COLUMNS {
            return None;
        }
        column = Some(Line { index, fixed });
        rest = &rest[letters..];
        fixed = dollar(&mut rest);
        if rest.is_empty() {
            return (!fixed).then_some(Corner { row: None, column });
        }
    }
    if rest.is_empty() || rest.len() > 7 || rest[0] == b'0' || !rest.iter().all(u8::is_ascii_digit) {
        return None;
    }
    let index = rest.iter().fold(0, |n, c| n * 10 + (c - b'0') as u32);
    (index <= limits::ROWS).then_some(Corner { row: Some(Line { index, fixed }), column })
}

/// What to do with a reference, given the sheet it names. `None` to give up.
pub type Change<'a> = dyn FnMut(Option<&[u8]>, Corner) -> Option<Corner> + 'a;

/// Copies a formula, giving each reference to `change`. `None` if the formula cannot be
/// read or if `change` gives up.
pub fn rewrite(formula: &[u8], change: &mut Change) -> Option<Text> {
    let mut tokens = Tokens::new(formula);
    let mut output = Text::with_capacity(formula.len() + 8);
    let mut sheet: Option<Text> = None;
    // The sheet name also covers the second corner of `Terms!A1:B2`.
    let mut in_range = false;
    loop {
        let start = tokens.at();
        let token = tokens.token()?;
        match token {
            Token::End => return Some(output),
            Token::Corner(corner) => {
                let spaces = formula[start..tokens.at()].iter().take_while(|c| c.is_ascii_whitespace()).count();
                output.extend_from_slice(&formula[start..start + spaces]);
                write_corner(&mut output, change(sheet.as_deref(), corner)?);
                in_range = tokens.peek() == b':';
                if !in_range {
                    sheet = None;
                }
                continue;
            }
            Token::Sheet(name) => sheet = Some(name),
            Token::Symbol(b':') if in_range => {}
            _ => sheet = None,
        }
        output.extend_from_slice(&formula[start..tokens.at()]);
    }
}

fn write_corner(output: &mut Text, corner: Corner) {
    if let Some(column) = corner.column {
        if column.fixed {
            output.push(b'$');
        }
        output.extend_from_slice(&column_name(column.index));
    }
    if let Some(row) = corner.row {
        if row.fixed {
            output.push(b'$');
        }
        push_number(output, row.index);
    }
}

/// The formula as it would read if copied `rows` down and `columns` right.
/// This is how a file stores a formula stretched over many cells.
pub fn copy_to(formula: &[u8], rows: i64, columns: i64) -> Option<Text> {
    let moved = |line: Option<Line>, by: i64, last: u32| match line {
        Some(Line { index, fixed: false }) => {
            let index = index as i64 + by;
            (1..=last as i64).contains(&index).then_some(Some(Line { index: index as u32, fixed: false }))
        }
        other => Some(other),
    };
    rewrite(formula, &mut |_, corner| {
        Some(Corner {
            row: moved(corner.row, rows, limits::ROWS)?,
            column: moved(corner.column, columns, limits::COLUMNS)?,
        })
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn copied(formula: &str, rows: i64, columns: i64) -> Option<alloc::string::String> {
        copy_to(formula.as_bytes(), rows, columns).map(|text| alloc::string::String::from_utf8(text).unwrap())
    }

    #[test]
    fn copies_formulas_like_a_spreadsheet() {
        for (formula, expected) in [
            ("A1+$A1+A$1+$A$1", "B3+$A3+B$1+$A$1"),
            ("SUM(A1:B2, 'It''s A1'!C3:D4)", "SUM(B3:C4, 'It''s A1'!D5:E6)"),
            ("IF(A1=\"A1\",LOG10(5),1.5E-3)", "IF(B3=\"A1\",LOG10(5),1.5E-3)"),
            ("SUM(B:B)/SUM($4:4)", "SUM(C:C)/SUM($4:6)"),
            ("Terms!A1:A9*rate_1", "Terms!B3:B11*rate_1"),
            ("A1%-#N/A", "B3%-#N/A"),
        ] {
            assert_eq!(copied(formula, 2, 1).as_deref(), Some(expected));
        }
        assert_eq!(copied("A1", -1, 0), None);
        assert_eq!(copied("Table1[Amount]", 1, 0), None);
        assert_eq!(copied("\"open", 1, 0), None);
    }

    #[test]
    fn reads_corners() {
        assert!(parse_corner(b"XFD1048576").is_some());
        for word in [&b"XFE1"[..], b"A0", b"A1048577", b"AAAA1", b"A1B", b"$", b"A$", b"", b"1A"] {
            assert_eq!(parse_corner(word), None, "{}", core::str::from_utf8(word).unwrap());
        }
    }
}
