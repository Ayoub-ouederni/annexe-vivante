//! What a cell can hold, and how spreadsheets compare and convert it.

use crate::number::{Decimal, Number};
use crate::refusal::{push_number, Text};
use core::cmp::Ordering;

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Value {
    Empty,
    Number(Number),
    Bool(bool),
    Text(Text),
    Error(Error),
}

/// The errors a spreadsheet shows in a cell, plus one of ours.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Error {
    DivisionByZero,
    Value,
    Reference,
    NotAvailable,
    Number,
    Name,
    Null,
    /// The formula is valid in a spreadsheet, but this engine does not guarantee the same
    /// result. It can never be hidden by `IFERROR` and never matches a stored value.
    Unsupported,
}

impl Error {
    pub const ALL: [Error; 8] = [
        Error::DivisionByZero,
        Error::Value,
        Error::Reference,
        Error::NotAvailable,
        Error::Number,
        Error::Name,
        Error::Null,
        Error::Unsupported,
    ];

    pub const fn text(self) -> &'static [u8] {
        match self {
            Error::DivisionByZero => b"#DIV/0!",
            Error::Value => b"#VALUE!",
            Error::Reference => b"#REF!",
            Error::NotAvailable => b"#N/A",
            Error::Number => b"#NUM!",
            Error::Name => b"#NAME?",
            Error::Null => b"#NULL!",
            Error::Unsupported => b"unsupported",
        }
    }

    /// Reads an error as written in a file. Ours has no written form.
    pub fn parse(text: &[u8]) -> Option<Self> {
        Self::ALL.into_iter().find(|error| error.text() == text && *error != Error::Unsupported)
    }
}

impl From<Error> for Value {
    fn from(error: Error) -> Self {
        Value::Error(error)
    }
}

impl From<Number> for Value {
    /// A calculation that overflowed becomes `#NUM!`.
    fn from(number: Number) -> Self {
        number.finite().map_or(Value::Error(Error::Number), Value::Number)
    }
}

impl From<Result<Number, Error>> for Value {
    fn from(result: Result<Number, Error>) -> Self {
        result.map_or_else(Value::Error, Value::from)
    }
}

impl Value {
    pub fn to_number(&self) -> Result<Number, Error> {
        match self {
            Value::Number(number) => Ok(*number),
            Value::Empty => Ok(Number::ZERO),
            Value::Bool(true) => Ok(Number::ONE),
            Value::Bool(false) => Ok(Number::ZERO),
            // `$5`, `1,000` or a date may be a number too, depending on the country.
            Value::Text(text) => Number::parse(text).ok_or(match text.iter().any(u8::is_ascii_digit) {
                true => Error::Unsupported,
                false => Error::Value,
            }),
            Value::Error(error) => Err(*error),
        }
    }

    pub fn to_condition(&self) -> Result<bool, Error> {
        match self {
            Value::Text(_) => Err(Error::Value),
            other => Ok(!other.to_number()?.is_zero()),
        }
    }

    pub fn is_bool(&self) -> bool {
        matches!(self, Value::Bool(_))
    }

    pub fn is_empty(&self) -> bool {
        matches!(self, Value::Empty)
    }

    /// The text `&` works with.
    pub fn to_text(&self) -> Result<Text, Error> {
        match self {
            Value::Empty => Ok(Text::new()),
            Value::Text(text) => Ok(text.clone()),
            Value::Bool(true) => Ok(b"TRUE".to_vec()),
            Value::Bool(false) => Ok(b"FALSE".to_vec()),
            Value::Number(number) => number_to_text(*number).ok_or(Error::Unsupported),
            Value::Error(error) => Err(*error),
        }
    }

    /// The order of spreadsheets: numbers, then text without case, then booleans.
    /// An empty cell takes the type of the other side.
    pub fn compare(&self, other: &Value) -> Ordering {
        match (self, other) {
            (Value::Number(a), Value::Number(b)) => compare_numbers(*a, *b),
            (Value::Text(a), Value::Text(b)) => compare_text(a, b),
            _ => self.compare_mixed(other),
        }
    }

    #[inline(never)]
    fn compare_mixed(&self, other: &Value) -> Ordering {
        match (self, other) {
            (Value::Bool(a), Value::Bool(b)) => a.cmp(b),
            (Value::Empty, Value::Empty) => Ordering::Equal,
            (Value::Empty, _) => other.blank().compare(other),
            (_, Value::Empty) => self.compare(&self.blank()),
            _ => self.rank().cmp(&other.rank()),
        }
    }

    /// What an empty cell looks like next to this value.
    fn blank(&self) -> Value {
        match self {
            Value::Text(_) => Value::Text(Text::new()),
            Value::Bool(_) => Value::Bool(false),
            _ => Value::Number(Number::ZERO),
        }
    }

    fn rank(&self) -> u8 {
        match self {
            Value::Empty | Value::Number(_) => 0,
            Value::Text(_) => 1,
            Value::Bool(_) => 2,
            Value::Error(_) => 3,
        }
    }

    /// Whether a stored result is the one we computed. Files keep 15 to 17 digits, and
    /// spreadsheets differ from each other in the last ones: a billionth is forgiven.
    pub fn matches_stored(&self, stored: &Value) -> bool {
        match (self, stored) {
            (Value::Number(a), Value::Number(b)) => a == b || close(*a, *b),
            (Value::Error(Error::Unsupported), _) => false,
            // Excel and LibreOffice do not always give an error the same name, and no
            // calculation can tell one from another.
            (Value::Error(_), Value::Error(_)) => true,
            // Google Sheets stores errors as plain text.
            (Value::Error(_), Value::Text(text)) => Error::parse(text).is_some(),
            (Value::Text(text), Value::Empty) => text.is_empty(),
            _ => self == stored,
        }
    }

    /// The value as people would read it, for messages.
    pub fn display(&self) -> Text {
        match self {
            Value::Number(number) => number_to_text(*number)
                .or_else(|| number_to_scientific(*number))
                .unwrap_or_else(|| b"a number out of range".to_vec()),
            Value::Error(error) => error.text().to_vec(),
            other => other.to_text().unwrap_or_default(),
        }
    }
}

fn close(a: Number, b: Number) -> bool {
    const BILLIONTH: Number = Number::from_bits(0x3e11_2e0b_e826_d695); // 1e-9
    const TRILLIONTH: Number = Number::from_bits(0x3d71_9799_812d_ea11); // 1e-12
    let gap = a.sub(b).abs();
    gap.less_than(BILLIONTH) || gap.less_than(b.abs().mul(TRILLIONTH))
}

/// Two numbers that show the same 15 digits are equal.
#[inline(never)]
pub fn compare_numbers(a: Number, b: Number) -> Ordering {
    if a == b || a.is_zero() && b.is_zero() {
        return Ordering::Equal;
    }
    // Writing out the digits is slow, and useless for numbers further apart than this.
    const NEAR: Number = Number::from_bits(0x3d16_849b_86a1_2b9b); // 2e-14
    if !b.abs().mul(NEAR).less_than(a.sub(b).abs()) && a.to_decimal() == b.to_decimal() {
        return Ordering::Equal;
    }
    if a.less_than(b) {
        Ordering::Less
    } else {
        Ordering::Greater
    }
}

#[inline(never)]
pub fn compare_text(a: &[u8], b: &[u8]) -> Ordering {
    for (a, b) in a.iter().zip(b) {
        let (a, b) = (a.to_ascii_lowercase(), b.to_ascii_lowercase());
        if a != b {
            return a.cmp(&b);
        }
    }
    a.len().cmp(&b.len())
}

/// Up to 15 digits, no exponent. `None` where a spreadsheet would switch to `1E+20`.
fn number_to_text(number: Number) -> Option<Text> {
    let (negative, digits, exponent) = shown_digits(number)?;
    let whole = digits.len() as i32 + exponent;
    if whole > 20 || exponent < -20 {
        return None;
    }
    let mut text = Text::with_capacity(24);
    if negative {
        text.push(b'-');
    }
    if whole <= 0 {
        text.extend_from_slice(b"0.");
        text.resize(text.len() + whole.unsigned_abs() as usize, b'0');
    }
    for (i, digit) in digits.iter().enumerate() {
        if i > 0 && i as i32 == whole {
            text.push(b'.');
        }
        text.push(*digit);
    }
    text.resize(text.len() + exponent.max(0) as usize, b'0');
    Some(text)
}

/// `1.57E-9`, for messages about numbers too large or too small to be written out.
fn number_to_scientific(number: Number) -> Option<Text> {
    let (negative, digits, exponent) = shown_digits(number)?;
    let magnitude = exponent + digits.len() as i32 - 1;
    let mut text = Text::with_capacity(24);
    if negative {
        text.push(b'-');
    }
    text.push(digits[0]);
    if digits.len() > 1 {
        text.push(b'.');
        text.extend_from_slice(&digits[1..]);
    }
    text.push(b'E');
    if magnitude < 0 {
        text.push(b'-');
    }
    push_number(&mut text, magnitude.unsigned_abs());
    Some(text)
}

/// The sign, the digits without the zeros at the end, and the power of ten of the last one.
fn shown_digits(number: Number) -> Option<(bool, Text, i32)> {
    let Decimal { negative, mut digits, mut exponent } = number.to_decimal()?;
    if digits == 0 {
        return Some((false, b"0".to_vec(), 0));
    }
    while digits % 10 == 0 {
        digits /= 10;
        exponent += 1;
    }
    let mut text = Text::with_capacity(16);
    while digits > 0 {
        text.push(b'0' + (digits % 10) as u8);
        digits /= 10;
    }
    text.reverse();
    Some((negative, text, exponent))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn number(text: &str) -> Value {
        Value::Number(Number::parse(text.as_bytes()).unwrap())
    }
    fn text(text: &str) -> Value {
        Value::Text(text.as_bytes().to_vec())
    }

    #[test]
    fn writes_numbers_like_a_spreadsheet() {
        for (value, expected) in [
            ("18400", "18400"),
            ("0.1", "0.1"),
            ("-2.50", "-2.5"),
            ("0.00001", "0.00001"),
            ("1234.5678", "1234.5678"),
            ("100000000000", "100000000000"),
            ("0", "0"),
            ("0.30000000000000004", "0.3"),
        ] {
            assert_eq!(number(value).display(), expected.as_bytes());
        }
        assert_eq!(number("1e25").to_text(), Err(Error::Unsupported));
        assert_eq!(number("1e25").display(), b"1E25");
        assert_eq!(number("-0.00000000157341700000012").display(), b"-1.57341700000012E-9");
    }

    #[test]
    fn compares_like_a_spreadsheet() {
        assert_eq!(number("0.30000000000000004").compare(&number("0.3")), Ordering::Equal);
        assert_eq!(number("-1").compare(&Value::Empty), Ordering::Less);
        assert_eq!(text("ABC").compare(&text("abc")), Ordering::Equal);
        assert_eq!(text("").compare(&Value::Empty), Ordering::Equal);
        assert_eq!(number("999").compare(&text("1")), Ordering::Less);
        assert_eq!(Value::Bool(false).compare(&text("z")), Ordering::Greater);
    }

    #[test]
    fn accepts_noise_and_refuses_a_forged_cent() {
        assert!(number("18.3333333333333").matches_stored(&number("18.33333333333333")));
        assert!(!number("864").matches_stored(&number("864.01")));
        assert!(!number("864").matches_stored(&number("964")));
        assert!(!number("1000000000").matches_stored(&number("1000000000.01")));
        assert!(Value::Error(Error::DivisionByZero).matches_stored(&text("#DIV/0!")));
        assert!(!Value::Error(Error::Unsupported).matches_stored(&text("unsupported x")));
        assert!(!number("1").matches_stored(&text("1")));
    }
}
