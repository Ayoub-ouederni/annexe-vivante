//! Turns a workbook that was not made for the contract into one that it accepts.
//!
//! The contract refuses what it cannot be sure of. This part does the opposite: it reads as
//! much as it can of a file, says what is in the way, and writes a new workbook where the
//! contract finds its total and its table. Nothing is decided here: the page asks the owner
//! of the file, and this part does what they chose.
//!
//! ```text
//! file ─► read      cells and looks, hidden or not
//!      ─► show      what the page draws, and what a click means
//!      ─► graph     who depends on whom, and what cannot be calculated
//!      ─► adopt     the new workbook ─► write
//!      ─► problems  everything that is wrong at once, for a file made by hand
//! ```

pub mod adopt;
pub mod graph;
pub mod problems;
pub mod read;
pub mod show;
mod write;

pub use read::Old;

use adopt::{Line, Plan};
use alloc::vec::Vec;
use engine::number::Number;
use engine::package::xml::parse_u32;
use engine::refusal::Position;

/// `sheet`, `row` and `column`, all as numbers. Sheets count from 0.
pub fn read_position(fields: &[&[u8]]) -> Option<Position> {
    let number = |i: usize| parse_u32(fields.get(i)?);
    Some(Position { sheet: number(0)? as u16, row: number(1)?, column: number(2)? })
}

/// A plan as the page writes it: one line per choice, its fields separated by tabs.
///
/// ```text
/// title   The Long Shore
/// source  split-sheet.xlsx
/// income  0  20  5
/// before  13000
/// compact
/// fix     0  12  2  0
/// line    0  11  5  G...  2250  Maya Lind
/// ```
///
/// The fourth field of a `line` after its cell and address is what was already paid, or
/// nothing.
pub fn read_plan(text: &[u8]) -> Option<Plan> {
    let nowhere = Position { sheet: 0, row: 0, column: 0 };
    let mut plan = Plan {
        title: Vec::new(),
        source: Vec::new(),
        income: nowhere,
        before: None,
        fixes: Vec::new(),
        lines: Vec::new(),
        compact: false,
    };
    for line in text.split(|c| *c == b'\n') {
        let fields: Vec<&[u8]> = line.split(|c| *c == b'\t').collect();
        let (name, fields) = fields.split_first()?;
        let field = |i: usize| fields.get(i).map(|field| field.to_vec()).unwrap_or_default();
        match *name {
            b"title" => plan.title = field(0),
            b"source" => plan.source = field(0),
            b"income" => plan.income = read_position(fields)?,
            b"before" => plan.before = Some(Number::parse(&field(0))?),
            b"compact" => plan.compact = true,
            b"fix" => plan.fixes.push((read_position(fields)?, field(3))),
            b"line" => plan.lines.push(Line {
                amount: read_position(fields)?,
                address: field(3),
                paid: Number::parse(&field(4)),
                name: field(5),
            }),
            _ => return None,
        }
    }
    (plan.income != nowhere).then_some(plan)
}
