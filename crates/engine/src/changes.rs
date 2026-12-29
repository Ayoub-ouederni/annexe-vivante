//! Which cells differ between two versions of a file.
//!
//! This is the list people read. What decides who must sign is not this list but the
//! fingerprints, see [`crate::fingerprint`].

use crate::codec::{Decoder, Writer};
use crate::formula::token::{rewrite, Line};
use crate::refusal::{cell_name, clip, Position, Text};
use crate::schedule::Schedule;
use crate::value::Value;
use alloc::vec::Vec;

/// Listed changes. The count goes on, the list stops.
pub const LISTED: usize = 20;

/// What the cells of a version say, without the results: enough to compare with the next one.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Snapshot {
    sheets: Vec<Text>,
    cells: Vec<Written>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
struct Written {
    at: Position,
    kind: Kind,
    text: Text,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Kind {
    Formula,
    Label,
    /// A typed number or boolean.
    Input,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Change {
    pub sheet: Text,
    /// In the new version, or in the old one if the cell is gone.
    pub cell: Text,
    /// Empty if the cell is new.
    pub before: Text,
    /// Empty if the cell is gone.
    pub after: Text,
}

pub struct Changes {
    pub count: u32,
    /// The first [`LISTED`] ones.
    pub list: Vec<Change>,
}

impl Snapshot {
    pub fn of(schedule: &Schedule) -> Self {
        let cells = schedule.workbook.cells.iter().filter(|cell| cell.at != schedule.total_at).map(|cell| {
            let (kind, text) = match (&cell.formula, &cell.stored) {
                (Some(formula), _) => (Kind::Formula, formula.clone()),
                (None, Value::Text(text)) => (Kind::Label, text.clone()),
                (None, value) => (Kind::Input, value.display()),
            };
            Written { at: cell.at, kind, text }
        });
        Snapshot { sheets: schedule.workbook.names.sheets.clone(), cells: cells.collect() }
    }

    pub fn encode(&self) -> Vec<u8> {
        let mut writer = Writer::default();
        writer.int(self.sheets.len() as u32);
        self.sheets.iter().for_each(|name| writer.text(name));
        writer.int(self.cells.len() as u32);
        for cell in &self.cells {
            writer.position(cell.at);
            writer.byte(cell.kind as u8);
            writer.text(&cell.text);
        }
        writer.bytes
    }

    pub fn decode(bytes: &[u8]) -> Option<Self> {
        let mut decoder = Decoder::new(bytes);
        let sheets = (0..decoder.int()?).map(|_| decoder.text()).collect::<Option<Vec<Text>>>()?;
        let mut cells = Vec::new();
        for _ in 0..decoder.int()? {
            let at = decoder.position()?;
            let kind = match decoder.byte()? {
                0 => Kind::Formula,
                1 => Kind::Label,
                _ => Kind::Input,
            };
            cells.push(Written { at, kind, text: decoder.text()? });
        }
        Some(Snapshot { sheets, cells })
    }


    /// What changed from this version to `next`.
    pub fn changes_to(&self, next: &Snapshot) -> Changes {
        let moves: Vec<Move> = (0..self.sheets.len()).map(|sheet| Move::between(self, next, sheet as u16)).collect();
        let in_place: Vec<Move> = moves.iter().map(|m| Move { shift: 0, ..*m }).collect();
        let plain = self.compare(next, &in_place);
        if plain.count <= 1 || moves.iter().all(|m| m.shift == 0) {
            return plain;
        }
        // Rows were added or removed: follow the cells that only moved, if that explains more.
        let followed = self.compare(next, &moves);
        if followed.count < plain.count {
            followed
        } else {
            plain
        }
    }

    fn compare(&self, next: &Snapshot, moves: &[Move]) -> Changes {
        let mut found: Vec<(Position, Change)> = Vec::new();
        let mut count = 0;
        let mut seen = alloc::vec![false; next.cells.len()];
        let mut add = |at: Position, sheet: &Text, before: Text, after: Text| {
            count += 1;
            let change = Change { sheet: clip(sheet), cell: cell_name(at.row, at.column), before: clip(&before), after: clip(&after) };
            found.push((at, change));
        };
        for cell in &self.cells {
            let sheet_name = &self.sheets[cell.at.sheet as usize];
            let target = moves[cell.at.sheet as usize].follow(cell.at);
            let index = target.and_then(|at| next.cells.binary_search_by_key(&at, |other| other.at).ok());
            match index {
                Some(i) => {
                    seen[i] = true;
                    let other = &next.cells[i];
                    if (cell.kind, self.moved_text(cell, moves)) != (other.kind, Some(other.text.clone())) {
                        add(other.at, sheet_name, cell.shown(), other.shown());
                    }
                }
                None => add(cell.at, sheet_name, cell.shown(), Text::new()),
            }
        }
        for (cell, seen) in next.cells.iter().zip(seen) {
            if !seen {
                add(cell.at, &next.sheets[cell.at.sheet as usize], Text::new(), cell.shown());
            }
        }
        found.sort_by_key(|(at, _)| *at);
        found.truncate(LISTED);
        Changes { count, list: found.into_iter().map(|(_, change)| change).collect() }
    }

    /// A formula as the spreadsheet rewrites it when rows are added or removed.
    fn moved_text(&self, cell: &Written, moves: &[Move]) -> Option<Text> {
        if cell.kind != Kind::Formula || moves.iter().all(|m| m.shift == 0) {
            return Some(cell.text.clone());
        }
        rewrite(&cell.text, &mut |sheet, mut corner| {
            let sheet = match sheet {
                None => cell.at.sheet as usize,
                Some(name) => self.sheets.iter().position(|other| other.eq_ignore_ascii_case(name))?,
            };
            if let Some(Line { index, fixed }) = corner.row {
                corner.row = Some(Line { index: moves[sheet].row(index)?, fixed });
            }
            Some(corner)
        })
    }
}

impl Written {
    fn shown(&self) -> Text {
        match self.kind {
            Kind::Formula => [b"=", self.text.as_slice()].concat(),
            _ => self.text.clone(),
        }
    }
}

/// A block of rows added (`shift > 0`) or removed (`shift < 0`) at row `from`.
#[derive(Clone, Copy, Debug)]
struct Move {
    /// The same sheet in the next version, found by name.
    sheet: Option<u16>,
    from: u32,
    shift: i64,
}

impl Move {
    fn between(old: &Snapshot, new: &Snapshot, sheet: u16) -> Self {
        let name = &old.sheets[sheet as usize];
        let target = new.sheets.iter().position(|other| other.eq_ignore_ascii_case(name)).map(|i| i as u16);
        let mut result = Move { sheet: target, from: 0, shift: 0 };
        let Some(target) = target else { return result };
        // Labels do not change when rows move: the first one out of place marks the spot.
        let labels = |snapshot: &Snapshot, sheet: u16| -> Vec<(u32, u32, Text)> {
            let cells = snapshot.cells.iter().filter(|cell| cell.at.sheet == sheet && cell.kind == Kind::Label);
            cells.map(|cell| (cell.at.row, cell.at.column, cell.text.clone())).collect()
        };
        let (before, after) = (labels(old, sheet), labels(new, target));
        let last_row = |snapshot: &Snapshot, sheet: u16| {
            snapshot.cells.iter().filter(|cell| cell.at.sheet == sheet).map(|cell| cell.at.row).max().unwrap_or(0)
        };
        let shift = last_row(new, target) as i64 - last_row(old, sheet) as i64;
        let differs = before.iter().zip(&after).find(|(a, b)| a != b);
        if let (true, Some((a, b))) = (shift != 0, differs) {
            result.from = a.0.min(b.0);
            result.shift = shift;
        }
        result
    }

    fn row(&self, row: u32) -> Option<u32> {
        if self.shift == 0 || row < self.from {
            return Some(row);
        }
        let moved = row as i64 + self.shift;
        (moved >= self.from as i64).then_some(moved as u32)
    }

    fn follow(&self, at: Position) -> Option<Position> {
        Some(Position { sheet: self.sheet?, row: self.row(at.row)?, column: at.column })
    }
}
