//! Why a file is refused, and where.
//!
//! Every way a file can be wrong has a name. Nothing in this crate panics on purpose:
//! a surprise in a file ends in a [`Refusal`], with the cell when there is one.

use alloc::{boxed::Box, vec::Vec};

/// Text from a file, as UTF-8 bytes. Never assumed valid.
pub type Text = Vec<u8>;

macro_rules! reasons {
    ($($(#[$doc:meta])* $variant:ident = $name:literal,)*) => {
        /// The name of a broken rule. Names are part of the public interface.
        #[derive(Clone, Copy, Debug, PartialEq, Eq)]
        pub enum Reason { $($(#[$doc])* $variant,)* }

        impl Reason {
            pub const ALL: &'static [Reason] = &[$(Reason::$variant,)*];

            pub const fn name(self) -> &'static str {
                match self { $(Reason::$variant => $name,)* }
            }
        }
    };
}

reasons! {
    // The package
    /// Not an .xlsx file at all.
    NotAWorkbook = "not_a_workbook",
    PasswordProtected = "password_protected",
    /// The archive contradicts itself: sizes, checksums, offsets.
    ArchiveDamaged = "archive_damaged",
    /// Two parts share a name: two programs could read two different sheets.
    DuplicatePart = "duplicate_part",
    MacrosInside = "macros_inside",
    LinkedWorkbook = "linked_workbook",
    XmlDamaged = "xml_damaged",
    // Size
    FileTooLarge = "file_too_large",
    TooManyCells = "too_many_cells",
    TooMuchWork = "too_much_work",
    // What the eye cannot see
    HiddenSheet = "hidden_sheet",
    HiddenRow = "hidden_row",
    HiddenColumn = "hidden_column",
    /// A value under a merged cell, where nobody can see it.
    HiddenByMerge = "hidden_by_merge",
    // Formulas
    UnknownFunction = "unknown_function",
    /// `TODAY`, `RAND`: the result changes from one day or one reader to the next.
    ChangesByItself = "changes_by_itself",
    UnsupportedFormula = "unsupported_formula",
    CircularFormula = "circular_formula",
    /// A defined name with two meanings, or too many names.
    BadNames = "bad_names",
    NumberOutOfRange = "number_out_of_range",
    // Results
    /// The file has formulas without results: no spreadsheet ever computed it.
    NeverCalculated = "never_calculated",
    /// The result stored in the file is not what the formula gives.
    ValueForged = "value_forged",
    // The schedule
    TotalMissing = "total_missing",
    TotalTwice = "total_twice",
    TotalNotTyped = "total_not_typed",
    TableMissing = "table_missing",
    TableTwice = "table_twice",
    NoPayees = "no_payees",
    TooManyPayees = "too_many_payees",
    PayeeUnnamed = "payee_unnamed",
    BadAddress = "bad_address",
    DueNotANumber = "due_not_a_number",
    DueNegative = "due_negative",
    PaysTooMuch = "pays_too_much",
}

/// A cell, by position. Rows and columns start at 1.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct Position {
    pub sheet: u16,
    pub row: u32,
    pub column: u32,
}

/// Why, where, and what was there instead.
///
/// The details are behind a pointer: a refusal goes through many hands before it reaches
/// the reader, and copying them each time made the contract a quarter larger.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Refusal(Box<Details>);

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Details {
    pub reason: Reason,
    /// Name of the sheet, empty when the whole file is at fault.
    pub sheet: Text,
    /// Such as `B9`, empty when no single cell is at fault.
    pub cell: Text,
    /// What the file says.
    pub found: Text,
    /// What was expected instead.
    pub expected: Text,
}

impl core::ops::Deref for Refusal {
    type Target = Details;

    fn deref(&self) -> &Details {
        &self.0
    }
}

impl Refusal {
    #[inline(never)]
    pub fn new(reason: Reason) -> Self {
        let nothing = Text::new;
        Refusal(Box::new(Details { reason, sheet: nothing(), cell: nothing(), found: nothing(), expected: nothing() }))
    }

    #[inline(never)]
    pub fn found(mut self, found: &[u8]) -> Self {
        self.0.found = clip(found);
        self
    }

    #[inline(never)]
    pub fn expected(mut self, expected: &[u8]) -> Self {
        self.0.expected = clip(expected);
        self
    }

    #[inline(never)]
    pub fn at(mut self, sheet: &[u8], row: u32, column: u32) -> Self {
        self.0.cell = cell_name(row, column);
        self.in_sheet(sheet)
    }

    #[inline(never)]
    pub fn in_sheet(mut self, sheet: &[u8]) -> Self {
        self.0.sheet = clip(sheet);
        self
    }
}

impl From<Reason> for Refusal {
    fn from(reason: Reason) -> Self {
        Refusal::new(reason)
    }
}

/// Keeps messages short enough for an event, without cutting a character in two.
pub fn clip(text: &[u8]) -> Text {
    const LONGEST: usize = 80;
    if text.len() <= LONGEST {
        return text.to_vec();
    }
    let mut end = LONGEST;
    while end > 0 && text[end] & 0xc0 == 0x80 {
        end -= 1;
    }
    let mut clipped = text[..end].to_vec();
    clipped.extend_from_slice("…".as_bytes());
    clipped
}

/// `(9, 2)` is `B9`.
pub fn cell_name(row: u32, column: u32) -> Text {
    let mut name = column_name(column);
    push_number(&mut name, row);
    name
}

pub fn column_name(column: u32) -> Text {
    let mut letters = Text::new();
    let mut rest = column;
    while rest > 0 {
        letters.insert(0, b'A' + ((rest - 1) % 26) as u8);
        rest = (rest - 1) / 26;
    }
    letters
}

pub fn push_number(text: &mut Text, value: u32) {
    let start = text.len();
    let mut rest = value;
    loop {
        text.insert(start, b'0' + (rest % 10) as u8);
        rest /= 10;
        if rest == 0 {
            return;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_cells() {
        assert_eq!(cell_name(9, 2), b"B9");
        assert_eq!(cell_name(1_048_576, 16_384), b"XFD1048576");
        assert_eq!(cell_name(10, 27), b"AA10");
        assert_eq!(cell_name(1, 26), b"Z1");
    }

    #[test]
    fn reason_names_are_unique_and_fit_a_symbol() {
        for (i, a) in Reason::ALL.iter().enumerate() {
            assert!(a.name().len() <= 32);
            assert!(Reason::ALL[i + 1..].iter().all(|b| a.name() != b.name()));
        }
    }

    #[test]
    fn clips_between_characters() {
        let long = "é".repeat(60);
        assert!(core::str::from_utf8(&clip(long.as_bytes())).is_ok());
        assert_eq!(clip(b"short"), b"short");
    }
}
