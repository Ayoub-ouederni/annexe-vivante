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
struct DefinedName {
    name: Text,
    /// Set when the name exists on one sheet only.
    sheet: Option<u16>,
    /// `None` if it stands for something else: only a formula that uses it is refused.
    meaning: Option<Op>,
}

/// What a formula may refer to by name.
#[derive(Clone, Debug, Default)]
pub struct Names {
    pub sheets: Vec<Text>,
    /// In lower case, sorted by name, then by sheet.
    defined: Vec<DefinedName>,
}

/// Why a formula cannot be used, and the piece of it that is at fault.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Problem {
    pub reason: Reason,
    pub found: Text,
}

impl DefinedName {
    fn key(&self) -> (&[u8], Option<u16>) {
        (&self.name, self.sheet)
    }
}

impl Names {
    pub fn count(&self) -> usize {
        self.defined.len()
    }

    /// Gives a meaning to a name. `false` if it already has one, or if there are too many.
    /// The sheets must be known.
    pub fn define(&mut self, name: &[u8], sheet: Option<u16>, formula: &[u8]) -> bool {
        let defined = DefinedName { name: name.to_ascii_lowercase(), sheet, meaning: self.meaning(formula) };
        let place = self.defined.partition_point(|other| other.key() < defined.key());
        let known = self.defined.get(place).is_some_and(|other| other.key() == defined.key());
        if known || self.defined.len() == limits::DEFINED_NAMES {
            return false;
        }
        self.defined.insert(place, defined);
        true
    }

    pub fn sheet(&self, name: &[u8]) -> Option<u16> {
        self.sheets.iter().position(|sheet| sheet.eq_ignore_ascii_case(name)).map(|i| i as u16)
    }

    /// A name of the current sheet wins over one of the whole workbook.
    fn defined(&self, name: &[u8], sheet: u16) -> Option<&DefinedName> {
        let name = name.to_ascii_lowercase();
        let find = |sheet| {
            let key = (name.as_slice(), sheet);
            let place = self.defined.partition_point(|other| other.key() < key);
            self.defined.get(place).filter(|other| other.key() == key)
        };
        find(Some(sheet)).or_else(|| find(None))
    }

    /// A name can stand for a number, a cell or a range. No expression, and no reference
    /// that would move with the cell that uses it.
    fn meaning(&self, formula: &[u8]) -> Option<Op> {
        if formula.len() > limits::DEFINITION_BYTES {
            return None;
        }
        let mut parser = Parser::new(formula, self, 0);
        parser.advance()?;
        match &parser.token {
            Token::Number(digits) => Number::parse(digits).map(Op::Number),
            Token::Sheet(name) => {
                let sheet = self.sheet(name)?;
                parser.advance()?;
                let Token::Corner(corner) = parser.token else { return None };
                parser.area(sheet, corner)?;
                (corner.is_fixed() && matches!(parser.token, Token::End)).then(|| parser.output.pop())?
            }
            _ => None,
        }
    }
}

pub fn compile(formula: &[u8], names: &Names, sheet: u16) -> Result<Vec<Op>, Problem> {
    if formula.len() > limits::FORMULA_BYTES {
        return Err(Problem { reason: Reason::TooMuchWork, found: formula.to_vec() });
    }
    let mut parser = Parser::new(formula, names, sheet);
    if parser.whole().is_some() {
        return Ok(parser.output);
    }
    let unsupported = || Problem { reason: Reason::UnsupportedFormula, found: formula.to_vec() };
    Err(parser.problem.unwrap_or_else(unsupported))
}

/// The parser stops at the first thing it does not understand, with `None`. If there is
/// more to say than "unsupported formula", it is in `problem`.
struct Parser<'a> {
    tokens: Tokens<'a>,
    token: Token<'a>,
    names: &'a Names,
    sheet: u16,
    depth: u32,
    output: Vec<Op>,
    problem: Option<Problem>,
}

/// How tightly each operator holds, from loosest to tightest.
#[inline(never)]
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
    fn new(source: &'a [u8], names: &'a Names, sheet: u16) -> Self {
        let tokens = Tokens::new(source);
        Parser { tokens, token: Token::End, names, sheet, depth: 0, output: Vec::new(), problem: None }
    }

    #[inline(never)]
    fn whole(&mut self) -> Option<()> {
        self.advance()?;
        self.expression(0)?;
        matches!(self.token, Token::End).then_some(())
    }

    #[inline(never)]
    fn advance(&mut self) -> Option<()> {
        self.token = self.tokens.token()?;
        Some(())
    }

    #[inline(never)]
    fn write(&mut self, op: Op) {
        self.output.push(op);
    }

    /// Writes an operand and moves on.
    fn single(&mut self, op: Op) -> Option<()> {
        self.write(op);
        self.advance()
    }

    #[inline(never)]
    fn fail<T>(&mut self, reason: Reason, found: &[u8]) -> Option<T> {
        self.problem = Some(Problem { reason, found: found.to_vec() });
        None
    }

    /// Whether the current token is this symbol. If so, moves on.
    #[inline(never)]
    fn take(&mut self, symbol: u8) -> Option<bool> {
        let found = matches!(self.token, Token::Symbol(other) if other == symbol);
        if found {
            self.advance()?;
        }
        Some(found)
    }

    fn expect(&mut self, symbol: u8) -> Option<()> {
        self.take(symbol)?.then_some(())
    }

    /// Reads operands and operators, stopping at operators weaker than `weakest`.
    #[inline(never)]
    fn expression(&mut self, weakest: u8) -> Option<()> {
        if self.depth >= limits::FORMULA_DEPTH {
            return None;
        }
        self.depth += 1;
        match self.token {
            Token::Symbol(sign @ (b'-' | b'+')) => self.signed(sign)?,
            _ => self.operand()?,
        }
        while self.operator(weakest)? {}
        self.depth -= 1;
        Some(())
    }

    #[inline(never)]
    fn signed(&mut self, sign: u8) -> Option<()> {
        self.advance()?;
        self.expression(SIGN_STRENGTH)?;
        if sign == b'-' {
            self.write(Op::Negate);
        }
        Some(())
    }

    /// Reads an operator and what follows it, unless it is weaker than `weakest`.
    #[inline(never)]
    fn operator(&mut self, weakest: u8) -> Option<bool> {
        if self.take(b'%')? {
            self.write(Op::Percent);
            return Some(true);
        }
        let Some((operator, strength)) = binary(&self.token).filter(|found| found.1 >= weakest) else {
            return Some(false);
        };
        self.advance()?;
        self.expression(strength + 1)?;
        self.write(Op::Binary(operator));
        Some(true)
    }

    #[inline(never)]
    fn operand(&mut self) -> Option<()> {
        if let Token::Corner(corner) = self.token {
            return self.area(self.sheet, corner);
        }
        match core::mem::replace(&mut self.token, Token::End) {
            Token::Number(digits) => self.number(digits),
            Token::Text(text) => self.single(Op::Text(text)),
            Token::Error(text) => self.single(Op::Error(Error::parse(text)?)),
            Token::Symbol(b'(') => {
                self.advance()?;
                self.expression(0)?;
                self.expect(b')')
            }
            Token::Sheet(name) => self.on_sheet(&name),
            Token::Function(name) => self.call(name),
            Token::Word(word) => self.word(word),
            _ => None,
        }
    }

    #[inline(never)]
    fn number(&mut self, digits: &[u8]) -> Option<()> {
        match Number::parse(digits) {
            Some(number) => self.single(Op::Number(number)),
            None => self.fail(Reason::NumberOutOfRange, digits),
        }
    }

    #[inline(never)]
    fn on_sheet(&mut self, name: &[u8]) -> Option<()> {
        let sheet = self.names.sheet(name)?;
        self.advance()?;
        match self.token {
            Token::Corner(corner) => self.area(sheet, corner),
            _ => None,
        }
    }

    #[inline(never)]
    fn area(&mut self, sheet: u16, first: Corner) -> Option<()> {
        self.advance()?;
        let mut last = first;
        if self.take(b':')? {
            let Token::Corner(corner) = self.token else { return None };
            last = corner;
            self.advance()?;
        }
        self.write(Op::Area(rectangle(sheet, first, last)?, Reading::Grid));
        Some(())
    }

    #[inline(never)]
    fn call(&mut self, name: &'a [u8]) -> Option<()> {
        let function = match Function::find(name) {
            Ok(function) => function,
            Err(problem) => {
                self.problem = Some(problem);
                return None;
            }
        };
        self.advance()?;
        let mut count = 0u8;
        if !self.take(b')')? {
            loop {
                self.argument(function, count)?;
                count = count.checked_add(1)?;
                if !self.take(b',')? {
                    break self.expect(b')')?;
                }
            }
        }
        if !function.accepts(count) {
            return None;
        }
        self.write(Op::Call(function, count));
        Some(())
    }

    #[inline(never)]
    fn argument(&mut self, function: Function, position: u8) -> Option<()> {
        let start = self.output.len();
        if matches!(self.token, Token::Symbol(b',' | b')')) {
            self.write(Op::Missing);
        } else {
            self.expression(0)?;
        }
        // An area given alone to `SUM` and the like is only read for its numbers.
        if let [Op::Area(_, reading)] = self.output.get_mut(start..)? {
            if function.reads_numbers(position) {
                *reading = Reading::Numbers;
            }
        }
        Some(())
    }

    /// `TRUE`, `FALSE`, or a defined name, replaced by what it stands for.
    #[inline(never)]
    fn word(&mut self, word: &'a [u8]) -> Option<()> {
        if word.eq_ignore_ascii_case(b"TRUE") || word.eq_ignore_ascii_case(b"FALSE") {
            return self.single(Op::Bool(word.len() == 4));
        }
        match self.names.defined(word, self.sheet).and_then(|defined| defined.meaning.clone()) {
            Some(op) => self.single(op),
            None => self.fail(Reason::UnsupportedFormula, word),
        }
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
