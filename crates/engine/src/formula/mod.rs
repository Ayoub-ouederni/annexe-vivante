//! Formulas: from text to a short list of operations, and back to results.

mod functions;
mod machine;
mod parse;
pub mod token;

pub use functions::Function;
pub use machine::{Item, Machine};
pub use parse::{compile, Names, Problem};

use crate::number::Number;
use crate::refusal::Text;
use crate::value::Error;

/// A rectangle of cells, corners included. A single cell is a rectangle too.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Area {
    pub sheet: u16,
    pub first_row: u32,
    pub first_column: u32,
    pub last_row: u32,
    pub last_column: u32,
}

impl Area {
    pub fn rows(&self) -> u32 {
        self.last_row - self.first_row + 1
    }
    pub fn columns(&self) -> u32 {
        self.last_column - self.first_column + 1
    }
    pub fn is_single(&self) -> bool {
        self.first_row == self.last_row && self.first_column == self.last_column
    }
}

/// What a formula wants from an area.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Reading {
    /// Positions matter, as in a lookup.
    Grid,
    /// Only the numbers count, in reading order, as in `SUM`. Empty rows and labels inside
    /// the area cannot change the result, so adding some changes nobody's pay.
    Numbers,
}

/// Operations in postfix order: operands first, then what to do with them.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Op {
    Number(Number),
    Text(Text),
    Bool(bool),
    Error(Error),
    /// An argument left out, as in `IF(A1,,2)`.
    Missing,
    Area(Area, Reading),
    Negate,
    Percent,
    Binary(Binary),
    Call(Function, u8),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Binary {
    Add,
    Subtract,
    Multiply,
    Divide,
    Power,
    Join,
    Equal,
    NotEqual,
    Less,
    LessOrEqual,
    Greater,
    GreaterOrEqual,
}

impl Binary {
    pub const ALL: [Binary; 12] = [
        Binary::Add,
        Binary::Subtract,
        Binary::Multiply,
        Binary::Divide,
        Binary::Power,
        Binary::Join,
        Binary::Equal,
        Binary::NotEqual,
        Binary::Less,
        Binary::LessOrEqual,
        Binary::Greater,
        Binary::GreaterOrEqual,
    ];
}
