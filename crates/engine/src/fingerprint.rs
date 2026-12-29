//! A fingerprint of everything a cell's result depends on.
//!
//! Each cell is hashed with the fingerprints of the cells it reads, down to typed values and
//! to the total. Two cells with the same fingerprint give the same result for every possible
//! total, wherever they sit on the sheet. That is how the contract knows, without guessing,
//! whose pay a new version changes.
//!
//! What does not depend on the total was already replaced by its result, see
//! [`Program::fold`]: writing `=0.2*2` instead of `0.4` changes nobody's pay.

use crate::codec::Writer;
use crate::formula::{Op, Reading};
use crate::program::{Content, Program};
use crate::value::Value;
use alloc::{vec, vec::Vec};

pub type Hash = [u8; 32];
/// SHA-256. The contract uses the one built into the network.
pub type Hasher<'a> = &'a dyn Fn(&[u8]) -> Hash;

// One mark per kind of content, so that two different cells never hash the same bytes.
const TYPED: u8 = b'V';
const TOTAL: u8 = b'T';
const FORMULA: u8 = b'F';
const GRID: u8 = b'G';
const NUMBERS: u8 = b'N';

/// The fingerprint of every cell of a program.
pub fn fingerprints(program: &Program, hash: Hasher) -> Vec<Hash> {
    let mut all = vec![[0u8; 32]; program.contents.len()];
    for (i, content) in program.contents.iter().enumerate() {
        let mut writer = Writer::default();
        match content {
            Content::Value(value) => {
                writer.byte(TYPED);
                writer.value(value);
            }
            Content::Total => writer.byte(TOTAL),
            Content::Formula(_) => continue,
        }
        all[i] = hash(&writer.bytes);
    }
    for i in &program.order {
        let i = *i as usize;
        if let Content::Formula(ops) = &program.contents[i] {
            all[i] = hash(&describe(program, ops, &all));
        }
    }
    all
}

fn describe(program: &Program, ops: &[Op], known: &[Hash]) -> Vec<u8> {
    let mut writer = Writer::default();
    writer.byte(FORMULA);
    for op in ops {
        let Op::Area(area, reading) = op else {
            writer.plain_op(op);
            continue;
        };
        let mut sources = Writer::default();
        let mut count = 0;
        program.cells.each(area, &mut |i| {
            let at = program.cells.position(i);
            match reading {
                Reading::Grid => {
                    sources.int(at.row - area.first_row);
                    sources.int(at.column - area.first_column);
                }
                // `SUM` does not see labels, so moving or adding one changes nothing.
                Reading::Numbers if is_label(&program.contents[i]) => return true,
                Reading::Numbers => {}
            }
            sources.bytes.extend_from_slice(&known[i]);
            count += 1;
            true
        });
        match reading {
            Reading::Grid => {
                writer.byte(GRID);
                writer.int(area.rows());
                writer.int(area.columns());
            }
            Reading::Numbers => writer.byte(NUMBERS),
        }
        writer.int(count);
        writer.bytes.extend_from_slice(&sources.bytes);
    }
    writer.bytes
}

fn is_label(content: &Content) -> bool {
    matches!(content, Content::Value(Value::Text(_)))
}
