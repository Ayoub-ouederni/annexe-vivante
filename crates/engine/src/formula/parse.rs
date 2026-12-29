//! From the text of a formula to a list of operations.

use super::token::{Corner, Token, Tokens};
use super::{Area, Binary, Function, Op, Reading};
use crate::limits;
use crate::number::Number;
use crate::refusal::{Reason, Text};
use crate::value::Error;
use alloc::vec::Vec;

/// A name given to a cell, a range or a number, such as `Commission`.
#[derive(Clone, Debug)]
pub struct DefinedName {
    pub name: Text,
    /// Set when the name exists on one sheet only.
    pub sheet: Option<u16>,
    pub formula: Text,
}

/// What a formula may refer to by name.
#[derive(Clone, Debug, Default)]
pub struct Names {
    pub sheets: Vec<Text>,
    pub defined: Vec<DefinedName>,
}

/// Why a formula cannot be used, and the piece of it that is at fault.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Problem {
    pub reason: Reason,
    pub found: Text,
}

impl Names {
    pub fn sheet(&self, name: &[u8]) -> Option<u16> {
        self.sheets.iter().position(|sheet| sheet.eq_ignore_ascii_case(name)).map(|i| i as u16)
    }

    /// A name of the current sheet wins over one of the whole workbook.
    fn defined(&self, name: &[u8], sheet: u16) -> Option<&DefinedName> {
        let matches = |wanted: Option<u16>| {
            self.defined.iter().find(move |d| d.sheet == wanted && d.name.eq_ignore_ascii_case(name))
        };
        matches(Some(sheet)).or_else(|| matches(None))
    }
}

pub fn compile(formula: &[u8], names: &Names, sheet: u16) -> Result<Vec<Op>, Problem> {
    if formula.len() > limits::FORMULA_BYTES {
        return Err(Problem { reason: Reason::TooMuchWork, found: formula.to_vec() });
    }
    let mut parser = Parser::new(formula, names, sheet)?;
    parser.expression(0)?;
    if parser.token != Token::End {
        return Err(parser.unsupported());
    }
    Ok(parser.output)
}

struct Parser<'a> {
    source: &'a [u8],
    tokens: Tokens<'a>,
    token: Token<'a>,
    names: &'a Names,
    sheet: u16,
    depth: u32,
    output: Vec<Op>,
}

/// How tightly each operator holds, from loosest to tightest.
fn binary(token: &Token) -> Option<(Binary, u8)> {
    Some(match token {
        Token::Symbol(b'=') => (Binary::Equal, 1),
        Token::Symbol(b'<') => (Binary::Less, 1),
        Token::Symbol(b'>') => (Binary::Greater, 1),
        Token::Pair(b'<', b'>') => (Binary::NotEqual, 1),
        Token::Pair(b'<', _) => (Binary::LessOrEqual, 1),
        Token::Pair(..) => (Binary::GreaterOrEqual, 1),
        Token::Symbol(b'&') => (Binary::Join, 2),
        Token::Symbol(b'+') => (Binary::Add, 3),
        Token::Symbol(b'-') => (Binary::Subtract, 3),
        Token::Symbol(b'*') => (Binary::Multiply, 4),
        Token::Symbol(b'/') => (Binary::Divide, 4),
        Token::Symbol(b'^') => (Binary::Power, 5),
        _ => return None,
    })
}

/// Tighter than any binary operator: in a spreadsheet, `-2^2` is 4.
const SIGN_STRENGTH: u8 = 6;

impl<'a> Parser<'a> {
    fn new(source: &'a [u8], names: &'a Names, sheet: u16) -> Result<Self, Problem> {
        let mut parser =
            Parser { source, tokens: Tokens::new(source), token: Token::End, names, sheet, depth: 0, output: Vec::new() };
        parser.advance()?;
        Ok(parser)
    }

    fn unsupported(&self) -> Problem {
        Problem { reason: Reason::UnsupportedFormula, found: self.source.to_vec() }
    }

    fn advance(&mut self) -> Result<(), Problem> {
        self.token = self.tokens.next().ok_or_else(|| self.unsupported())?;
        Ok(())
    }

    fn expect(&mut self, symbol: u8) -> Result<(), Problem> {
        if self.token != Token::Symbol(symbol) {
            return Err(self.unsupported());
        }
        self.advance()
    }

    /// Reads operands and operators, stopping at operators weaker than `weakest`.
    fn expression(&mut self, weakest: u8) -> Result<(), Problem> {
        self.depth += 1;
        if self.depth > limits::FORMULA_DEPTH {
            return Err(self.unsupported());
        }
        match self.token {
            Token::Symbol(b'-') => {
                self.advance()?;
                self.expression(SIGN_STRENGTH)?;
                self.output.push(Op::Negate);
            }
            Token::Symbol(b'+') => {
                self.advance()?;
                self.expression(SIGN_STRENGTH)?;
            }
            _ => self.operand()?,
        }
        loop {
            if self.token == Token::Symbol(b'%') {
                self.advance()?;
                self.output.push(Op::Percent);
                continue;
            }
            let Some((operator, strength)) = binary(&self.token) else { break };
            if strength < weakest {
                break;
            }
            self.advance()?;
            self.expression(strength + 1)?;
            self.output.push(Op::Binary(operator));
        }
        self.depth -= 1;
        Ok(())
    }

    fn operand(&mut self) -> Result<(), Problem> {
        match core::mem::replace(&mut self.token, Token::End) {
            Token::Number(digits) => {
                let number = Number::parse(digits)
                    .ok_or_else(|| Problem { reason: Reason::NumberOutOfRange, found: digits.to_vec() })?;
                self.output.push(Op::Number(number));
                self.advance()
            }
            Token::Text(text) => {
                self.output.push(Op::Text(text));
                self.advance()
            }
            Token::Error(text) => {
                self.output.push(Op::Error(Error::parse(text).ok_or_else(|| self.unsupported())?));
                self.advance()
            }
            Token::Symbol(b'(') => {
                self.advance()?;
                self.expression(0)?;
                self.expect(b')')
            }
            Token::Sheet(name) => {
                let sheet = self.names.sheet(&name).ok_or_else(|| self.unsupported())?;
                self.advance()?;
                match self.token {
                    Token::Corner(corner) => self.area(sheet, corner),
                    _ => Err(self.unsupported()),
                }
            }
            Token::Corner(corner) => self.area(self.sheet, corner),
            Token::Function(name) => self.call(name),
            Token::Word(word) => self.word(word),
            _ => Err(self.unsupported()),
        }
    }

    fn area(&mut self, sheet: u16, first: Corner) -> Result<(), Problem> {
        self.advance()?;
        let mut last = first;
        if self.token == Token::Symbol(b':') {
            self.advance()?;
            let Token::Corner(corner) = self.token else { return Err(self.unsupported()) };
            last = corner;
            self.advance()?;
        }
        let area = rectangle(sheet, first, last).ok_or_else(|| self.unsupported())?;
        self.output.push(Op::Area(area, Reading::Grid));
        Ok(())
    }

    fn call(&mut self, name: &'a [u8]) -> Result<(), Problem> {
        let function = Function::find(name)?;
        self.advance()?;
        let mut count = 0u8;
        if self.token == Token::Symbol(b')') {
            self.advance()?;
        } else {
            loop {
                let start = self.output.len();
                if matches!(self.token, Token::Symbol(b',' | b')')) {
                    self.output.push(Op::Missing);
                } else {
                    self.expression(0)?;
                }
                // An area given alone to `SUM` and the like is only read for its numbers.
                if let [Op::Area(_, reading)] = &mut self.output[start..] {
                    if function.reads_numbers(count) {
                        *reading = Reading::Numbers;
                    }
                }
                count = count.checked_add(1).ok_or_else(|| self.unsupported())?;
                match self.token {
                    Token::Symbol(b',') => self.advance()?,
                    Token::Symbol(b')') => break self.advance()?,
                    _ => return Err(self.unsupported()),
                }
            }
        }
        if !function.accepts(count) {
            return Err(self.unsupported());
        }
        self.output.push(Op::Call(function, count));
        Ok(())
    }

    /// `TRUE`, `FALSE`, or a defined name, replaced by what it stands for.
    fn word(&mut self, word: &'a [u8]) -> Result<(), Problem> {
        if word.eq_ignore_ascii_case(b"TRUE") || word.eq_ignore_ascii_case(b"FALSE") {
            self.output.push(Op::Bool(word.len() == 4));
            return self.advance();
        }
        let unknown = || Problem { reason: Reason::UnsupportedFormula, found: word.to_vec() };
        let defined = self.names.defined(word, self.sheet).ok_or_else(unknown)?;
        let mut inner = Parser::new(&defined.formula, self.names, self.sheet)?;
        let op = match inner.token {
            Token::Number(digits) => Number::parse(digits).map(Op::Number),
            Token::Sheet(ref name) => {
                let sheet = self.names.sheet(name).ok_or_else(unknown)?;
                inner.advance()?;
                match inner.token {
                    Token::Corner(corner) if corner.is_fixed() => {
                        inner.area(sheet, corner)?;
                        // Only whole references: no expression behind a name.
                        if inner.token != Token::End {
                            return Err(unknown());
                        }
                        inner.output.pop()
                    }
                    _ => None,
                }
            }
            _ => None,
        };
        self.output.push(op.ok_or_else(unknown)?);
        self.advance()
    }
}

impl Corner {
    fn is_fixed(&self) -> bool {
        self.row.is_none_or(|line| line.fixed) && self.column.is_none_or(|line| line.fixed)
    }
}

fn rectangle(sheet: u16, a: Corner, b: Corner) -> Option<Area> {
    let ends = |a: Option<super::token::Line>, b: Option<super::token::Line>, last: u32| match (a, b) {
        (Some(a), Some(b)) => Some((a.index.min(b.index), a.index.max(b.index))),
        (None, None) => Some((1, last)),
        _ => None,
    };
    let (first_row, last_row) = ends(a.row, b.row, limits::ROWS)?;
    let (first_column, last_column) = ends(a.column, b.column, limits::COLUMNS)?;
    Some(Area { sheet, first_row, first_column, last_row, last_column })
}
