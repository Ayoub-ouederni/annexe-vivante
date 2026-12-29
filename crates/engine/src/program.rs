//! A set of cells ready to be calculated: where they are, what they do, and in which order.
//!
//! The order is found once, when a file is read. After that a calculation is one pass over
//! a list, with no recursion: a chain of a thousand cells cannot exhaust the stack.

use crate::formula::{Area, Machine, Op};
use crate::limits::{self, price};
use crate::number::Number;
use crate::refusal::{Position, Reason};
use crate::value::{Error, Value};
use alloc::{vec, vec::Vec};

/// The cells that hold something, in reading order.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Cells {
    positions: Vec<Position>,
    /// The first cell of each row, as (sheet and row, index).
    rows: Vec<(u64, u32)>,
}

/// Sheet and row in one number, in reading order.
fn row_key(sheet: u16, row: u32) -> u64 {
    (sheet as u64) << 32 | row as u64
}

impl Cells {
    /// `positions` must be strictly increasing.
    pub fn new(positions: Vec<Position>) -> Self {
        let mut rows: Vec<(u64, u32)> = Vec::with_capacity(positions.len() / 2 + 1);
        for (i, at) in positions.iter().enumerate() {
            let key = row_key(at.sheet, at.row);
            if rows.last().is_none_or(|last| last.0 != key) {
                rows.push((key, i as u32));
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

    /// The index of the first cell at or after a place.
    #[inline(never)]
    fn first_from(&self, sheet: u16, row: u32, column: u32) -> usize {
        let key = row_key(sheet, row);
        let line = self.rows.partition_point(|line| line.0 < key);
        let start = |line: usize| self.rows.get(line).map_or(self.positions.len(), |line| line.1 as usize);
        match self.rows.get(line) {
            Some(found) if found.0 == key => {
                let row = self.positions.get(start(line)..start(line + 1)).unwrap_or_default();
                start(line) + row.partition_point(|at| at.column < column)
            }
            _ => start(line),
        }
    }

    #[inline(never)]
    pub fn find(&self, sheet: u16, row: u32, column: u32) -> Option<usize> {
        let index = self.first_from(sheet, row, column);
        (self.positions.get(index)? == &Position { sheet, row, column }).then_some(index)
    }

    /// Calls `see` with the index of each cell of an area, until it returns `false`.
    #[inline(never)]
    pub fn each(&self, area: &Area, see: &mut dyn FnMut(usize) -> bool) {
        let mut next = self.first_from(area.sheet, area.first_row, area.first_column);
        while let Some(index) = self.next_in(area, next) {
            if !see(index) {
                return;
            }
            next = index + 1;
        }
    }

    /// The first cell of an area from an index on.
    #[inline(never)]
    fn next_in(&self, area: &Area, mut from: usize) -> Option<usize> {
        const STEPS: usize = 16;
        let last = row_key(area.sheet, area.last_row);
        loop {
            for (skipped, at) in self.positions.get(from..)?.iter().take(STEPS).enumerate() {
                if row_key(at.sheet, at.row) > last {
                    return None;
                }
                if at.column >= area.first_column && at.column <= area.last_column {
                    return Some(from + skipped);
                }
            }
            // In a wide table, jumping costs less than walking.
            let at = self.positions.get(from + STEPS)?;
            if row_key(at.sheet, at.row) > last {
                return None;
            }
            from = self.first_from(area.sheet, at.row + (at.column > area.last_column) as u32, area.first_column);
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

fn formula_of((index, content): (u32, &Content)) -> Option<(u32, &Vec<Op>)> {
    match content {
        Content::Formula(ops) => Some((index, ops)),
        _ => None,
    }
}

/// Calls `see` with every one of `cells` that a formula names. It returns `false` to skip the
/// rest of an area.
#[inline(never)]
fn each_source(cells: &Cells, formula: &[Op], see: &mut dyn FnMut(usize) -> bool) {
    for op in formula {
        if let Op::Area(area, _) = op {
            cells.each(area, see);
        }
    }
}

#[derive(Clone, Copy, PartialEq)]
enum State {
    New,
    Open,
    Done,
}

enum Step {
    Open(u32),
    /// Everything this formula reads was dealt with.
    Close(u32),
}

/// The search for an order of calculation. Cells are numbered among the formulas.
struct Walk<'a> {
    cells: &'a Cells,
    formulas: &'a [&'a Vec<Op>],
    states: Vec<State>,
    waiting: Vec<Step>,
    /// The work of following the links between cells, and the most it may take.
    links: u32,
    budget: u32,
}

impl Walk<'_> {
    #[inline(never)]
    fn open(&mut self, cell: usize) -> Result<(), Stuck> {
        let stuck = |reason| Err(Stuck { reason, at: self.cells.position(cell) });
        match self.states[cell] {
            State::Done => return Ok(()),
            State::Open => return stuck(Reason::CircularFormula),
            State::New => self.states[cell] = State::Open,
        }
        self.waiting.push(Step::Close(cell as u32));
        let (states, waiting, links, budget) = (&self.states, &mut self.waiting, &mut self.links, self.budget);
        each_source(self.cells, self.formulas[cell], &mut |source| {
            *links = links.saturating_add(price::ORDER);
            if states[source] != State::Done && *links <= budget {
                waiting.push(Step::Open(source as u32));
            }
            *links <= budget
        });
        if self.links > budget {
            return stuck(Reason::TooMuchWork);
        }
        Ok(())
    }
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
    /// The first cell without an answer, if there is one. It holds `Error::Unsupported`, and
    /// so does every cell that reads it. The others are right.
    pub stuck: Option<Stuck>,
}

impl Program {
    pub fn new(cells: Cells, contents: Vec<Content>) -> Result<Self, Stuck> {
        let mut program = Program { cells, contents, order: Vec::new() };
        program.sort(&[], limits::WORK)?;
        Ok(program)
    }

    /// Finds an order of calculation: walks the formulas depth first, with its own stack.
    /// What the cells of `first` need comes before the rest, in the order of `first`.
    /// `budget` is the work allowed. Gives back the work it took.
    pub fn sort(&mut self, first: &[usize], budget: u32) -> Result<u32, Stuck> {
        // Only formulas matter here. With a list of their own, adding up 400 typed amounts
        // costs nothing at this stage.
        let (indexes, formulas): (Vec<u32>, Vec<&Vec<Op>>) = (0..).zip(&self.contents).filter_map(formula_of).unzip();
        let cells = Cells::new(indexes.iter().map(|i| self.cells.position(*i as usize)).collect());
        let mut walk = Walk {
            cells: &cells,
            formulas: &formulas,
            states: vec![State::New; formulas.len()],
            waiting: Vec::new(),
            links: 0,
            budget,
        };
        let mut order = Vec::with_capacity(formulas.len());
        let first = first.iter().filter_map(|cell| indexes.binary_search(&(*cell as u32)).ok());
        for start in first.chain(0..formulas.len()) {
            walk.waiting.push(Step::Open(start as u32));
            while let Some(step) = walk.waiting.pop() {
                match step {
                    Step::Open(cell) => walk.open(cell as usize)?,
                    Step::Close(cell) => {
                        walk.states[cell as usize] = State::Done;
                        order.push(indexes[cell as usize]);
                    }
                }
            }
        }
        self.order = order;
        Ok(walk.links)
    }

    /// Calculates every formula. `budget` is the number of units of work left: once it is
    /// spent, the cells that come next have no answer.
    pub fn run(&self, total: Number, budget: u32) -> Run {
        let mut values: Vec<Value> = self
            .contents
            .iter()
            .map(|content| match content {
                Content::Value(value) => value.clone(),
                Content::Formula(_) => Value::Empty,
                Content::Total => Value::Number(total),
            })
            .collect();
        let (mut work, mut stuck) = (0, None);
        for index in &self.order {
            let index = *index as usize;
            let Content::Formula(ops) = &self.contents[index] else { continue };
            let machine = Machine::new(&self.cells, &values, budget - work);
            let value = machine.run(ops);
            let is_over = machine.work() > budget - work;
            work = if is_over { budget } else { work + machine.work() };
            if stuck.is_none() && value == Value::Error(Error::Unsupported) {
                let reason = if is_over { Reason::TooMuchWork } else { Reason::UnsupportedFormula };
                stuck = Some(Stuck { reason, at: self.cells.position(index) });
            }
            values[index] = value;
        }
        Run { values, work, stuck }
    }

    /// Replaces every formula that does not depend on the total by its result.
    ///
    /// A list of 400 expenses behind one amount to pay back is added up once, when the file
    /// is read, and never again. `budget` is the work allowed. Gives back the work it took.
    pub fn fold(&mut self, values: Vec<Value>, budget: u32) -> Result<u32, Stuck> {
        let mut links = 0u32;
        let mut varies: Vec<bool> = self.contents.iter().map(|content| matches!(content, Content::Total)).collect();
        for index in core::mem::take(&mut self.order) {
            let i = index as usize;
            let mut found = false;
            let Content::Formula(ops) = &self.contents[i] else { continue };
            each_source(&self.cells, ops, &mut |source| {
                links = links.saturating_add(price::LINK);
                found |= varies[source];
                links <= budget
            });
            if links > budget {
                return Err(Stuck { reason: Reason::TooMuchWork, at: self.cells.position(i) });
            }
            if found {
                varies[i] = true;
                self.order.push(index);
            } else {
                self.contents[i] = Content::Value(values[i].clone());
            }
        }
        Ok(links)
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
            let Content::Formula(ops) = &self.contents[cell] else { continue };
            each_source(&self.cells, ops, &mut |source| {
                if index[source] == UNUSED {
                    index[source] = 0;
                    waiting.push(source);
                }
                true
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
