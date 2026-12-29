//! A set of cells ready to be calculated: where they are, what they do, and in which order.
//!
//! The order is found once, when a file is read. After that a calculation is one pass over
//! a list, with no recursion: a chain of a thousand cells cannot exhaust the stack.

use crate::formula::{Area, Machine, Op};
use crate::limits;
use crate::number::Number;
use crate::refusal::{Position, Reason};
use crate::value::{Error, Value};
use alloc::{vec, vec::Vec};

/// The cells that hold something, in reading order.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Cells {
    positions: Vec<Position>,
    /// The first cell of each row, as (sheet, row, index).
    rows: Vec<(u16, u32, u32)>,
}

impl Cells {
    /// `positions` must be strictly increasing.
    pub fn new(positions: Vec<Position>) -> Self {
        let mut rows: Vec<(u16, u32, u32)> = Vec::with_capacity(positions.len() / 2 + 1);
        for (i, at) in positions.iter().enumerate() {
            if rows.last().is_none_or(|last| (last.0, last.1) != (at.sheet, at.row)) {
                rows.push((at.sheet, at.row, i as u32));
            }
        }
        Cells { positions, rows }
    }

    pub fn len(&self) -> usize {
        self.positions.len()
    }

    pub fn is_empty(&self) -> bool {
        self.positions.is_empty()
    }

    pub fn position(&self, index: usize) -> Position {
        self.positions[index]
    }

    /// The first of `rows` at or after a given row.
    fn row_from(&self, sheet: u16, row: u32) -> usize {
        self.rows.partition_point(|line| (line.0, line.1) < (sheet, row))
    }

    fn row_range(&self, line: usize) -> (usize, usize) {
        let end = self.rows.get(line + 1).map_or(self.positions.len(), |next| next.2 as usize);
        (self.rows[line].2 as usize, end)
    }

    pub fn find(&self, sheet: u16, row: u32, column: u32) -> Option<usize> {
        let line = self.row_from(sheet, row);
        if self.rows.get(line).is_none_or(|found| (found.0, found.1) != (sheet, row)) {
            return None;
        }
        let (start, end) = self.row_range(line);
        self.positions[start..end].binary_search_by_key(&column, |at| at.column).ok().map(|i| start + i)
    }

    /// Calls `see` with the index of each cell of an area, until it returns `false`.
    pub fn each(&self, area: &Area, see: &mut dyn FnMut(usize) -> bool) {
        let mut line = self.row_from(area.sheet, area.first_row);
        while let Some((sheet, row, _)) = self.rows.get(line) {
            if *sheet != area.sheet || *row > area.last_row {
                return;
            }
            let (start, end) = self.row_range(line);
            let skipped = self.positions[start..end].partition_point(|at| at.column < area.first_column);
            for i in start + skipped..end {
                if self.positions[i].column > area.last_column {
                    break;
                }
                if !see(i) {
                    return;
                }
            }
            line += 1;
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Content {
    Value(Value),
    Formula(Vec<Op>),
    /// The cell that receives the real total.
    Total,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Program {
    pub cells: Cells,
    pub contents: Vec<Content>,
    /// The formulas, each one after those it needs.
    pub order: Vec<u32>,
}

/// A calculation that cannot be trusted, and the cell where it stopped.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Stuck {
    pub reason: Reason,
    pub at: Position,
}

pub struct Run {
    /// One value per cell.
    pub values: Vec<Value>,
    pub work: u32,
}

impl Program {
    pub fn new(cells: Cells, contents: Vec<Content>) -> Result<Self, Stuck> {
        let mut program = Program { cells, contents, order: Vec::new() };
        program.order = program.sort()?;
        Ok(program)
    }

    /// Calls `see` with every cell that a cell reads directly.
    pub fn each_source(&self, index: usize, see: &mut dyn FnMut(usize)) {
        if let Content::Formula(ops) = &self.contents[index] {
            for op in ops {
                if let Op::Area(area, _) = op {
                    self.cells.each(area, &mut |source| {
                        see(source);
                        true
                    });
                }
            }
        }
    }

    fn is_formula(&self, index: usize) -> bool {
        matches!(self.contents[index], Content::Formula(_))
    }

    /// Walks the formulas depth first, with an explicit stack.
    fn sort(&self) -> Result<Vec<u32>, Stuck> {
        #[derive(Clone, Copy, PartialEq)]
        enum State {
            New,
            Open,
            Done,
        }
        struct Frame {
            cell: usize,
            sources: Vec<u32>,
        }
        let mut states = vec![State::New; self.cells.len()];
        let mut order = Vec::new();
        let mut stack: Vec<Frame> = Vec::new();
        let mut links = 0u32;
        let mut open = |cell: usize, states: &mut Vec<State>| {
            states[cell] = State::Open;
            let mut sources = Vec::new();
            self.each_source(cell, &mut |source| {
                links = links.saturating_add(1);
                if self.is_formula(source) && links <= limits::WORK {
                    sources.push(source as u32);
                }
            });
            if links > limits::WORK {
                return Err(Stuck { reason: Reason::TooMuchWork, at: self.cells.position(cell) });
            }
            Ok(Frame { cell, sources })
        };
        for start in 0..self.cells.len() {
            if states[start] != State::New || !self.is_formula(start) {
                continue;
            }
            stack.push(open(start, &mut states)?);
            while let Some(frame) = stack.last_mut() {
                let Some(source) = frame.sources.pop() else {
                    states[frame.cell] = State::Done;
                    order.push(frame.cell as u32);
                    stack.pop();
                    continue;
                };
                match states[source as usize] {
                    State::Done => {}
                    State::Open => {
                        return Err(Stuck { reason: Reason::CircularFormula, at: self.cells.position(source as usize) })
                    }
                    State::New => {
                        let next = open(source as usize, &mut states)?;
                        stack.push(next);
                    }
                }
            }
        }
        Ok(order)
    }

    /// Calculates every formula. `budget` is the number of units of work left.
    pub fn run(&self, total: Number, budget: u32) -> Result<Run, Stuck> {
        let mut values: Vec<Value> = self
            .contents
            .iter()
            .map(|content| match content {
                Content::Value(value) => value.clone(),
                Content::Formula(_) => Value::Empty,
                Content::Total => Value::Number(total),
            })
            .collect();
        let mut work = 0u32;
        for index in &self.order {
            let index = *index as usize;
            let Content::Formula(ops) = &self.contents[index] else { continue };
            let machine = Machine::new(&self.cells, &values);
            let value = machine.run(ops);
            work = work.saturating_add(machine.work());
            let stop = |reason| Err(Stuck { reason, at: self.cells.position(index) });
            if work > budget {
                return stop(Reason::TooMuchWork);
            }
            if value == Value::Error(Error::Unsupported) {
                return stop(Reason::UnsupportedFormula);
            }
            values[index] = value;
        }
        Ok(Run { values, work })
    }

    /// Keeps only the cells that the `roots` depend on. Returns the new index of each root.
    pub fn prune(&self, roots: &[usize]) -> (Program, Vec<usize>) {
        const UNUSED: u32 = u32::MAX;
        let mut index = vec![UNUSED; self.cells.len()];
        let mut waiting: Vec<usize> = roots.to_vec();
        for root in roots {
            index[*root] = 0;
        }
        while let Some(cell) = waiting.pop() {
            self.each_source(cell, &mut |source| {
                if index[source] == UNUSED {
                    index[source] = 0;
                    waiting.push(source);
                }
            });
        }
        let (mut positions, mut contents) = (Vec::new(), Vec::new());
        for (old, slot) in index.iter_mut().enumerate() {
            if *slot != UNUSED {
                *slot = positions.len() as u32;
                positions.push(self.cells.position(old));
                contents.push(self.contents[old].clone());
            }
        }
        let order = self.order.iter().map(|old| index[*old as usize]).filter(|new| *new != UNUSED).collect();
        let program = Program { cells: Cells::new(positions), contents, order };
        (program, roots.iter().map(|root| index[*root] as usize).collect())
    }
}
