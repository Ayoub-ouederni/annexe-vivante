//! The compact form in which a checked schedule is stored on the ledger.
//!
//! Reading the .xlsx file again at every payment would cost ten times more. The contract
//! writes this form itself, right after checking the file, so there is nobody to trust.

use crate::formula::{Area, Binary, Function, Op, Reading};
use crate::number::Number;
use crate::refusal::{Position, Text};
use crate::value::{Error, Value};
use alloc::vec::Vec;

#[derive(Default)]
pub struct Writer {
    pub bytes: Vec<u8>,
}

impl Writer {
    pub fn byte(&mut self, value: u8) {
        self.bytes.push(value);
    }

    /// Seven bits per byte: small numbers take one byte.
    pub fn int(&mut self, value: u32) {
        let mut rest = value;
        while rest >= 0x80 {
            self.bytes.push(rest as u8 | 0x80);
            rest >>= 7;
        }
        self.bytes.push(rest as u8);
    }

    pub fn number(&mut self, number: Number) {
        self.bytes.extend_from_slice(&number.to_bits().to_le_bytes());
    }

    pub fn text(&mut self, text: &[u8]) {
        self.int(text.len() as u32);
        self.bytes.extend_from_slice(text);
    }

    pub fn position(&mut self, at: Position) {
        self.int(at.sheet as u32);
        self.int(at.row);
        self.int(at.column);
    }

    pub fn value(&mut self, value: &Value) {
        match value {
            Value::Empty => self.byte(0),
            Value::Number(number) => {
                self.byte(1);
                self.number(*number);
            }
            Value::Bool(value) => self.bytes.extend([2, *value as u8]),
            Value::Text(text) => {
                self.byte(3);
                self.text(text);
            }
            Value::Error(error) => self.bytes.extend([4, code(&Error::ALL, error)]),
        }
    }

    /// Everything but areas, which depend on the reader's point of view.
    pub fn plain_op(&mut self, op: &Op) {
        match op {
            Op::Number(number) => {
                self.byte(0);
                self.number(*number);
            }
            Op::Text(text) => {
                self.byte(1);
                self.text(text);
            }
            Op::Bool(value) => self.bytes.extend([2, *value as u8]),
            Op::Error(error) => self.bytes.extend([3, code(&Error::ALL, error)]),
            Op::Missing => self.byte(4),
            Op::Negate => self.byte(5),
            Op::Percent => self.byte(6),
            Op::Binary(operator) => self.bytes.extend([7, code(&Binary::ALL, operator)]),
            Op::Call(function, count) => self.bytes.extend([8, function.code(), *count]),
            Op::Area(..) => {}
        }
    }

    pub fn op(&mut self, op: &Op) {
        let Op::Area(area, reading) = op else { return self.plain_op(op) };
        self.byte(if *reading == Reading::Grid { 9 } else { 10 });
        self.int(area.sheet as u32);
        for line in [area.first_row, area.first_column, area.last_row, area.last_column] {
            self.int(line);
        }
    }
}

fn code<T: PartialEq>(all: &[T], wanted: &T) -> u8 {
    all.iter().position(|item| item == wanted).unwrap_or(0) as u8
}

/// Reads what [`Writer`] wrote. Every method gives `None` instead of reading past the end.
pub struct Decoder<'a> {
    bytes: &'a [u8],
}

impl<'a> Decoder<'a> {
    pub fn new(bytes: &'a [u8]) -> Self {
        Decoder { bytes }
    }

    pub fn is_done(&self) -> bool {
        self.bytes.is_empty()
    }

    pub fn take(&mut self, count: usize) -> Option<&'a [u8]> {
        let (taken, rest) = self.bytes.split_at_checked(count)?;
        self.bytes = rest;
        Some(taken)
    }

    pub fn byte(&mut self) -> Option<u8> {
        self.take(1).map(|one| one[0])
    }

    pub fn int(&mut self) -> Option<u32> {
        let mut value = 0u32;
        for shift in (0..35).step_by(7) {
            let byte = self.byte()?;
            value |= ((byte & 0x7f) as u32).checked_shl(shift)?;
            if byte & 0x80 == 0 {
                return Some(value);
            }
        }
        None
    }

    pub fn number(&mut self) -> Option<Number> {
        Some(Number::from_bits(u64::from_le_bytes(self.take(8)?.try_into().ok()?)))
    }

    pub fn text(&mut self) -> Option<Text> {
        let length = self.int()? as usize;
        self.take(length).map(<[u8]>::to_vec)
    }

    pub fn position(&mut self) -> Option<Position> {
        Some(Position { sheet: self.int()? as u16, row: self.int()?, column: self.int()? })
    }

    pub fn value(&mut self) -> Option<Value> {
        Some(match self.byte()? {
            0 => Value::Empty,
            1 => Value::Number(self.number()?),
            2 => Value::Bool(self.byte()? == 1),
            3 => Value::Text(self.text()?),
            4 => Value::Error(*Error::ALL.get(self.byte()? as usize)?),
            _ => return None,
        })
    }

    pub fn op(&mut self) -> Option<Op> {
        Some(match self.byte()? {
            0 => Op::Number(self.number()?),
            1 => Op::Text(self.text()?),
            2 => Op::Bool(self.byte()? == 1),
            3 => Op::Error(*Error::ALL.get(self.byte()? as usize)?),
            4 => Op::Missing,
            5 => Op::Negate,
            6 => Op::Percent,
            7 => Op::Binary(*Binary::ALL.get(self.byte()? as usize)?),
            8 => Op::Call(Function::from_code(self.byte()?)?, self.byte()?),
            9 => Op::Area(self.area()?, Reading::Grid),
            10 => Op::Area(self.area()?, Reading::Numbers),
            _ => return None,
        })
    }

    fn area(&mut self) -> Option<Area> {
        Some(Area {
            sheet: self.int()? as u16,
            first_row: self.int()?,
            first_column: self.int()?,
            last_row: self.int()?,
            last_column: self.int()?,
        })
    }
}
