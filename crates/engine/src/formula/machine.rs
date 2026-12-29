//! Computes one formula at a time over a grid of values.

use super::{Area, Binary, Op};
use crate::limits::{self, price};
use crate::number::Number;
use crate::program::Cells;
use crate::value::{Error, Value};
use alloc::vec::Vec;
use core::cell::Cell;
use core::cmp::Ordering;

/// Something on the stack while a formula is computed.
#[derive(Clone, Debug)]
pub enum Item {
    Value(Value),
    /// Not read yet: `SUM(A1)` and `A1+0` treat the same text cell differently.
    Area(Area),
    /// An argument left out.
    Missing,
}

impl<T: Into<Value>> From<T> for Item {
    fn from(value: T) -> Self {
        Item::Value(value.into())
    }
}

pub struct Machine<'a> {
    cells: &'a Cells,
    /// One value per cell. Formula cells not computed yet are `Empty`, which the order of
    /// calculation makes impossible to observe.
    results: &'a [Value],
    /// Work done so far, and the most it may do. See [`limits::WORK`].
    work: Cell<u32>,
    most: u32,
    /// Whether it read a cell that has no answer. No function may hide that.
    lost: Cell<bool>,
}

impl<'a> Machine<'a> {
    pub fn new(cells: &'a Cells, results: &'a [Value], most: u32) -> Self {
        Machine { cells, results, work: Cell::new(0), most, lost: Cell::new(false) }
    }

    pub fn work(&self) -> u32 {
        self.work.get()
    }

    /// Counts some work. `false` once there was too much of it: time to stop.
    pub fn spend(&self, work: u32) -> bool {
        self.work.set(self.work.get().saturating_add(work));
        self.work.get() <= self.most
    }

    /// The result of a formula, or "unsupported" if it asks for too much work or reads a
    /// cell that is unsupported itself.
    pub fn run(&self, formula: &[Op]) -> Value {
        if self.spend(formula.len() as u32 * price::STEP) {
            let value = self.compute(formula);
            if self.spend(0) && !self.lost.get() {
                return value;
            }
        }
        Value::Error(Error::Unsupported)
    }

    fn compute(&self, formula: &[Op]) -> Value {
        let mut stack: Vec<Item> = Vec::with_capacity(8);
        for (i, op) in formula.iter().enumerate() {
            let result = match op {
                Op::Area(area, _) => Item::Area(*area),
                Op::Number(number) => Item::Value(Value::Number(*number)),
                Op::Call(function, count) => {
                    let first = stack.len().saturating_sub(*count as usize);
                    let result = self.call(*function, &stack[first..]);
                    stack.truncate(first);
                    result
                }
                Op::Binary(operator) => {
                    let (right, left) = (stack.pop(), stack.pop());
                    self.binary(*operator, left, right, i + 1 == formula.len())
                }
                other => self.simple(other, &mut stack),
            };
            stack.push(result);
        }
        match stack.pop().map(|item| self.scalar(&item)) {
            // A formula that points to an empty cell shows 0.
            Some(Value::Empty) => Value::Number(Number::ZERO),
            Some(value) => value,
            None => Value::Error(Error::Unsupported),
        }
    }

    #[inline(never)]
    fn simple(&self, op: &Op, stack: &mut Vec<Item>) -> Item {
        match op {
            Op::Text(text) => Item::Value(Value::Text(text.clone())),
            Op::Bool(value) => Item::Value(Value::Bool(*value)),
            Op::Error(error) => Item::Value(Value::Error(*error)),
            Op::Missing => Item::Missing,
            Op::Negate => self.pop_number(stack).map(Number::negate).into_item(),
            Op::Percent => self.pop_number(stack).map(|n| n.div(Number::HUNDRED)).into_item(),
            _ => Item::Value(Value::Error(Error::Unsupported)),
        }
    }

    fn pop_number(&self, stack: &mut Vec<Item>) -> Result<Number, Error> {
        self.number(&stack.pop().unwrap_or(Item::Missing))
    }

    #[inline(never)]
    fn call(&self, function: super::Function, arguments: &[Item]) -> Item {
        // "Unsupported" must reach the surface: no function may swallow it.
        for argument in arguments {
            if let Item::Value(Value::Error(Error::Unsupported)) = argument {
                return argument.clone();
            }
        }
        function.call(self, arguments)
    }

    #[inline(never)]
    fn binary(&self, operator: Binary, left: Option<Item>, right: Option<Item>, last: bool) -> Item {
        let (Some(left), Some(right)) = (left, right) else {
            return Item::Value(Value::Error(Error::Unsupported));
        };
        let (left, right) = (self.scalar(&left), self.scalar(&right));
        match (&left, &right) {
            // "Unsupported" comes first: `IFERROR` could hide the other one.
            (_, Value::Error(Error::Unsupported)) => return Item::Value(right),
            (Value::Error(_), _) => return Item::Value(left),
            (_, Value::Error(_)) => return Item::Value(right),
            _ => {}
        }
        Item::Value(match operator {
            Binary::Add | Binary::Subtract | Binary::Multiply | Binary::Divide | Binary::Power => {
                arithmetic(operator, &left, &right, last).into()
            }
            Binary::Join => join(&left, &right),
            // In Excel `TRUE` is above any number and any text. In LibreOffice it is 1.
            _ if left.is_bool() != right.is_bool() && !left.is_empty() && !right.is_empty() => {
                Value::Error(Error::Unsupported)
            }
            _ => Value::Bool(holds(operator, left.compare(&right))),
        })
    }

    /// The single value behind an item.
    pub fn scalar(&self, item: &Item) -> Value {
        match item {
            Item::Value(value) => value.clone(),
            Item::Missing => Value::Empty,
            Item::Area(area) if area.is_single() => self.cell(area.sheet, area.first_row, area.first_column).clone(),
            // Old spreadsheets pick one cell of the area, new ones spill over the neighbours.
            Item::Area(_) => Value::Error(Error::Unsupported),
        }
    }

    pub fn number(&self, item: &Item) -> Result<Number, Error> {
        self.scalar(item).to_number()
    }

    pub fn cell(&self, sheet: u16, row: u32, column: u32) -> &'a Value {
        const EMPTY: &Value = &Value::Empty;
        let value = self.cells.find(sheet, row, column).and_then(|i| self.results.get(i)).unwrap_or(EMPTY);
        self.look(value);
        value
    }

    /// Counts the work of looking at a value. Comparing long texts takes time.
    fn look(&self, value: &Value) -> bool {
        let text = match value {
            Value::Text(text) => text.len() as u32 / 4 * price::FOUR_TEXT_BYTES,
            Value::Error(Error::Unsupported) => {
                self.lost.set(true);
                0
            }
            _ => 0,
        };
        self.spend(price::STEP + text)
    }

    /// Shows every non-empty cell of an area, in reading order, until `see` returns `false`
    /// or the work allowed is done.
    pub fn visit(&self, area: &Area, see: &mut dyn FnMut(u32, u32, &'a Value) -> bool) {
        self.cells.each(area, &mut |i| {
            let at = self.cells.position(i);
            let value = &self.results[i];
            self.look(value) && (value.is_empty() || see(at.row - area.first_row, at.column - area.first_column, value))
        });
    }
}

trait IntoItem {
    fn into_item(self) -> Item;
}

impl IntoItem for Result<Number, Error> {
    fn into_item(self) -> Item {
        Item::Value(self.into())
    }
}

#[inline(never)]
fn arithmetic(operator: Binary, left: &Value, right: &Value, last: bool) -> Result<Number, Error> {
    let (a, b) = (left.to_number()?, right.to_number()?);
    match operator {
        Binary::Add => Ok(settle(a, a.add(b), last)),
        Binary::Subtract => Ok(settle(a, a.sub(b), last)),
        Binary::Multiply => Ok(a.mul(b)),
        Binary::Divide if b.is_zero() => Err(Error::DivisionByZero),
        Binary::Divide => Ok(a.div(b)),
        _ => power(a, b),
    }
}

/// When a formula ends with an addition that nearly cancels out, Excel shows a clean zero
/// instead of the float noise: `=0.3-0.2-0.1` is 0.
fn settle(operand: Number, result: Number, last: bool) -> Number {
    let magnitude = |n: Number| (n.to_bits() >> 52 & 0x7ff) as i32;
    if last && !result.is_zero() && magnitude(result) < magnitude(operand) - 48 {
        Number::ZERO
    } else {
        result
    }
}

/// Whole exponents only. Roots and the like would need approximations that no two
/// spreadsheets make in the same way.
pub fn power(base: Number, exponent: Number) -> Result<Number, Error> {
    if !exponent.is_integer() || exponent.abs().to_int() > 1_000 {
        return Err(Error::Unsupported);
    }
    if base.is_zero() {
        return match exponent.is_negative() {
            true => Err(Error::DivisionByZero),
            // Excel says #NUM!, LibreOffice says 1.
            false if exponent.is_zero() => Err(Error::Unsupported),
            false => Ok(Number::ZERO),
        };
    }
    let mut result = Number::ONE;
    let mut square = base;
    let mut rest = exponent.abs().to_int();
    while rest > 0 {
        if rest & 1 == 1 {
            result = result.mul(square).finite().ok_or(Error::Number)?;
        }
        rest >>= 1;
        if rest > 0 {
            square = square.mul(square).finite().ok_or(Error::Number)?;
        }
    }
    Ok(if exponent.is_negative() { Number::ONE.div(result) } else { result })
}

#[inline(never)]
fn join(left: &Value, right: &Value) -> Value {
    match (left.to_text(), right.to_text()) {
        // Doubling a text from cell to cell would fill any memory.
        (Ok(text), Ok(more)) if text.len() + more.len() > limits::JOINED_BYTES => Value::Error(Error::Unsupported),
        (Ok(mut text), Ok(more)) => {
            text.extend_from_slice(&more);
            Value::Text(text)
        }
        (Err(error), _) | (_, Err(error)) => Value::Error(error),
    }
}

fn holds(operator: Binary, order: Ordering) -> bool {
    match operator {
        Binary::Equal => order.is_eq(),
        Binary::NotEqual => order.is_ne(),
        Binary::Less => order.is_lt(),
        Binary::LessOrEqual => order.is_le(),
        Binary::Greater => order.is_gt(),
        _ => order.is_ge(),
    }
}
