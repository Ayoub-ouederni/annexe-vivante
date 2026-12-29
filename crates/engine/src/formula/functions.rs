//! The spreadsheet functions a schedule may use.
//!
//! Each function is one small Rust function in a table. This is not only for the reader:
//! Soroban charges for a whole `match` arm by arm, even for the arms not taken, so one big
//! `match` in the middle of the calculation loop would cost ten times more.

use super::machine::{power, Item, Machine};
use super::parse::Problem;
use super::Area;
use crate::limits::price;
use crate::number::{Number, Rounding};
use crate::refusal::Reason;
use crate::value::{Error, Value};
use alloc::vec::Vec;
use core::cmp::Ordering;

type Handler = fn(&Machine, &[Item]) -> Item;

struct Entry {
    name: &'static [u8],
    least: u8,
    most: u8,
    /// Arguments of which only the numbers matter, one bit per position.
    numbers: u32,
    handler: Handler,
}

const ALL: u32 = u32::MAX;
const FIRST: u32 = 1;

const fn entry(name: &'static str, least: u8, most: u8, numbers: u32, handler: Handler) -> Entry {
    Entry { name: name.as_bytes(), least, most, numbers, handler }
}

/// The position in this table is stored on the ledger. Only add at the end.
static TABLE: [Entry; 40] = [
    entry("SUM", 1, 255, ALL, sum),
    entry("IF", 1, 3, 0, if_),
    entry("MIN", 1, 255, ALL, min),
    entry("MAX", 1, 255, ALL, max),
    entry("ROUND", 2, 2, 0, round),
    entry("ROUNDUP", 2, 2, 0, round_up),
    entry("ROUNDDOWN", 2, 2, 0, round_down),
    entry("INT", 1, 1, 0, int),
    entry("TRUNC", 1, 2, 0, round_down),
    entry("ABS", 1, 1, 0, abs),
    entry("SIGN", 1, 1, 0, sign),
    entry("MOD", 2, 2, 0, modulo),
    entry("POWER", 2, 2, 0, power_of),
    entry("CEILING", 2, 2, 0, ceiling),
    entry("FLOOR", 2, 2, 0, floor),
    entry("AVERAGE", 1, 255, ALL, average),
    entry("COUNT", 1, 255, ALL, count),
    entry("COUNTA", 1, 255, 0, count_all),
    entry("MEDIAN", 1, 255, ALL, median),
    entry("LARGE", 2, 2, FIRST, large),
    entry("SMALL", 2, 2, FIRST, small),
    entry("IFS", 2, 254, 0, ifs),
    entry("IFERROR", 2, 2, 0, if_error),
    entry("AND", 1, 255, 0, and),
    entry("OR", 1, 255, 0, or),
    entry("NOT", 1, 1, 0, not),
    entry("CHOOSE", 2, 254, 0, choose),
    entry("VLOOKUP", 3, 4, 0, vlookup),
    entry("HLOOKUP", 3, 4, 0, hlookup),
    entry("INDEX", 2, 3, 0, index),
    entry("MATCH", 2, 3, 0, match_),
    entry("SUMPRODUCT", 1, 30, 0, sum_product),
    entry("SUMIF", 2, 3, 0, sum_if),
    entry("SUMIFS", 3, 255, 0, sum_ifs),
    entry("COUNTIF", 2, 2, 0, count_if),
    entry("ISBLANK", 1, 1, 0, is_blank),
    entry("ISNUMBER", 1, 1, 0, is_number),
    entry("TRUE", 0, 0, 0, true_),
    entry("FALSE", 0, 0, 0, false_),
    entry("ISERROR", 1, 1, 0, is_error),
];

const CHANGE_BY_THEMSELVES: [&[u8]; 6] = [b"TODAY", b"NOW", b"RAND", b"RANDBETWEEN", b"RANDARRAY", b"INFO"];

/// A function, by its position in the table.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Function(u8);

impl Function {
    pub fn find(name: &[u8]) -> Result<Self, Problem> {
        let mut plain = name;
        // Excel marks functions younger than 2007.
        for prefix in [&b"_xlfn."[..], b"_xlws."] {
            plain = plain.strip_prefix(prefix).unwrap_or(plain);
        }
        if let Some(i) = TABLE.iter().position(|entry| entry.name.eq_ignore_ascii_case(plain)) {
            return Ok(Function(i as u8));
        }
        let changes = CHANGE_BY_THEMSELVES.iter().any(|known| known.eq_ignore_ascii_case(plain));
        let reason = if changes { Reason::ChangesByItself } else { Reason::UnknownFunction };
        Err(Problem { reason, found: plain.to_ascii_uppercase() })
    }

    pub fn from_code(code: u8) -> Option<Self> {
        ((code as usize) < TABLE.len()).then_some(Function(code))
    }

    pub fn code(self) -> u8 {
        self.0
    }

    pub fn name(self) -> &'static [u8] {
        TABLE[self.0 as usize].name
    }

    pub fn names() -> impl Iterator<Item = &'static [u8]> {
        TABLE.iter().map(|entry| entry.name)
    }

    pub fn accepts(self, arguments: u8) -> bool {
        let entry = &TABLE[self.0 as usize];
        (entry.least..=entry.most).contains(&arguments)
    }

    /// Whether only the numbers of this argument matter.
    pub fn reads_numbers(self, argument: u8) -> bool {
        TABLE[self.0 as usize].numbers >> argument.min(31) & 1 == 1
    }

    pub fn call(self, machine: &Machine, arguments: &[Item]) -> Item {
        (TABLE[self.0 as usize].handler)(machine, arguments)
    }
}

/// Makes `?` work inside handlers: an error becomes the result.
fn item(result: Result<Number, Error>) -> Item {
    Item::Value(result.into())
}

fn fail(error: Error) -> Item {
    Item::Value(Value::Error(error))
}

fn yes(value: bool) -> Item {
    Item::Value(Value::Bool(value))
}

// ---- Numbers in, one number out

/// Gives every number of the arguments to `see`. Inside areas, text is passed over; typed
/// directly, it is converted, as spreadsheets do. A `TRUE` inside an area counts as 1 in
/// LibreOffice and not at all in Excel: refused, since two people would see two sums.
fn each_number(m: &Machine, arguments: &[Item], see: &mut dyn FnMut(Number)) -> Result<(), Error> {
    for argument in arguments {
        match argument {
            Item::Area(area) => {
                let mut problem = None;
                m.visit(area, &mut |_, _, value| match value {
                    Value::Number(number) => {
                        see(*number);
                        true
                    }
                    Value::Error(error) => {
                        problem = Some(*error);
                        false
                    }
                    Value::Bool(_) => {
                        problem = Some(Error::Unsupported);
                        false
                    }
                    _ => true,
                });
                if let Some(error) = problem {
                    return Err(error);
                }
            }
            other => see(m.number(other)?),
        }
    }
    Ok(())
}

fn numbers(m: &Machine, arguments: &[Item]) -> Result<Vec<Number>, Error> {
    let mut all = Vec::new();
    each_number(m, arguments, &mut |number| all.push(number))?;
    Ok(all)
}

fn sum(m: &Machine, a: &[Item]) -> Item {
    let mut total = Number::ZERO;
    item(each_number(m, a, &mut |number| total = total.add(number)).map(|()| total))
}

fn average(m: &Machine, a: &[Item]) -> Item {
    let (mut total, mut count) = (Number::ZERO, 0);
    let seen = each_number(m, a, &mut |number| {
        total = total.add(number);
        count += 1;
    });
    item(seen.and_then(|()| match count {
        0 => Err(Error::DivisionByZero),
        _ => Ok(total.div(Number::from_int(count))),
    }))
}

fn best(m: &Machine, a: &[Item], better: fn(Number, Number) -> bool) -> Item {
    let mut best: Option<Number> = None;
    item(
        each_number(m, a, &mut |number| {
            if best.is_none_or(|current| better(number, current)) {
                best = Some(number);
            }
        })
        .map(|()| best.unwrap_or(Number::ZERO)),
    )
}

fn min(m: &Machine, a: &[Item]) -> Item {
    best(m, a, |new, current| new.less_than(current))
}

fn max(m: &Machine, a: &[Item]) -> Item {
    best(m, a, |new, current| current.less_than(new))
}

fn count(m: &Machine, a: &[Item]) -> Item {
    let (mut count, mut doubt) = (0, false);
    for argument in a {
        match argument {
            Item::Area(area) => m.visit(area, &mut |_, _, value| {
                count += matches!(value, Value::Number(_)) as i64;
                doubt |= matches!(value, Value::Bool(_));
                true
            }),
            other => count += m.number(other).is_ok() as i64,
        }
    }
    if doubt {
        return fail(Error::Unsupported);
    }
    Number::from_int(count).into()
}

fn count_all(m: &Machine, a: &[Item]) -> Item {
    let mut count = 0;
    for argument in a {
        match argument {
            Item::Area(area) => m.visit(area, &mut |_, _, _| {
                count += 1;
                true
            }),
            _ => count += 1,
        }
    }
    Number::from_int(count).into()
}

fn sorted(m: &Machine, a: &[Item]) -> Result<Vec<Number>, Error> {
    let mut all = numbers(m, a)?;
    if m.spend(all.len() as u32 * 4 * price::STEP) {
        sort(&mut all);
    }
    Ok(all)
}

/// Shell's sort: a few lines, and fast enough for the few thousand cells of a schedule.
fn sort(numbers: &mut [Number]) {
    for gap in [701, 301, 132, 57, 23, 10, 4, 1] {
        for i in gap..numbers.len() {
            let moved = numbers[i];
            let mut at = i;
            while at >= gap && moved.less_than(numbers[at - gap]) {
                numbers[at] = numbers[at - gap];
                at -= gap;
            }
            numbers[at] = moved;
        }
    }
}

fn median(m: &Machine, a: &[Item]) -> Item {
    item(sorted(m, a).and_then(|all| {
        let middle = all.len() / 2;
        match all.len() {
            0 => Err(Error::Number),
            n if n % 2 == 1 => Ok(all[middle]),
            _ => Ok(all[middle - 1].add(all[middle]).div(Number::TWO)),
        }
    }))
}

fn nth(m: &Machine, a: &[Item], from_end: bool) -> Item {
    let find = || {
        let all = sorted(m, &a[..1])?;
        let rank = m.number(&a[1])?;
        if !rank.is_integer() {
            return Err(Error::Unsupported);
        }
        let rank = rank.to_int();
        if rank < 1 || rank > all.len() as i64 {
            return Err(Error::Number);
        }
        let rank = rank as usize;
        Ok(all[if from_end { all.len() - rank } else { rank - 1 }])
    };
    item(find())
}

fn large(m: &Machine, a: &[Item]) -> Item {
    nth(m, a, true)
}

fn small(m: &Machine, a: &[Item]) -> Item {
    nth(m, a, false)
}

// ---- Rounding and arithmetic

fn rounded(m: &Machine, a: &[Item], rounding: Rounding) -> Item {
    let compute = || {
        let number = m.number(&a[0])?;
        let places = a.get(1).map_or(Ok(Number::ZERO), |places| m.number(places))?;
        match places.to_int() {
            places @ -15..=15 => Ok(number.round(places as i32, rounding)),
            _ => Err(Error::Unsupported),
        }
    };
    item(compute())
}

fn round(m: &Machine, a: &[Item]) -> Item {
    rounded(m, a, Rounding::Nearest)
}

fn round_up(m: &Machine, a: &[Item]) -> Item {
    rounded(m, a, Rounding::AwayFromZero)
}

fn round_down(m: &Machine, a: &[Item]) -> Item {
    rounded(m, a, Rounding::TowardZero)
}

fn int(m: &Machine, a: &[Item]) -> Item {
    item(m.number(&a[0]).map(Number::floor))
}

fn abs(m: &Machine, a: &[Item]) -> Item {
    item(m.number(&a[0]).map(Number::abs))
}

fn sign(m: &Machine, a: &[Item]) -> Item {
    item(m.number(&a[0]).map(|n| match n {
        n if n.is_zero() => Number::ZERO,
        n if n.is_negative() => Number::ONE.negate(),
        _ => Number::ONE,
    }))
}

fn pair(m: &Machine, a: &[Item]) -> Result<(Number, Number), Error> {
    Ok((m.number(&a[0])?, m.number(&a[1])?))
}

fn modulo(m: &Machine, a: &[Item]) -> Item {
    item(pair(m, a).and_then(|(number, divisor)| {
        if divisor.is_zero() {
            return Err(Error::DivisionByZero);
        }
        // With ten digits before the point, too few are left after it.
        if !number.abs().less_than(Number::from_int(10_000_000_000)) {
            return Err(Error::Unsupported);
        }
        Ok(number.sub(divisor.mul(number.div(divisor).floor())))
    }))
}

fn power_of(m: &Machine, a: &[Item]) -> Item {
    item(pair(m, a).and_then(|(base, exponent)| power(base, exponent)))
}

/// `CEILING` and `FLOOR`: the nearest multiple above or below.
fn multiple(m: &Machine, a: &[Item], up: bool) -> Item {
    item(pair(m, a).and_then(|(number, step)| {
        if number.is_zero() {
            return Ok(Number::ZERO);
        }
        if step.is_zero() {
            return if up { Ok(Number::ZERO) } else { Err(Error::DivisionByZero) };
        }
        if step.is_negative() {
            // Spreadsheets disagree on negative steps.
            return Err(if number.is_negative() { Error::Unsupported } else { Error::Number });
        }
        let count = number.div(step);
        let steps = if up { count.negate().floor().negate() } else { count.floor() };
        Ok(steps.mul(step))
    }))
}

fn ceiling(m: &Machine, a: &[Item]) -> Item {
    multiple(m, a, true)
}

fn floor(m: &Machine, a: &[Item]) -> Item {
    multiple(m, a, false)
}

// ---- Choices

/// The result of a branch: `IF(A1,,2)` gives 0 when A1 holds.
fn branch(argument: &Item) -> Item {
    match argument {
        Item::Missing => Number::ZERO.into(),
        other => other.clone(),
    }
}

fn if_(m: &Machine, a: &[Item]) -> Item {
    match m.scalar(&a[0]).to_condition() {
        Err(error) => fail(error),
        Ok(true) => a.get(1).map_or(yes(true), branch),
        Ok(false) => a.get(2).map_or(yes(false), branch),
    }
}

fn ifs(m: &Machine, a: &[Item]) -> Item {
    if a.len() % 2 == 1 {
        return fail(Error::Unsupported);
    }
    for pair in a.chunks(2) {
        match m.scalar(&pair[0]).to_condition() {
            Err(error) => return fail(error),
            Ok(true) => return branch(&pair[1]),
            Ok(false) => {}
        }
    }
    fail(Error::NotAvailable)
}

fn if_error(m: &Machine, a: &[Item]) -> Item {
    match m.scalar(&a[0]) {
        Value::Error(Error::Unsupported) => fail(Error::Unsupported),
        Value::Error(_) => branch(&a[1]),
        Value::Empty => Number::ZERO.into(),
        value => Item::Value(value),
    }
}

fn choose(m: &Machine, a: &[Item]) -> Item {
    match m.number(&a[0]) {
        Err(error) => fail(error),
        Ok(number) => match number.to_int() {
            i if i >= 1 && i < a.len() as i64 => branch(&a[i as usize]),
            _ => fail(Error::Value),
        },
    }
}

/// `AND` when `all`, `OR` otherwise.
fn conditions(m: &Machine, a: &[Item], all: bool) -> Item {
    let (mut result, mut any, mut problem) = (all, false, None);
    let mut see = |value: &Value, typed: bool| -> bool {
        match value {
            Value::Empty | Value::Text(_) if !typed => {}
            // `AND("TRUE")` holds in Excel and fails elsewhere.
            Value::Text(_) => {
                problem = Some(Error::Unsupported);
                return false;
            }
            other => match other.to_condition() {
                Ok(holds) => {
                    any = true;
                    result = if all { result && holds } else { result || holds };
                }
                Err(error) => {
                    problem = Some(error);
                    return false;
                }
            },
        }
        true
    };
    for argument in a {
        match argument {
            Item::Area(area) => m.visit(area, &mut |_, _, value| see(value, false)),
            other => {
                see(&m.scalar(other), true);
            }
        }
    }
    match problem {
        Some(error) => fail(error),
        None if !any => fail(Error::Value),
        None => yes(result),
    }
}

fn and(m: &Machine, a: &[Item]) -> Item {
    conditions(m, a, true)
}

fn or(m: &Machine, a: &[Item]) -> Item {
    conditions(m, a, false)
}

fn not(m: &Machine, a: &[Item]) -> Item {
    m.scalar(&a[0]).to_condition().map_or_else(fail, |holds| yes(!holds))
}

fn is_blank(m: &Machine, a: &[Item]) -> Item {
    yes(matches!(a[0], Item::Area(_)) && m.scalar(&a[0]) == Value::Empty)
}

fn is_number(m: &Machine, a: &[Item]) -> Item {
    match m.scalar(&a[0]) {
        // LibreOffice says that `TRUE` is a number, Excel says it is not.
        Value::Error(Error::Unsupported) | Value::Bool(_) => fail(Error::Unsupported),
        value => yes(matches!(value, Value::Number(_))),
    }
}

fn is_error(m: &Machine, a: &[Item]) -> Item {
    match m.scalar(&a[0]) {
        Value::Error(Error::Unsupported) => fail(Error::Unsupported),
        value => yes(matches!(value, Value::Error(_))),
    }
}

fn true_(_: &Machine, _: &[Item]) -> Item {
    yes(true)
}

fn false_(_: &Machine, _: &[Item]) -> Item {
    yes(false)
}

// ---- Lookups

#[derive(Clone, Copy, PartialEq)]
enum Search {
    Exact,
    /// The last value not above the wanted one, in a list that goes up.
    UpTo,
    /// The last value not below the wanted one, in a list that goes down.
    DownTo,
}

/// The part of `area` that a lookup walks through: one row or one column.
fn slice(area: &Area, vertical: bool, at: u32) -> Area {
    let mut line = *area;
    if vertical {
        line.first_column += at;
        line.last_column = line.first_column;
    } else {
        line.first_row += at;
        line.last_row = line.first_row;
    }
    line
}

/// The position of `wanted` in a single row or column.
fn search(m: &Machine, wanted: &Value, line: &Area, kind: Search) -> Result<u32, Error> {
    if let Value::Error(error) = wanted {
        return Err(*error);
    }
    let blank = Value::Number(Number::ZERO);
    let wanted = if *wanted == Value::Empty { &blank } else { wanted };
    if let Value::Text(text) = wanted {
        // `*` and `?` mean "anything" in an exact search.
        if text.iter().any(|c| matches!(c, b'*' | b'?' | b'~')) {
            return Err(Error::Unsupported);
        }
    }
    let same_type = |value: &Value| {
        matches!(
            (value, wanted),
            (Value::Number(_), Value::Number(_)) | (Value::Text(_), Value::Text(_)) | (Value::Bool(_), Value::Bool(_))
        )
    };
    let (mut found, mut previous, mut disorder) = (None, None::<&Value>, false);
    m.visit(line, &mut |row, column, value| {
        if !same_type(value) {
            return true;
        }
        let order = value.compare(wanted);
        match kind {
            Search::Exact => {
                if order.is_eq() {
                    found = Some(row + column);
                }
                return found.is_none();
            }
            Search::UpTo if order.is_le() => found = Some(row + column),
            Search::DownTo if order.is_ge() => {
                // Which one of two equal values is found depends on the spreadsheet.
                disorder |= order.is_eq() && previous.is_some_and(|previous| previous.compare(value).is_eq());
                found = Some(row + column);
            }
            _ => {}
        }
        // Spreadsheets jump through the list and miss values when it is not in order.
        let wrong = if kind == Search::UpTo { Ordering::Greater } else { Ordering::Less };
        disorder |= previous.is_some_and(|previous| previous.compare(value) == wrong);
        previous = Some(value);
        true
    });
    if disorder {
        return Err(Error::Unsupported);
    }
    found.ok_or(Error::NotAvailable)
}

fn lookup(m: &Machine, a: &[Item], vertical: bool) -> Item {
    let find = || {
        let Item::Area(table) = &a[1] else { return Err(Error::Unsupported) };
        let approximate = match a.get(3) {
            None => true,
            Some(Item::Missing) => false,
            Some(argument) => m.scalar(argument).to_condition()?,
        };
        let line = m.number(&a[2])?.to_int();
        if line < 1 {
            return Err(Error::Value);
        }
        let lines = if vertical { table.columns() } else { table.rows() };
        if line > lines as i64 {
            return Err(Error::Reference);
        }
        let kind = if approximate { Search::UpTo } else { Search::Exact };
        let found = search(m, &m.scalar(&a[0]), &slice(table, vertical, 0), kind)?;
        let (row, column) = if vertical { (found, line as u32 - 1) } else { (line as u32 - 1, found) };
        Ok(single(table, row, column))
    };
    find().map_or_else(fail, Item::Area)
}

fn single(area: &Area, row: u32, column: u32) -> Area {
    let (row, column) = (area.first_row + row, area.first_column + column);
    Area { sheet: area.sheet, first_row: row, last_row: row, first_column: column, last_column: column }
}

fn vlookup(m: &Machine, a: &[Item]) -> Item {
    lookup(m, a, true)
}

fn hlookup(m: &Machine, a: &[Item]) -> Item {
    lookup(m, a, false)
}

fn match_(m: &Machine, a: &[Item]) -> Item {
    let find = || {
        let Item::Area(line) = &a[1] else { return Err(Error::Unsupported) };
        if line.rows() > 1 && line.columns() > 1 {
            return Err(Error::NotAvailable);
        }
        let kind = match a.get(2) {
            None => Search::UpTo,
            Some(argument) => match m.number(argument)? {
                n if n.is_zero() => Search::Exact,
                n if n.is_negative() => Search::DownTo,
                _ => Search::UpTo,
            },
        };
        let found = search(m, &m.scalar(&a[0]), line, kind)?;
        Ok(Number::from_int(found as i64 + 1))
    };
    item(find())
}

fn index(m: &Machine, a: &[Item]) -> Item {
    let find = || {
        let Item::Area(area) = &a[0] else { return Err(Error::Unsupported) };
        let mut row = m.number(&a[1])?.to_int();
        let mut column = a.get(2).map_or(Ok(Number::ONE), |column| m.number(column))?.to_int();
        if a.len() == 2 && area.rows() == 1 {
            (row, column) = (1, row);
        }
        if row < 0 || column < 0 {
            return Err(Error::Value);
        }
        if row == 0 || column == 0 {
            // A whole row or column.
            return Err(Error::Unsupported);
        }
        if row > area.rows() as i64 || column > area.columns() as i64 {
            return Err(Error::Reference);
        }
        Ok(single(area, row as u32 - 1, column as u32 - 1))
    };
    find().map_or_else(fail, Item::Area)
}

// ---- Conditional sums

fn sum_product(m: &Machine, a: &[Item]) -> Item {
    let compute = || {
        let mut areas = Vec::with_capacity(a.len());
        for argument in a {
            let Item::Area(area) = argument else { return Err(Error::Unsupported) };
            areas.push(area);
        }
        let first = areas[0];
        if areas.iter().any(|area| area.rows() != first.rows() || area.columns() != first.columns()) {
            return Err(Error::Value);
        }
        let (mut total, mut problem) = (Number::ZERO, None);
        m.visit(first, &mut |row, column, value| {
            let mut product = Number::ONE;
            for (i, area) in areas.iter().enumerate() {
                let value =
                    if i == 0 { value } else { m.cell(area.sheet, area.first_row + row, area.first_column + column) };
                match value {
                    Value::Number(number) => product = product.mul(*number),
                    Value::Error(error) => {
                        problem = Some(*error);
                        return false;
                    }
                    Value::Bool(_) => {
                        problem = Some(Error::Unsupported);
                        return false;
                    }
                    _ => product = Number::ZERO,
                }
            }
            total = total.add(product);
            true
        });
        problem.map_or(Ok(total), Err)
    };
    item(compute())
}

/// `">=10"`, `"Music"`, `5`.
struct Criterion {
    accepts: fn(Ordering) -> bool,
    exact: bool,
    value: Value,
}

impl Criterion {
    fn read(m: &Machine, argument: &Item) -> Result<Self, Error> {
        let text = match m.scalar(argument) {
            Value::Text(text) => text,
            Value::Error(_) => return Err(Error::Unsupported),
            Value::Empty => return Ok(Criterion { accepts: Ordering::is_eq, exact: true, value: Number::ZERO.into() }),
            value => return Ok(Criterion { accepts: Ordering::is_eq, exact: true, value }),
        };
        let (accepts, exact, rest): (fn(Ordering) -> bool, bool, &[u8]) = match text.as_slice() {
            [b'<', b'>', rest @ ..] => (Ordering::is_ne, true, rest),
            [b'<', b'=', rest @ ..] => (Ordering::is_le, false, rest),
            [b'>', b'=', rest @ ..] => (Ordering::is_ge, false, rest),
            [b'<', rest @ ..] => (Ordering::is_lt, false, rest),
            [b'>', rest @ ..] => (Ordering::is_gt, false, rest),
            [b'=', rest @ ..] => (Ordering::is_eq, true, rest),
            rest => (Ordering::is_eq, true, rest),
        };
        let wild = rest.iter().any(|c| matches!(c, b'*' | b'?' | b'~'));
        let word = rest.eq_ignore_ascii_case(b"TRUE") || rest.eq_ignore_ascii_case(b"FALSE");
        // `#N/A` as a text counts the errors, in some spreadsheets.
        if rest.is_empty() || wild || word || rest[0] == b'#' {
            return Err(Error::Unsupported);
        }
        let value = Number::parse(rest).map_or_else(|| Value::Text(rest.to_vec()), Value::Number);
        Ok(Criterion { accepts, exact, value })
    }

    /// Whether spreadsheets disagree: some count the text `5` as the number 5.
    fn is_doubtful(&self, value: &Value) -> bool {
        matches!((value, &self.value), (Value::Text(text), Value::Number(_)) if text.iter().any(u8::is_ascii_digit))
    }

    fn holds(&self, value: &Value) -> bool {
        let comparable = matches!(
            (value, &self.value),
            (Value::Number(_), Value::Number(_)) | (Value::Text(_), Value::Text(_)) | (Value::Bool(_), Value::Bool(_))
        );
        if comparable {
            return (self.accepts)(value.compare(&self.value));
        }
        // "different from" accepts anything of another type.
        self.exact && (self.accepts)(Ordering::Less)
    }

    /// Whether empty cells would be selected, which areas do not show us.
    fn holds_for_empty(&self) -> bool {
        self.holds(&Value::Empty)
    }
}

fn sum_if(m: &Machine, a: &[Item]) -> Item {
    let compute = || {
        let Item::Area(tested) = &a[0] else { return Err(Error::Unsupported) };
        let criterion = Criterion::read(m, &a[1])?;
        // The summed area starts where it says and takes the shape of the tested one.
        let summed = match a.get(2) {
            None => tested,
            Some(Item::Area(area)) if area.rows() == tested.rows() && area.columns() == tested.columns() => area,
            Some(_) => return Err(Error::Unsupported),
        };
        sum_where(m, summed, &[(*tested, criterion)])
    };
    item(compute())
}

fn sum_ifs(m: &Machine, a: &[Item]) -> Item {
    let compute = || {
        let Item::Area(summed) = &a[0] else { return Err(Error::Unsupported) };
        if a.len() % 2 == 0 {
            return Err(Error::Unsupported);
        }
        let mut tests = Vec::with_capacity(a.len() / 2);
        for pair in a[1..].chunks(2) {
            let Item::Area(tested) = &pair[0] else { return Err(Error::Unsupported) };
            if tested.rows() != summed.rows() || tested.columns() != summed.columns() {
                return Err(Error::Value);
            }
            tests.push((*tested, Criterion::read(m, &pair[1])?));
        }
        sum_where(m, summed, &tests)
    };
    item(compute())
}

fn sum_where(m: &Machine, summed: &Area, tests: &[(Area, Criterion)]) -> Result<Number, Error> {
    let (mut total, mut problem) = (Number::ZERO, None);
    let same_place = |area: &Area, row, column| m.cell(area.sheet, area.first_row + row, area.first_column + column);
    // Walk through one area, and look at the others only where its criterion holds. The
    // walk does not show empty cells: it must be an area where they are not selected.
    let lead = tests.iter().position(|(_, criterion)| !criterion.holds_for_empty());
    let walked = lead.and_then(|lead| tests.get(lead)).map_or(summed, |(area, _)| area);
    m.visit(walked, &mut |row, column, seen| {
        if let Some((_, criterion)) = lead.and_then(|lead| tests.get(lead)) {
            if criterion.is_doubtful(seen) {
                problem = Some(Error::Unsupported);
            }
            if !criterion.holds(seen) {
                return problem.is_none();
            }
        }
        for (_, (area, criterion)) in tests.iter().enumerate().filter(|(i, _)| Some(*i) != lead) {
            let value = same_place(area, row, column);
            if criterion.is_doubtful(value) {
                problem = Some(Error::Unsupported);
            }
            if !criterion.holds(value) {
                return problem.is_none();
            }
        }
        match same_place(summed, row, column) {
            Value::Number(number) => total = total.add(*number),
            Value::Error(error) => problem = problem.or(Some(*error)),
            _ => {}
        }
        problem.is_none()
    });
    problem.map_or(Ok(total), Err)
}

fn count_if(m: &Machine, a: &[Item]) -> Item {
    let compute = || {
        let Item::Area(area) = &a[0] else { return Err(Error::Unsupported) };
        let criterion = Criterion::read(m, &a[1])?;
        let (mut count, mut filled, mut doubt) = (0i64, 0i64, false);
        m.visit(area, &mut |_, _, value| {
            filled += 1;
            count += criterion.holds(value) as i64;
            doubt |= criterion.is_doubtful(value);
            !doubt
        });
        if doubt {
            return Err(Error::Unsupported);
        }
        if criterion.holds_for_empty() {
            count += area.rows() as i64 * area.columns() as i64 - filled;
        }
        Ok(Number::from_int(count))
    };
    item(compute())
}
