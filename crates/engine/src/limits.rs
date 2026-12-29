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
pub const PARTS: usize = limit(256);
/// Everything the contract unpacks, all parts together.
pub const UNPACKED_BYTES: usize = limit(300 * 1024);
/// Text and formulas once spread over the cells: a file stores a repeated one only once.
pub const TEXT_BYTES: usize = limit(300 * 1024);
/// The longest text a calculation may build with `&`.
pub const JOINED_BYTES: usize = 512;
pub const SHEETS: usize = limit(16);
/// Cells that hold something, all sheets together.
pub const CELLS: usize = limit(2_500);
/// Units of calculation: one per operation, one per cell read. Counted over all test totals.
pub const WORK: u32 = limit(60_000) as u32;
/// Length of one formula, as in Excel.
pub const FORMULA_BYTES: usize = 8_192;
/// Parentheses inside parentheses.
pub const FORMULA_DEPTH: u32 = 32;
pub const PAYEES: usize = 40;
/// Merged areas, all sheets together.
pub const MERGES: usize = limit(200);
/// Nested XML elements. A sheet needs 8.
pub const XML_DEPTH: usize = 32;
/// The last row and column of an .xlsx sheet.
pub const ROWS: u32 = 1_048_576;
pub const COLUMNS: u32 = 16_384;
