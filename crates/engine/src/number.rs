//! IEEE-754 double precision numbers, computed with integers only.
//!
//! Spreadsheets calculate with 64-bit floats, and Soroban contracts are not allowed to use
//! float instructions. This module does the same arithmetic on the bit patterns, with the
//! same rounding (to nearest, ties to even). `crates/lab` compares it with a real processor.
//!
//! Infinities and NaN never appear in a spreadsheet: results that would overflow are
//! reported as `None` by [`Number::finite`] and become `#NUM!`.

const SIGN: u64 = 1 << 63;
const EXPONENT_MASK: u64 = 0x7ff << 52;
const FRACTION_MASK: u64 = (1 << 52) - 1;
const HIDDEN_BIT: u64 = 1 << 52;

const POWERS_OF_TEN: [u64; 20] = {
    let mut table = [1u64; 20];
    let mut i = 1;
    while i < 20 {
        table[i] = table[i - 1] * 10;
        i += 1;
    }
    table
};

/// `10^exponent` for exponents up to 38.
fn power_of_ten(exponent: u32) -> u128 {
    if exponent < 20 {
        POWERS_OF_TEN[exponent as usize] as u128
    } else {
        POWERS_OF_TEN[19] as u128 * POWERS_OF_TEN[(exponent - 19) as usize] as u128
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Number(u64);

/// How [`Number::round`] treats the digits it drops.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Rounding {
    /// Halves go away from zero, as `ROUND` does.
    Nearest,
    /// `ROUNDDOWN`, `TRUNC`.
    TowardZero,
    /// `ROUNDUP`.
    AwayFromZero,
}

/// `digits * 10^exponent`: the 15 significant digits a spreadsheet shows and compares.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Decimal {
    pub negative: bool,
    pub digits: u64,
    pub exponent: i32,
}

// Plain names on purpose: an operator would look like the arithmetic of the processor.
#[allow(clippy::should_implement_trait)]
impl Number {
    pub const ZERO: Number = Number(0);
    pub const ONE: Number = Number(0x3ff0_0000_0000_0000);
    pub const TWO: Number = Number(0x4000_0000_0000_0000);
    pub const HUNDRED: Number = Number(0x4059_0000_0000_0000);

    pub const fn from_bits(bits: u64) -> Self {
        Number(bits)
    }

    pub const fn to_bits(self) -> u64 {
        self.0
    }

    pub fn from_int(value: i64) -> Self {
        assemble(value < 0, value.unsigned_abs(), 0)
    }

    pub fn is_zero(self) -> bool {
        self.0 << 1 == 0
    }

    pub fn is_negative(self) -> bool {
        self.0 >> 63 == 1 && !self.is_zero()
    }

    /// `None` when a calculation overflowed.
    pub fn finite(self) -> Option<Self> {
        (self.0 & EXPONENT_MASK != EXPONENT_MASK).then_some(self)
    }

    pub fn negate(self) -> Self {
        if self.is_zero() {
            Self::ZERO
        } else {
            Number(self.0 ^ SIGN)
        }
    }

    pub fn abs(self) -> Self {
        Number(self.0 & !SIGN)
    }

    /// The significand and the power of two it is multiplied by.
    fn split(self) -> (u64, i32) {
        let exponent = (self.0 >> 52 & 0x7ff) as i32;
        let fraction = self.0 & FRACTION_MASK;
        if exponent == 0 {
            (fraction, -1074)
        } else {
            (fraction | HIDDEN_BIT, exponent - 1075)
        }
    }

    pub fn add(self, other: Self) -> Self {
        if self.is_zero() {
            return if other.is_zero() { Self::ZERO } else { other };
        }
        if other.is_zero() {
            return self;
        }
        let (large, small) = if self.abs().0 >= other.abs().0 { (self, other) } else { (other, self) };
        let (high, exponent) = large.split();
        let (low, low_exponent) = small.split();
        // Ten spare bits keep the rounding exact; the last one records whether anything was cut.
        let high = high << 10;
        let low = shift_right_sticky(low << 10, (exponent - low_exponent) as u32);
        let sum = if (large.0 ^ small.0) & SIGN == 0 { high + low } else { high - low };
        assemble(large.0 & SIGN != 0, sum, exponent - 10)
    }

    pub fn sub(self, other: Self) -> Self {
        self.add(other.negate())
    }

    pub fn mul(self, other: Self) -> Self {
        if self.is_zero() || other.is_zero() {
            return Self::ZERO;
        }
        let (a, a_exponent) = self.split();
        let (b, b_exponent) = other.split();
        let negative = (self.0 ^ other.0) & SIGN != 0;
        assemble_wide(negative, a as u128 * b as u128, a_exponent + b_exponent, false)
    }

    /// The caller rules out a zero divisor.
    pub fn div(self, other: Self) -> Self {
        if self.is_zero() || other.is_zero() {
            return Self::ZERO;
        }
        let (a, a_exponent) = self.split();
        let (b, b_exponent) = other.split();
        let (a_shift, b_shift) = (a.leading_zeros(), b.leading_zeros());
        let (a, b) = (a << a_shift, b << b_shift);
        let exponent = (a_exponent - a_shift as i32) - (b_exponent - b_shift as i32);
        let numerator = (a as u128) << 63;
        let (quotient, remainder) = (numerator / b as u128, numerator % b as u128);
        assemble_wide((self.0 ^ other.0) & SIGN != 0, quotient, exponent - 63, remainder != 0)
    }

    pub fn less_than(self, other: Self) -> bool {
        match (self.is_negative(), other.is_negative()) {
            (false, false) => self.abs().0 < other.abs().0,
            (true, true) => self.0 > other.0,
            (negative, _) => negative,
        }
    }

    /// The integer part, dropping the fraction. Saturates.
    pub fn to_int(self) -> i64 {
        let (significand, exponent) = self.abs().split();
        let magnitude = if exponent > 10 {
            i64::MAX
        } else if exponent >= 0 {
            (significand << exponent) as i64
        } else if exponent > -64 {
            (significand >> -exponent) as i64
        } else {
            0
        };
        if self.0 & SIGN != 0 {
            -magnitude
        } else {
            magnitude
        }
    }

    pub fn is_integer(self) -> bool {
        // Above 2^53 every number is an integer.
        self.split().1 >= 0 || Self::from_int(self.to_int()) == self || self.is_zero()
    }

    /// `digits * 10^exponent`, correctly rounded. `None` outside the range a schedule can need.
    pub fn from_decimal(decimal: Decimal) -> Option<Self> {
        let Decimal { negative, mut digits, mut exponent } = decimal;
        if digits == 0 {
            return Some(Self::ZERO);
        }
        if exponent > 38 {
            return None;
        }
        if exponent >= 0 {
            let significand = (digits as u128).checked_mul(power_of_ten(exponent as u32))?;
            return Some(assemble_wide(negative, significand, 0, false));
        }
        // Below 1e-18 or so, the last digits are dropped. Money does not go there.
        while exponent < -36 {
            digits /= 10;
            exponent += 1;
            if digits == 0 {
                return Some(Self::ZERO);
            }
        }
        let divisor = power_of_ten((-exponent) as u32);
        let shift = digits.leading_zeros() + 64;
        let numerator = (digits as u128) << shift;
        let (mut quotient, mut remainder) = (numerator / divisor, numerator % divisor);
        let mut binary_exponent = -(shift as i32);
        // Rounding needs at least 65 significant bits: extend the division until they are there.
        while remainder != 0 && quotient < 1u128 << 65 {
            let step = remainder.leading_zeros().min(30);
            if step == 0 {
                return None;
            }
            let extended = remainder << step;
            quotient = (quotient << step) | (extended / divisor);
            remainder = extended % divisor;
            binary_exponent -= step as i32;
        }
        Some(assemble_wide(negative, quotient, binary_exponent, remainder != 0))
    }

    /// Reads a number as written in a file or in a formula: `12`, `-0.5`, `1.5E-3`.
    pub fn parse(text: &[u8]) -> Option<Self> {
        let (negative, text) = match text.first()? {
            b'-' => (true, &text[1..]),
            b'+' => (false, &text[1..]),
            _ => (false, text),
        };
        let (mut digits, mut exponent) = (0u64, 0i32);
        let (mut after_point, mut any_digit) = (false, false);
        let mut i = 0;
        while i < text.len() {
            let c = text[i];
            if c.is_ascii_digit() {
                any_digit = true;
                if digits < 1_000_000_000_000_000_000 {
                    digits = digits * 10 + (c - b'0') as u64;
                    exponent -= after_point as i32;
                } else if !after_point {
                    exponent += 1;
                }
            } else if c == b'.' && !after_point {
                after_point = true;
            } else {
                break;
            }
            i += 1;
        }
        if !any_digit {
            return None;
        }
        if i < text.len() {
            exponent = exponent.checked_add(parse_exponent(&text[i..])?)?;
        }
        while digits != 0 && digits % 10 == 0 && exponent < 0 {
            digits /= 10;
            exponent += 1;
        }
        Self::from_decimal(Decimal { negative, digits, exponent })
    }

    /// The 15 significant digits a spreadsheet works with when it displays, compares or rounds.
    /// `None` below 1e-21 and above 1e33, where a schedule has no business.
    pub fn to_decimal(self) -> Option<Decimal> {
        let negative = self.is_negative();
        let (significand, exponent) = self.split();
        if significand == 0 {
            return Some(Decimal { negative, digits: 0, exponent: 0 });
        }
        // log10(2) is 1233/4096: a first guess of the position of the leading digit.
        let bits = 64 - significand.leading_zeros() as i32 + exponent;
        let mut magnitude = if bits >= 1 { (bits - 1) * 1233 / 4096 } else { (bits - 1) * 1233 / 4096 - 1 };
        loop {
            let ten_exponent = magnitude - 14;
            let digits = scale_to_int(significand, exponent, -ten_exponent)?;
            if digits >= 1_000_000_000_000_000 {
                magnitude += 1;
            } else if digits < 100_000_000_000_000 {
                magnitude -= 1;
            } else {
                return Some(Decimal { negative, digits: digits as u64, exponent: ten_exponent });
            }
        }
    }

    /// Rounds to `places` decimals, starting from the 15 digits shown, as spreadsheets do:
    /// 2.675 is stored a little below 2.675 and still rounds to 2.68.
    pub fn round(self, places: i32, rounding: Rounding) -> Self {
        let Some(decimal) = self.to_decimal() else {
            let tiny = self.abs().less_than(Self::ONE);
            return if tiny && rounding != Rounding::AwayFromZero { Self::ZERO } else { self };
        };
        let dropped = -places.clamp(-40, 40) - decimal.exponent;
        if decimal.digits == 0 || dropped <= 0 {
            return self;
        }
        let kept = decimal.settle(dropped as u32, rounding).drop_digits(dropped as u32, rounding);
        Self::from_decimal(Decimal { negative: decimal.negative, digits: kept, exponent: -places }).unwrap_or(self)
    }

    /// The largest integer not above the number, forgiving the noise after the 15th digit.
    pub fn floor(self) -> Self {
        // Away from zero is down for a negative number, and exact integers stay in place.
        self.round(0, if self.is_negative() { Rounding::AwayFromZero } else { Rounding::TowardZero })
    }

    /// The number a spreadsheet user believes they see.
    pub fn fifteen_digits(self) -> Self {
        self.to_decimal().and_then(Self::from_decimal).unwrap_or(self)
    }

    /// The amount in units of `10^-decimals`, cut down. One decimal further is rounded first:
    /// 18.4 - 1.84 - 14.4 - 0.86 - 0.87 gives 0.429999999999999, and that is 0.43.
    pub fn to_units(self, decimals: u32) -> Option<i128> {
        let decimal = self.to_decimal()?;
        let shift = decimal.exponent + decimals as i32 + 1;
        let tenths = if shift >= 0 {
            (decimal.digits as i128).checked_mul(10i128.checked_pow(shift as u32)?)?
        } else {
            decimal.drop_digits(shift.unsigned_abs(), Rounding::Nearest) as i128
        };
        let units = tenths / 10;
        Some(if decimal.negative { -units } else { units })
    }

    /// The opposite of [`Number::to_units`]: exact up to 15 digits, then the nearest double.
    pub fn from_units(units: i128, decimals: u32) -> Option<Self> {
        let digits = u64::try_from(units.unsigned_abs()).ok()?;
        Self::from_decimal(Decimal { negative: units < 0, digits, exponent: -(decimals as i32) })
    }
}

impl Decimal {
    /// Moves a value one step away from the limit onto the limit: a long calculation that
    /// should give 3000 may give 3000.00000000001, and rounding that up must not give 4000.
    fn settle(mut self, count: u32, rounding: Rounding) -> Self {
        if !(4..18).contains(&count) {
            return self;
        }
        let unit = POWERS_OF_TEN[count as usize];
        let limit = if rounding == Rounding::Nearest { unit / 2 } else { 0 };
        let rest = self.digits % unit;
        if rest + 1 == limit || rest + 1 == unit && limit == 0 {
            self.digits += 1;
        } else if rest == limit + 1 {
            self.digits -= 1;
        }
        self
    }

    /// The digits left after removing the last `count`.
    fn drop_digits(&self, count: u32, rounding: Rounding) -> u64 {
        if count >= 18 {
            return (rounding == Rounding::AwayFromZero && self.digits != 0) as u64;
        }
        let unit = POWERS_OF_TEN[count as usize];
        let (kept, rest) = (self.digits / unit, self.digits % unit);
        let up = match rounding {
            Rounding::Nearest => count > 0 && rest >= unit / 2,
            Rounding::TowardZero => false,
            Rounding::AwayFromZero => rest > 0,
        };
        kept + up as u64
    }
}

fn parse_exponent(text: &[u8]) -> Option<i32> {
    if text[0] | 32 != b'e' {
        return None;
    }
    let (negative, digits) = match text.get(1)? {
        b'-' => (true, &text[2..]),
        b'+' => (false, &text[2..]),
        _ => (false, &text[1..]),
    };
    if digits.is_empty() || digits.len() > 4 || !digits.iter().all(u8::is_ascii_digit) {
        return None;
    }
    let value = digits.iter().fold(0i32, |n, d| n * 10 + (d - b'0') as i32);
    Some(if negative { -value } else { value })
}

/// `significand * 2^exponent * 10^ten_exponent`, rounded to the nearest integer.
fn scale_to_int(significand: u64, exponent: i32, ten_exponent: i32) -> Option<u128> {
    if ten_exponent >= 0 {
        if ten_exponent > 36 {
            return None;
        }
        // 10^n = 5^n * 2^n: the power of two only moves the exponent.
        let scaled = (significand as u128).checked_mul(5u128.pow(ten_exponent as u32))?;
        let exponent = exponent + ten_exponent;
        if exponent >= 0 {
            return (scaled.leading_zeros() as i32 > exponent).then(|| scaled << exponent);
        }
        let shift = exponent.unsigned_abs();
        return Some(if shift >= 128 { 0 } else { (scaled + (1u128 << (shift - 1))) >> shift });
    }
    let divisor = power_of_ten((-ten_exponent) as u32);
    if exponent >= 0 {
        let scaled = (exponent <= 64).then(|| (significand as u128) << exponent)?;
        Some((scaled + divisor / 2) / divisor)
    } else {
        let divisor = divisor.checked_shl(exponent.unsigned_abs())?;
        Some((significand as u128 + divisor / 2) / divisor)
    }
}

fn shift_right_sticky(value: u64, shift: u32) -> u64 {
    match shift {
        0 => value,
        1..=63 => value >> shift | (value << (64 - shift) != 0) as u64,
        _ => (value != 0) as u64,
    }
}

/// Packs `significand * 2^exponent`, rounding to nearest, ties to even.
/// The lowest bit of `significand` may stand for "something non-zero was cut here".
fn assemble(negative: bool, significand: u64, exponent: i32) -> Number {
    let sign = if negative { SIGN } else { 0 };
    if significand == 0 {
        return Number(0);
    }
    let shift = significand.leading_zeros();
    let mut significand = significand << shift;
    let mut biased = exponent - shift as i32 + 63 + 1023;
    if biased >= 0x7ff {
        return Number(sign | EXPONENT_MASK);
    }
    if biased <= 0 {
        significand = shift_right_sticky(significand, (1 - biased) as u32);
        biased = 0;
    }
    let (kept, cut) = (significand >> 11, significand & 0x7ff);
    let kept = kept + (cut > 0x400 || cut == 0x400 && kept & 1 == 1) as u64;
    if biased == 0 {
        Number(sign | kept)
    } else {
        // `kept` may have become 2^53: the carry moves into the exponent, as it should.
        Number(sign | (((biased as u64) << 52) + (kept - HIDDEN_BIT)))
    }
}

fn assemble_wide(negative: bool, significand: u128, exponent: i32, cut: bool) -> Number {
    let shift = 64u32.saturating_sub(significand.leading_zeros());
    let low = significand & ((1u128 << shift) - 1);
    let mut high = (significand >> shift) as u64;
    let mut exponent = exponent + shift as i32;
    if cut || low != 0 {
        // Make room for the marker bit without losing a digit.
        let room = high.leading_zeros().min(1);
        high = high << room | 1;
        exponent -= room as i32;
    }
    assemble(negative, high, exponent)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn n(text: &str) -> Number {
        Number::parse(text.as_bytes()).unwrap()
    }
    fn f(x: Number) -> f64 {
        f64::from_bits(x.to_bits())
    }

    #[test]
    fn matches_the_processor_on_known_traps() {
        assert_eq!(f(n("0.1").add(n("0.2"))), 0.1 + 0.2);
        assert_eq!(f(n("1").div(n("3"))), 1.0 / 3.0);
        assert_eq!(f(n("1e16").add(n("1"))), 1e16 + 1.0);
        assert_eq!(f(n("-2.5").mul(n("4"))), -10.0);
        assert_eq!(f(n("123456789012345678901234567890")), 123456789012345678901234567890f64);
        assert_eq!(f(n("-2.7755575615628914E-17")), -2.7755575615628914E-17);
        assert_eq!(n("0").sub(n("0")).to_bits(), 0);
        assert!(n("1e19").mul(n("1e19")).finite().is_some());
    }

    #[test]
    fn rejects_what_is_not_a_number() {
        for text in ["", "-", ".", "1.2.3", "1e", "1e+", "12a", "e5", "1e99999", "0x10", "--1", "1 "] {
            assert_eq!(Number::parse(text.as_bytes()), None, "{text:?}");
        }
    }

    #[test]
    fn rounds_like_a_spreadsheet() {
        let cases = [
            ("2.675", 2, Rounding::Nearest, "2.68"),
            ("-2.675", 2, Rounding::Nearest, "-2.68"),
            ("1.005", 2, Rounding::Nearest, "1.01"),
            ("1234.5", -2, Rounding::Nearest, "1200"),
            ("0.5", 0, Rounding::Nearest, "1"),
            ("0.4", 0, Rounding::Nearest, "0"),
            ("2.671", 2, Rounding::AwayFromZero, "2.68"),
            ("2.679", 2, Rounding::TowardZero, "2.67"),
            ("0.001", 0, Rounding::AwayFromZero, "1"),
            ("5", 3, Rounding::Nearest, "5"),
            ("44", -2, Rounding::Nearest, "0"),
        ];
        for (value, places, rounding, expected) in cases {
            assert_eq!(n(value).round(places, rounding), n(expected), "{value} to {places}");
        }
        // One step of the 15th digit away from the limit is noise.
        for (value, rounding, expected) in [
            ("3.00000000000001", Rounding::AwayFromZero, "3"),
            ("2.99999999999999", Rounding::TowardZero, "3"),
            ("2.49999999999999", Rounding::Nearest, "3"),
            ("2.50000000000001", Rounding::Nearest, "3"),
            ("2.99999999999998", Rounding::TowardZero, "2"),
            ("2.0000000001", Rounding::AwayFromZero, "3"),
        ] {
            assert_eq!(n(value).round(0, rounding), n(expected), "{value}");
        }
    }

    #[test]
    fn floor_forgives_float_noise() {
        assert_eq!(n("0.3").div(n("0.1")).floor(), n("3"));
        assert_eq!(n("-1.5").floor(), n("-2"));
        assert_eq!(n("-2").floor(), n("-2"));
        assert_eq!(n("7.99").floor(), n("7"));
    }

    #[test]
    fn money_units_are_cut_down() {
        assert_eq!(n("1.84").to_units(7), Some(18_400_000));
        assert_eq!(n("0.00000019").to_units(7), Some(1));
        assert_eq!(n("0.429999999999999").to_units(7), Some(4_300_000));
        assert_eq!(n("0.42999999").to_units(7), Some(4_299_999));
        assert_eq!(n("-3").to_units(7), Some(-30_000_000));
        assert_eq!(n("0").to_units(7), Some(0));
        assert_eq!(Number::from_units(184_000_000_000, 7), Some(n("18400")));
        assert_eq!(Number::from_units(1, 7), Some(n("0.0000001")));
        for units in [1i128, 999_999_999_999_999, 123_456_789_012_345] {
            assert_eq!(Number::from_units(units, 7).unwrap().to_units(7), Some(units));
        }
    }
}
