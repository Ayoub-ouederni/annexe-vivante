//! Every size has a maximum.
//!
//! A Soroban transaction has 400 million instructions, and running out cannot be caught:
//! the whole transaction falls. These limits keep the worst accepted file under that
//! ceiling. `crates/lab` measures it; see docs/COSTS.md for the numbers.

const fn limit(normal: usize) -> usize {
    if cfg!(feature = "lab") {
        normal * 1_000
    } else {
        normal
    }
}

/// The whole .xlsx file.
pub const FILE_BYTES: usize = limit(480 * 1024);
/// Parts in the archive. A normal workbook has 10 to 40.
pub const PARTS: usize = limit(100);
/// The name of a part, or the identifier of a link between two parts.
pub const NAME_BYTES: usize = limit(100);
/// Links from the workbook to its parts.
pub const RELATIONS: usize = limit(64);
/// Names given to cells, and what each may stand for.
pub const DEFINED_NAMES: usize = limit(256);
pub const DEFINITION_BYTES: usize = 200;
/// Groups of hidden columns, for one sheet.
pub const COLUMN_GROUPS: usize = limit(40);
/// Everything the contract unpacks, all parts together.
pub const UNPACKED_BYTES: usize = limit(144 * 1024);
/// Text and formulas once spread over the cells: a file stores a repeated one only once.
pub const TEXT_BYTES: usize = limit(50 * 1024);
/// The longest text a calculation may build with `&`.
pub const JOINED_BYTES: usize = 512;
pub const SHEETS: usize = limit(16);
/// Cells that hold something, all sheets together.
pub const CELLS: usize = limit(1_500);

/// The work a file may ask for, in thousands of instructions. Reading, understanding the
/// formulas and calculating share this allowance: a sheet can have many cells, or fewer
/// cells and heavy formulas. The prices below were measured on the compiled contract.
pub const WORK: u32 = limit(290_000) as u32;
/// For one total, when a file is read. The file is refused above that.
pub const WORK_PER_TOTAL: u32 = limit(40_000) as u32;
/// For one total, when people are paid. Some functions read more cells for some totals than
/// for others: four times more is still paid, and twice this fits in a transaction.
pub const WORK_WHEN_PAYING: u32 = 4 * WORK_PER_TOTAL;

/// Prices, in thousands of instructions.
pub mod price {
    /// Four bytes to unpack, check and read.
    pub const FOUR_BYTES: usize = 3;
    pub const XML_ELEMENT: usize = 35;
    pub const CELL: usize = 45;
    pub const DEFINED_NAME: usize = 150;
    /// To understand a formula, put it in order and compare it with the next version.
    pub const FORMULA: usize = 80;
    pub const FORMULA_BYTE: usize = 21;
    /// To rewrite a formula stretched over several cells.
    pub const COPIED_BYTE: usize = 15;
    /// One cell named by a formula, to find who depends on it. Counted even if a condition
    /// keeps the formula from ever reading it.
    pub const LINK: u32 = 30;
    /// The same, when this cell is a formula too: they have to be put in order.
    pub const ORDER: u32 = 15;
    /// One operation of a formula, or one cell read by it.
    pub const STEP: u32 = 13;
    /// Four bytes of a text looked at.
    pub const FOUR_TEXT_BYTES: u32 = 1;
}

/// Length of one formula, as in Excel.
pub const FORMULA_BYTES: usize = 8_192;
/// Parentheses inside parentheses.
pub const FORMULA_DEPTH: u32 = 32;
pub const PAYEES: usize = 40;
/// Merged areas, and cells on their rows, all sheets together.
pub const MERGES: usize = limit(5_000);
/// Nested XML elements. A sheet needs 8.
pub const XML_DEPTH: usize = 32;
/// The last row and column of an .xlsx sheet.
pub const ROWS: u32 = 1_048_576;
pub const COLUMNS: u32 = 16_384;
