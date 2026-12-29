//! Which cells differ between two versions of a file.
//!
//! This is the list people read. What decides who must sign is not this list but the
//! fingerprints, see [`crate::people`].

use crate::codec::{Decoder, Writer};
use crate::formula::token::{rewrite, Line};
use crate::people::Party;
use crate::refusal::{cell_name, clip, Position, Text};
use crate::schedule::Schedule;
use crate::value::Value;
use alloc::vec::Vec;

/// Listed changes. The count goes on, the list stops.
pub const LISTED: usize = 20;

/// What the next version will be compared with: the people, and what the cells say without
/// their results.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Snapshot {
    pub people: Vec<Party>,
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

#[derive(Clone, Debug, Default)]
pub struct Changes {
    pub count: u32,
    /// The first [`LISTED`] ones.
    pub list: Vec<Change>,
}

impl Snapshot {
    pub fn new(schedule: &Schedule, people: Vec<Party>) -> Self {
        let cells = schedule.workbook.cells.iter().filter(|cell| cell.at != schedule.total_at).map(|cell| {
            let (kind, text) = match (&cell.formula, &cell.stored) {
                (Some(formula), _) => (Kind::Formula, formula.clone()),
                (None, Value::Text(text)) => (Kind::Label, text.clone()),
                (None, value) => (Kind::Input, value.display()),
            };
            Written { at: cell.at, kind, text }
        });
        Snapshot { people, sheets: schedule.workbook.names.sheets.clone(), cells: cells.collect() }
    }

    pub fn encode(&self) -> Vec<u8> {
        let mut writer = Writer::default();
        writer.int(self.people.len() as u32);
        for party in &self.people {
            writer.bytes.extend_from_slice(&party.address);
            writer.bytes.extend_from_slice(&party.fingerprint);
        }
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
        let mut people = Vec::new();
        for _ in 0..decoder.int()? {
            let (address, fingerprint) = (decoder.take(56)?.try_into().ok()?, decoder.take(32)?.try_into().ok()?);
            people.push(Party { address, fingerprint });
        }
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
        Some(Snapshot { people, sheets, cells })
    }

    /// What changed from this version to `next`.
    pub fn changes_to(&self, next: &Snapshot) -> Changes {
        let moves: Vec<Move> = (0..self.sheets.len()).map(|sheet| Move::between(self, next, sheet as u16)).collect();
        let in_place: Vec<Move> = moves.iter().map(|m| Move { shift: 0, ..*m }).collect();
        // Rows were added or removed: follow the cells that only moved, unless comparing
        // each cell with the one now in its place explains as much.
        let followed = match moves.iter().any(|m| m.shift != 0) {
            true => self.compare(next, &moves, u32::MAX),
            false => None,
        };
        let most = followed.as_ref().map_or(u32::MAX, |changes| changes.count);
        self.compare(next, &in_place, most).or(followed).unwrap_or_default()
    }

    /// `None` if there are more than `most` changes.
    fn compare(&self, next: &Snapshot, moves: &[Move], most: u32) -> Option<Changes> {
        let mut found = Found { list: Vec::new(), count: 0, most };
        let mut seen = alloc::vec![false; next.cells.len()];
        let mut expected = 0;
        for cell in &self.cells {
            let sheet = cell.at.sheet as usize;
            let index = moves.get(sheet)?.follow(cell.at).and_then(|at| next.find(at, expected));
            let other = index.and_then(|i| next.cells.get(i));
            if let Some(i) = index {
                *seen.get_mut(i)? = true;
                expected = i + 1;
            }
            if !other.is_some_and(|other| self.is_same(cell, other, moves)) {
                found.add(self.sheets.get(sheet)?, Some(cell), other)?;
            }
        }
        for (cell, seen) in next.cells.iter().zip(seen) {
            if !seen {
                found.add(next.sheets.get(cell.at.sheet as usize)?, None, Some(cell))?;
            }
        }
        Some(Changes { count: found.count, list: found.list.into_iter().map(|(_, change)| change).collect() })
    }

    /// The index of the cell at a place, which is most often the `expected` one.
    #[inline(never)]
    fn find(&self, at: Position, expected: usize) -> Option<usize> {
        if self.cells.get(expected).is_some_and(|cell| cell.at == at) {
            return Some(expected);
        }
        self.cells.binary_search_by_key(&at, |cell| cell.at).ok()
    }

    /// Whether a cell says the same thing as before. A formula is first rewritten as the
    /// spreadsheet does when rows are added or removed.
    #[inline(never)]
    fn is_same(&self, cell: &Written, other: &Written, moves: &[Move]) -> bool {
        if cell.kind != other.kind {
            return false;
        }
        if cell.kind != Kind::Formula || moves.iter().all(|m| m.shift == 0) {
            return cell.text == other.text;
        }
        let moved = rewrite(&cell.text, &mut |sheet, mut corner| {
            let sheet = match sheet {
                None => cell.at.sheet as usize,
                Some(name) => self.sheets.iter().position(|other| other.eq_ignore_ascii_case(name))?,
            };
            if let Some(Line { index, fixed }) = corner.row {
                corner.row = Some(Line { index: moves.get(sheet)?.row(index)?, fixed });
            }
            Some(corner)
        });
        moved.as_ref() == Some(&other.text)
    }

    /// The labels of a sheet. They do not change when rows move.
    fn labels(&self, sheet: u16) -> impl Iterator<Item = &Written> {
        self.cells.iter().filter(move |cell| cell.at.sheet == sheet && cell.kind == Kind::Label)
    }

    fn last_row(&self, sheet: u16) -> u32 {
        self.cells.iter().rfind(|cell| cell.at.sheet == sheet).map_or(0, |cell| cell.at.row)
    }
}

/// The changes seen so far: how many, and the first ones in reading order.
struct Found {
    list: Vec<(Position, Change)>,
    count: u32,
    most: u32,
}

impl Found {
    /// `None` when there are too many.
    #[inline(never)]
    fn add(&mut self, sheet: &Text, before: Option<&Written>, after: Option<&Written>) -> Option<()> {
        self.count += 1;
        let at = after.or(before)?.at;
        let place = self.list.partition_point(|(other, _)| *other <= at);
        if place < LISTED {
            let shown = |cell: Option<&Written>| cell.map(|cell| clip(&cell.shown())).unwrap_or_default();
            let change = Change {
                sheet: clip(sheet),
                cell: cell_name(at.row, at.column),
                before: shown(before),
                after: shown(after),
            };
            self.list.insert(place, (at, change));
            self.list.truncate(LISTED);
        }
        (self.count <= self.most).then_some(())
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
        // The first label out of place marks the spot.
        let place = |cell: &Written| (cell.at.row, cell.at.column);
        let mut pairs = old.labels(sheet).zip(new.labels(target));
        let differs = pairs.find(|(a, b)| place(a) != place(b) || a.text != b.text);
        let shift = new.last_row(target) as i64 - old.last_row(sheet) as i64;
        if let (true, Some((a, b))) = (shift != 0, differs) {
            result.from = a.at.row.min(b.at.row);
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
