//! Who depends on whom in an old workbook, and what the engine cannot calculate.
//!
//! The engine knows some functions, not all of them. A cell it cannot calculate, or whose
//! result it does not find again, is *strange*: here it keeps the value written in the file,
//! so that the rest can still be calculated. Whether that is acceptable depends on what the
//! cell is for, see [`super::adopt`].

use super::read::Old;
use alloc::{vec, vec::Vec};
use engine::formula::token::{Corner, Line, Token, Tokens};
use engine::formula::{compile, Area, Names, Op, Problem, Reading};
use engine::limits;
use engine::number::Number;
use engine::program::{Cells, Content, Program};
use engine::refusal::{Position, Reason, Text};
use engine::value::{Error, Value};

#[derive(Clone, Debug)]
pub struct Strange {
    pub reason: Reason,
    /// The piece of the formula that is at fault, or the value written in the file.
    pub found: Text,
    /// The value the formula gives, when it is not the one written in the file.
    pub expected: Text,
    /// Whether everything this cell reads is known, and its value can be trusted.
    pub sure: bool,
}

/// A content chosen by the owner of the file, instead of the one in the file.
pub type Input = (Position, Value);

pub struct Graph {
    pub program: Program,
    /// The value of each cell, as written in the file.
    pub stored: Vec<Value>,
    pub strange: Vec<Option<Strange>>,
    /// The areas each formula reads, even when it cannot be calculated.
    reads: Vec<Vec<Op>>,
}

/// The names of the workbook that the engine understands.
pub fn names_of(old: &Old) -> Names {
    let mut names = Names::default();
    names.sheets = old.sheets.iter().map(|sheet| sheet.name.clone()).collect();
    for name in &old.names {
        names.define(&name.name, name.sheet, &name.formula);
    }
    names
}

impl Graph {
    /// `extra` are places that must exist, even if the file has nothing there.
    pub fn new(old: &Old, extra: &[Position]) -> Self {
        let names = names_of(old);
        let mut cells: Vec<Prepared> = Vec::with_capacity(old.cells.len() + extra.len());
        for cell in old.cells.iter().filter(|cell| cell.formula.is_some() || !cell.stored.is_empty()) {
            cells.push(prepare(&names, cell.at, cell.formula.as_deref(), &cell.stored, cell.strange));
        }
        for at in extra {
            if let Err(place) = cells.binary_search_by_key(at, |cell| cell.at) {
                cells.insert(place, prepare(&names, *at, None, &Value::Empty, None));
            }
        }
        let places = Cells::new(cells.iter().map(|cell| cell.at).collect());
        let mut graph = Graph {
            program: Program { cells: places, contents: Vec::new(), order: Vec::new() },
            stored: Vec::with_capacity(cells.len()),
            strange: Vec::with_capacity(cells.len()),
            reads: Vec::with_capacity(cells.len()),
        };
        for cell in cells {
            graph.program.contents.push(cell.content);
            graph.stored.push(cell.stored);
            graph.strange.push(cell.strange);
            graph.reads.push(cell.reads);
        }
        graph.settle();
        graph
    }

    pub fn find(&self, at: Position) -> Option<usize> {
        self.program.cells.find(at.sheet, at.row, at.column)
    }

    pub fn len(&self) -> usize {
        self.program.contents.len()
    }

    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }

    pub fn is_formula(&self, cell: usize) -> bool {
        matches!(self.program.contents[cell], Content::Formula(_)) || self.strange[cell].is_some()
    }

    /// Calls `see` with every cell that a formula reads.
    pub fn each_source(&self, cell: usize, see: &mut dyn FnMut(usize)) {
        for op in &self.reads[cell] {
            if let Op::Area(area, _) = op {
                self.program.cells.each(area, &mut |source| {
                    see(source);
                    true
                });
            }
        }
    }

    /// Calls `see` with the sheet of every area that a formula reads.
    pub fn each_sheet(&self, cell: usize, see: &mut dyn FnMut(u16)) {
        for op in &self.reads[cell] {
            if let Op::Area(area, _) = op {
                see(area.sheet);
            }
        }
    }

    /// Sets the strange cells aside until everything else gives the values of the file.
    fn settle(&mut self) {
        loop {
            if let Err(stuck) = self.program.sort(&[], u32::MAX) {
                let cell = self.find(stuck.at).unwrap_or_default();
                self.set_aside(cell, stuck.reason, Text::new());
                continue;
            }
            let values = self.program.run(Number::ZERO, limits::WORK).values;
            // What depends on a wrong cell is wrong too, but it is not at fault. If it is right all
            // the same, only the result written in the wrong cell was changed.
            let mut touched = vec![false; self.len()];
            let mut wrong = Vec::new();
            let mut rest_is_right = true;
            for cell in self.program.order.iter().map(|cell| *cell as usize) {
                let mut found = false;
                self.each_source(cell, &mut |source| found |= touched[source]);
                let is_right = values[cell].matches_stored(&self.stored[cell]);
                touched[cell] = found || !is_right;
                match found {
                    true => rest_is_right &= is_right,
                    false if !is_right => wrong.push(cell),
                    false => {}
                }
            }
            if wrong.is_empty() {
                return;
            }
            for cell in wrong {
                let (reason, expected) = match &values[cell] {
                    Value::Error(Error::Unsupported) => (Reason::UnsupportedFormula, Text::new()),
                    value if self.stored[cell].is_empty() => (Reason::NeverCalculated, value.display()),
                    value => (Reason::ValueForged, value.display()),
                };
                let formula = self.program.contents[cell].clone();
                self.set_aside(cell, reason, expected);
                if rest_is_right {
                    self.program.contents[cell] = formula;
                }
            }
            if rest_is_right {
                return;
            }
        }
    }

    fn set_aside(&mut self, cell: usize, reason: Reason, expected: Text) {
        let stored = &self.stored[cell];
        // Of a formula and a result that disagree, nobody knows which one is right.
        let sure = reason != Reason::ValueForged;
        self.strange[cell] = Some(Strange { reason, found: stored.display(), expected, sure });
        self.program.contents[cell] = Content::Value(stored.clone());
    }

    /// The cells whose value follows from one of `from`.
    pub fn moving(&self, from: &[usize]) -> Vec<bool> {
        let mut moves = vec![false; self.len()];
        from.iter().for_each(|cell| moves[*cell] = true);
        // One pass is enough when the order is known. Strange cells have none.
        loop {
            let mut changed = false;
            let ordered = self.program.order.iter().map(|cell| *cell as usize);
            let strange = (0..self.len()).filter(|cell| self.strange[*cell].is_some());
            for cell in strange.chain(ordered) {
                if !moves[cell] {
                    self.each_source(cell, &mut |source| moves[cell] |= moves[source]);
                    changed |= moves[cell];
                }
            }
            if !changed {
                return moves;
            }
        }
    }

    /// The cells that `roots` are made of. Nothing is looked for behind those of `ends`.
    pub fn needed(&self, roots: &[usize], ends: &dyn Fn(usize) -> bool) -> Vec<bool> {
        let mut needed = vec![false; self.len()];
        let mut waiting = roots.to_vec();
        while let Some(cell) = waiting.pop() {
            if core::mem::replace(&mut needed[cell], true) || ends(cell) {
                continue;
            }
            self.each_source(cell, &mut |source| waiting.push(source));
        }
        needed
    }

    /// Every value of the workbook, once some cells are replaced.
    pub fn values(&self, inputs: &[Input]) -> Vec<Value> {
        let mut program = self.program.clone();
        for (at, value) in inputs {
            if let Some(cell) = self.find(*at) {
                program.contents[cell] = Content::Value(value.clone());
            }
        }
        program.run(Number::ZERO, limits::WORK).values
    }
}

struct Prepared {
    at: Position,
    content: Content,
    stored: Value,
    strange: Option<Strange>,
    reads: Vec<Op>,
}

fn prepare(names: &Names, at: Position, formula: Option<&[u8]>, stored: &Value, known: Option<Reason>) -> Prepared {
    let value = || Content::Value(stored.clone());
    let (content, strange, reads) = match formula {
        None => {
            let strange =
                known.map(|reason| Strange { reason, found: stored.display(), expected: Text::new(), sure: true });
            (value(), strange, Vec::new())
        }
        Some(formula) => match compile(formula, names, at.sheet) {
            Ok(ops) if known.is_none() => {
                let reads = ops.iter().filter(|op| matches!(op, Op::Area(..))).cloned().collect();
                (Content::Formula(ops), None, reads)
            }
            result => {
                // The contract stops on what it reads before it looks at the formula.
                let whole = known.map(|reason| Problem { reason, found: formula.to_vec() });
                let unclear = Problem { reason: Reason::UnsupportedFormula, found: formula.to_vec() };
                let Problem { reason, found } = whole.or(result.err()).unwrap_or(unclear);
                let (reads, sure) = references(formula, names, at.sheet);
                (value(), Some(Strange { reason, found, expected: Text::new(), sure }), reads)
            }
        },
    };
    Prepared { at, content, stored: stored.clone(), strange, reads }
}

/// The cells named by a formula that the engine does not understand, and whether that is
/// surely all of them.
fn references(formula: &[u8], names: &Names, sheet: u16) -> (Vec<Op>, bool) {
    let mut reader = Tokens::new(formula);
    let mut tokens = Vec::new();
    let mut sure = loop {
        match reader.token() {
            Some(Token::End) => break true,
            Some(token) => tokens.push(token),
            None => break false,
        }
    };
    let mut found = Vec::new();
    let mut next = 0;
    while next < tokens.len() {
        let mut on = Some(sheet);
        if let Token::Sheet(name) = &tokens[next] {
            on = names.sheet(name);
            sure &= on.is_some();
            next += 1;
        }
        let range = (tokens.get(next + 1), tokens.get(next + 2));
        next += 1;
        match tokens.get(next - 1) {
            Some(Token::Corner(first)) => {
                let last = match range {
                    (Some(Token::Symbol(b':')), Some(Token::Corner(last))) => {
                        next += 2;
                        last
                    }
                    (Some(Token::Symbol(b':')), _) => {
                        sure = false;
                        first
                    }
                    _ => first,
                };
                found.extend(on.map(|sheet| Op::Area(area(sheet, first, last), Reading::Grid)));
            }
            // A name, or `TRUE`.
            Some(Token::Word(word)) => match compile(word, names, sheet) {
                Ok(ops) => found.extend(ops.into_iter().filter(|op| matches!(op, Op::Area(..)))),
                Err(_) => sure = false,
            },
            // Which cell they read is only known once they are calculated.
            Some(Token::Function(name)) => {
                sure &= !name.eq_ignore_ascii_case(b"INDIRECT") && !name.eq_ignore_ascii_case(b"OFFSET");
            }
            _ => {}
        }
    }
    (found, sure)
}

/// `B:B` has no rows: it means all of them.
fn area(sheet: u16, first: &Corner, last: &Corner) -> Area {
    let index = |line: Option<Line>, other: u32| line.map_or(other, |line| line.index);
    let (rows, columns) = (
        [index(first.row, 1), index(last.row, limits::ROWS)],
        [index(first.column, 1), index(last.column, limits::COLUMNS)],
    );
    Area {
        sheet,
        first_row: rows[0].min(rows[1]),
        last_row: rows[0].max(rows[1]),
        first_column: columns[0].min(columns[1]),
        last_column: columns[0].max(columns[1]),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn finds_what_an_unknown_formula_reads() {
        let mut names = Names::default();
        names.sheets = vec![b"One".to_vec(), b"Two".to_vec()];
        names.define(b"rate", None, b"Two!$B$2");
        let read = |formula: &str| {
            let (areas, sure) = references(formula.as_bytes(), &names, 0);
            let areas: Vec<_> = areas
                .iter()
                .map(|op| match op {
                    Op::Area(area, _) => {
                        (area.sheet, area.first_row, area.first_column, area.last_row, area.last_column)
                    }
                    _ => unreachable!(),
                })
                .collect();
            (areas, sure)
        };
        assert_eq!(read("XLOOKUP(A1,Two!B2:C9,rate)"), (vec![(0, 1, 1, 1, 1), (1, 2, 2, 9, 3), (1, 2, 2, 2, 2)], true));
        assert_eq!(read("FOO(B:B)"), (vec![(0, 1, 2, limits::ROWS, 2)], true));
        assert!(!read("OFFSET(A1,1,0)").1);
        assert!(!read("[1]Sheet!A1+B2").1);
        assert!(!read("Table[Amount]").1);
        assert!(!read("Missing!A1").1);
        assert_eq!(read("TODAY()-A1"), (vec![(0, 1, 1, 1, 1)], true));
    }
}
