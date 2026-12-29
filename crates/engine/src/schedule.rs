//! Finds the total and the payees in a workbook, and turns the file into a payment plan.

use crate::address::{self, Address};
use crate::codec::{Decoder, Writer};
use crate::fingerprint::{fingerprints, Hash, Hasher};
use crate::formula::{compile, Op};
use crate::limits;
use crate::number::Number;
use crate::program::{Cells, Content, Program, Stuck};
use crate::refusal::{Position, Reason, Refusal, Text};
use crate::value::Value;
use crate::workbook::{SourceCell, Workbook};
use alloc::vec::Vec;

/// Decimals of a Stellar asset.
pub const DECIMALS: u32 = 7;
/// Rounding to the cent on several lines may add up to a little more than the total:
/// one cent per payee is forgiven, and the contract never pays money it does not have.
const CENT: i128 = 100_000;
const PLAN_VERSION: u8 = 1;

const TOTAL_LABEL: &[u8] = b"total received to date";
const PAYEE_HEADER: &[u8] = b"payee";
const DUE_HEADER: &[u8] = b"due to date";
const ADDRESS_HEADER: &[u8] = b"stellar address";

/// One row of the payee table.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Line {
    pub name: Text,
    pub address: Address,
    /// Index of the due amount in the program.
    pub due: usize,
}

/// A checked schedule: all that is needed to pay, without the file.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Plan {
    pub program: Program,
    pub lines: Vec<Line>,
}

/// Everything learned from a file that passed all the checks.
#[derive(Clone, Debug)]
pub struct Schedule {
    pub workbook: Workbook,
    pub plan: Plan,
    pub total_at: Position,
    pub total_in_file: Number,
    /// Where each line of the plan has its due amount and its address.
    pub due_at: Vec<Position>,
    pub address_at: Vec<Position>,
    /// How many formulas were recomputed and compared.
    pub formulas: u32,
}

/// Someone who gets paid, whatever the number of lines in their name.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Party {
    pub address: Address,
    pub fingerprint: Hash,
}

/// Where things are on the sheets.
struct Layout {
    total_at: Position,
    total: Number,
    lines: Vec<Row>,
}

struct Row {
    name: Text,
    address: Address,
    address_at: Position,
    due: usize,
}

impl Schedule {
    /// Reads a file and applies every check described in docs/FORMAT.md.
    pub fn read(file: &[u8]) -> Result<Self, Refusal> {
        Self::check(Workbook::read(file)?)
    }

    pub fn check(workbook: Workbook) -> Result<Self, Refusal> {
        let Verified { program: mut with_total, values, work } = verify(&workbook, limits::WORK)?;
        let layout = find_layout(&workbook)?;
        if let Some(i) = with_total.cells.find(layout.total_at.sheet, layout.total_at.row, layout.total_at.column) {
            with_total.contents[i] = Content::Total;
        }
        with_total.fold(values);
        let roots: Vec<usize> = layout.lines.iter().map(|row| row.due).collect();
        let due_at: Vec<Position> = roots.iter().map(|i| with_total.cells.position(*i)).collect();
        let address_at = layout.lines.iter().map(|row| row.address_at).collect();
        let (program, dues) = with_total.prune(&roots);
        let lines =
            layout.lines.into_iter().zip(dues).map(|(row, due)| Line { name: row.name, address: row.address, due });
        let plan = Plan { program, lines: lines.collect() };
        try_totals(&workbook, &plan, &due_at, layout.total, limits::WORK - work)?;
        let formulas = workbook.cells.iter().filter(|cell| cell.formula.is_some()).count() as u32;
        Ok(Schedule {
            workbook,
            plan,
            total_at: layout.total_at,
            total_in_file: layout.total,
            due_at,
            address_at,
            formulas,
        })
    }

    /// Tries one more total, in units of the asset: the contract asks for the money it has
    /// already received.
    pub fn try_total(&self, units: i128) -> Result<(), Refusal> {
        let total = Number::from_units(units, DECIMALS).ok_or(Reason::NumberOutOfRange)?;
        try_total(&self.workbook, &self.plan, &self.due_at, total, limits::WORK).map(drop)
    }
}

/// A workbook whose results are all right.
pub struct Verified {
    pub program: Program,
    /// One result per cell.
    pub values: Vec<Value>,
    /// The work it took, reading included.
    pub work: u32,
}

/// Computes the whole workbook and compares every result with the one stored in the file.
/// `most` is the work allowed, reading included.
pub fn verify(workbook: &Workbook, most: u32) -> Result<Verified, Refusal> {
    let budget = most.checked_sub(workbook.work).ok_or(Reason::TooMuchWork)?;
    let mut contents = Vec::with_capacity(workbook.cells.len());
    for cell in &workbook.cells {
        contents.push(prepare(workbook, cell)?);
    }
    let cells = Cells::new(workbook.cells.iter().map(|cell| cell.at).collect());
    let stuck = |stuck: Stuck| refuse_formula(workbook, stuck);
    let program = Program::new(cells, contents).map_err(stuck)?;
    let is_calculated = |i: &u32| workbook.cells.get(*i as usize).is_some_and(|cell| !cell.stored.is_empty());
    if !program.order.is_empty() && !program.order.iter().any(is_calculated) {
        return Err(Reason::NeverCalculated.into());
    }
    let run = program.run(Number::ZERO, budget).map_err(stuck)?;
    for (cell, value) in workbook.cells.iter().zip(&run.values) {
        if cell.formula.is_some() {
            compare(workbook, cell, value)?;
        }
    }
    Ok(Verified { program, values: run.values, work: workbook.work + run.work })
}

#[inline(never)]
fn prepare(workbook: &Workbook, cell: &SourceCell) -> Result<Content, Refusal> {
    let Some(formula) = &cell.formula else { return Ok(Content::Value(cell.stored.clone())) };
    match compile(formula, &workbook.names, cell.at.sheet) {
        Ok(ops) => Ok(Content::Formula(ops)),
        Err(problem) => Err(workbook.refuse(problem.reason, cell.at).found(&problem.found)),
    }
}

/// Whether a stored result is the one we computed.
#[inline(never)]
fn compare(workbook: &Workbook, cell: &SourceCell, value: &Value) -> Result<(), Refusal> {
    if value.matches_stored(&cell.stored) {
        return Ok(());
    }
    let reason = if cell.stored.is_empty() { Reason::NeverCalculated } else { Reason::ValueForged };
    Err(workbook.refuse(reason, cell.at).found(&cell.stored.display()).expected(&value.display()))
}

fn refuse_formula(workbook: &Workbook, stuck: Stuck) -> Refusal {
    let refusal = workbook.refuse(stuck.reason, stuck.at);
    let cell = workbook.cells.iter().find(|cell| cell.at == stuck.at);
    match cell.and_then(|cell| cell.formula.as_ref()) {
        Some(formula) => refusal.found(formula),
        None => refusal,
    }
}

/// The text of a typed cell, trimmed and in lower case.
fn label(value: &Value) -> Option<Text> {
    match value {
        Value::Text(text) => Some(text.trim_ascii().to_ascii_lowercase()),
        _ => None,
    }
}

fn find_layout(workbook: &Workbook) -> Result<Layout, Refusal> {
    let cells = &workbook.cells;
    let mut total_label = None;
    // Position of each header, for the row being read.
    let mut headers: Vec<(Position, usize)> = Vec::new();
    let mut table: Option<[Position; 3]> = None;
    for cell in cells.iter().filter(|cell| cell.formula.is_none()) {
        let Some(text) = label(&cell.stored) else { continue };
        if text == TOTAL_LABEL && total_label.replace(cell.at).is_some() {
            return Err(workbook.refuse(Reason::TotalTwice, cell.at));
        }
        let Some(kind) = [PAYEE_HEADER, DUE_HEADER, ADDRESS_HEADER].iter().position(|name| *name == text) else {
            continue;
        };
        headers.retain(|(at, _)| (at.sheet, at.row) == (cell.at.sheet, cell.at.row));
        headers.push((cell.at, kind));
        if headers.len() > 3 {
            return Err(workbook.refuse(Reason::TableTwice, cell.at));
        }
        let found = |kind| headers.iter().find(|header| header.1 == kind).map(|header| header.0);
        if let (Some(payee), Some(due), Some(address)) = (found(0), found(1), found(2)) {
            if table.is_some() {
                return Err(workbook.refuse(Reason::TableTwice, cell.at));
            }
            table = Some([payee, due, address]);
        }
    }
    let total_label = total_label.ok_or(Reason::TotalMissing)?;
    let [payee, due, address] = table.ok_or(Reason::TableMissing)?;
    let find = |sheet, row, column| cells.binary_search_by_key(&Position { sheet, row, column }, |cell| cell.at).ok();
    let total_at = Position { column: total_label.column + 1, ..total_label };
    let total = match find(total_at.sheet, total_at.row, total_at.column).map(|i| &cells[i]) {
        Some(cell) if cell.formula.is_none() => match cell.stored {
            Value::Number(number) if !number.is_negative() => number,
            _ => return Err(workbook.refuse(Reason::TotalNotTyped, total_at).found(&cell.stored.display())),
        },
        Some(cell) => {
            let formula = cell.formula.as_deref().unwrap_or_default();
            return Err(workbook.refuse(Reason::TotalNotTyped, total_at).found(formula));
        }
        None => return Err(workbook.refuse(Reason::TotalNotTyped, total_at)),
    };
    let mut lines = Vec::new();
    for row in payee.row + 1..=limits::ROWS {
        let at = |column| Position { sheet: payee.sheet, row, column };
        let cell = |column| find(payee.sheet, row, column).map(|i| (i, &cells[i]));
        let shown = |column| cell(column).map(|(_, cell)| cell.stored.display()).unwrap_or_default();
        let name = shown(payee.column).trim_ascii().to_vec();
        let written_address = shown(address.column);
        if name.is_empty() && written_address.trim_ascii().is_empty() {
            break;
        }
        if name.is_empty() {
            return Err(workbook.refuse(Reason::PayeeUnnamed, at(payee.column)));
        }
        // A formula could send the money elsewhere once the total is high enough.
        let typed = cell(address.column).is_some_and(|(_, cell)| cell.formula.is_none());
        let parsed = address::parse(&written_address).filter(|_| typed).ok_or_else(|| {
            workbook
                .refuse(Reason::BadAddress, at(address.column))
                .found(&written_address)
                .expected(b"a typed G... or C... address")
        })?;
        let (due, _) = cell(due.column).ok_or_else(|| workbook.refuse(Reason::DueNotANumber, at(due.column)))?;
        if lines.len() == limits::PAYEES {
            return Err(workbook.refuse(Reason::TooManyPayees, at(payee.column)));
        }
        lines.push(Row { name, address: parsed, address_at: at(address.column), due });
    }
    if lines.is_empty() {
        return Err(workbook.refuse(Reason::NoPayees, payee));
    }
    Ok(Layout { total_at, total, lines })
}

/// Computes the plan for several totals and checks that each answer makes sense.
///
/// The interesting totals are the ones where the rules change, and those are written in the
/// sheet itself: "until 14,400 is paid back". So the amounts found in the cells and in the
/// formulas are tried, along with round numbers from 1 to 100 million.
fn try_totals(
    workbook: &Workbook,
    plan: &Plan,
    due_at: &[Position],
    in_file: Number,
    mut budget: u32,
) -> Result<(), Refusal> {
    const MOST: usize = 14;
    let mut totals: Vec<Number> = Vec::with_capacity(MOST);
    totals.push(in_file);
    totals.extend([1, 100, 10_000, 1_000_000, 100_000_000].map(Number::from_int));
    let contents = &plan.program.contents;
    let in_cells = contents.iter().filter_map(|content| match content {
        Content::Value(Value::Number(number)) => Some(*number),
        _ => None,
    });
    let in_formulas = contents.iter().filter_map(|content| match content {
        Content::Formula(ops) => Some(ops.iter().filter_map(|op| match op {
            Op::Number(number) => Some(*number),
            _ => None,
        })),
        _ => None,
    });
    for number in in_cells.chain(in_formulas.flatten()) {
        let double = number.mul(Number::TWO);
        if Number::ONE.less_than(number) && double.less_than(Number::from_int(1_000_000_000)) {
            for total in [number, double] {
                if totals.len() < MOST && !totals.contains(&total) {
                    totals.push(total);
                }
            }
        }
    }
    for total in totals {
        budget -= try_total(workbook, plan, due_at, total, budget)?;
    }
    Ok(())
}

/// Computes the plan for one total. Gives back the work it took.
fn try_total(
    workbook: &Workbook,
    plan: &Plan,
    due_at: &[Position],
    total: Number,
    budget: u32,
) -> Result<u32, Refusal> {
    let run =
        plan.program.run(total, budget.min(limits::WORK_PER_TOTAL)).map_err(|stuck| refuse_formula(workbook, stuck))?;
    plan.read_dues(&run.values, total).map_err(|problem| problem.locate(workbook, due_at, total))?;
    Ok(run.work)
}

/// Why a plan has no usable answer for some total.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum DueProblem {
    /// The line does not give a number: the value it gives instead.
    NotANumber(usize, Text),
    Negative(usize, Text),
    /// The lines add up to more than the total. In units.
    TooMuch(Text),
    /// The calculation itself is stuck.
    Stuck(Reason),
}

impl DueProblem {
    pub fn reason(&self) -> Reason {
        match self {
            DueProblem::NotANumber(..) => Reason::DueNotANumber,
            DueProblem::Negative(..) => Reason::DueNegative,
            DueProblem::TooMuch(_) => Reason::PaysTooMuch,
            DueProblem::Stuck(reason) => *reason,
        }
    }

    fn locate(self, workbook: &Workbook, due_at: &[Position], total: Number) -> Refusal {
        let when = [b"for a total of ", Value::Number(total).display().as_slice()].concat();
        let refusal = match &self {
            DueProblem::NotANumber(line, value) | DueProblem::Negative(line, value) => {
                workbook.refuse(self.reason(), due_at[*line]).found(value)
            }
            DueProblem::TooMuch(sum) => workbook.refuse(self.reason(), due_at[0]).found(sum),
            DueProblem::Stuck(_) => self.reason().into(),
        };
        refusal.expected(&when)
    }
}

impl Plan {
    /// What each line must have received in total, in units of the asset.
    pub fn dues(&self, total: i128) -> Result<Vec<i128>, DueProblem> {
        let number = Number::from_units(total, DECIMALS).ok_or(DueProblem::Stuck(Reason::NumberOutOfRange))?;
        let run =
            self.program.run(number, limits::WORK_WHEN_PAYING).map_err(|stuck| DueProblem::Stuck(stuck.reason))?;
        self.read_dues(&run.values, number)
    }

    fn read_dues(&self, values: &[Value], total: Number) -> Result<Vec<i128>, DueProblem> {
        let mut dues = Vec::with_capacity(self.lines.len());
        let mut sum = 0i128;
        for (i, line) in self.lines.iter().enumerate() {
            let value = &values[line.due];
            let units = match value {
                Value::Number(number) => number.to_units(DECIMALS),
                _ => None,
            };
            let units = units.ok_or_else(|| DueProblem::NotANumber(i, value.display()))?;
            if units < 0 {
                return Err(DueProblem::Negative(i, value.display()));
            }
            sum = sum.saturating_add(units);
            dues.push(units);
        }
        let allowed = total.to_units(DECIMALS).unwrap_or(0).saturating_add(CENT * self.lines.len() as i128);
        if sum > allowed {
            let shown = Number::from_units(sum, DECIMALS).map_or_else(Text::new, |n| Value::Number(n).display());
            return Err(DueProblem::TooMuch(shown));
        }
        Ok(dues)
    }

    /// The people of the plan, in order of appearance, each with one fingerprint for all
    /// their lines.
    pub fn parties(&self, hash: Hasher) -> Vec<Party> {
        let all = fingerprints(&self.program, hash);
        let mut parties: Vec<Party> = Vec::new();
        for line in &self.lines {
            if parties.iter().any(|party| party.address == line.address) {
                continue;
            }
            // Sorted, so that swapping two lines of the same person changes nothing.
            let mut mine: Vec<Hash> = Vec::new();
            for other in self.lines.iter().filter(|other| other.address == line.address) {
                let hash = all[other.due];
                mine.insert(mine.partition_point(|before| *before < hash), hash);
            }
            parties.push(Party { address: line.address, fingerprint: hash(&mine.concat()) });
        }
        parties
    }

    pub fn encode(&self) -> Vec<u8> {
        let mut writer = Writer::default();
        writer.byte(PLAN_VERSION);
        writer.int(self.program.contents.len() as u32);
        for (i, content) in self.program.contents.iter().enumerate() {
            writer.position(self.program.cells.position(i));
            match content {
                Content::Total => writer.byte(0),
                Content::Value(value) => {
                    writer.byte(1);
                    writer.value(value);
                }
                Content::Formula(ops) => {
                    writer.byte(2);
                    writer.int(ops.len() as u32);
                    ops.iter().for_each(|op| writer.op(op));
                }
            }
        }
        writer.int(self.program.order.len() as u32);
        self.program.order.iter().for_each(|i| writer.int(*i));
        writer.int(self.lines.len() as u32);
        for line in &self.lines {
            writer.text(&line.name);
            writer.bytes.extend_from_slice(&line.address);
            writer.int(line.due as u32);
        }
        writer.bytes
    }

    pub fn decode(bytes: &[u8]) -> Option<Self> {
        let mut decoder = Decoder::new(bytes);
        if decoder.byte()? != PLAN_VERSION {
            return None;
        }
        let count = decoder.int()? as usize;
        let mut positions = Vec::with_capacity(count.min(limits::CELLS));
        let mut contents = Vec::with_capacity(count.min(limits::CELLS));
        for _ in 0..count {
            positions.push(decoder.position()?);
            contents.push(match decoder.byte()? {
                0 => Content::Total,
                1 => Content::Value(decoder.value()?),
                2 => {
                    let length = decoder.int()?;
                    Content::Formula((0..length).map(|_| decoder.op()).collect::<Option<Vec<Op>>>()?)
                }
                _ => return None,
            });
        }
        let formulas = decoder.int()?;
        let order = (0..formulas).map(|_| decoder.int()).collect::<Option<Vec<u32>>>()?;
        let mut lines = Vec::new();
        for _ in 0..decoder.int()? {
            let name = decoder.text()?;
            let address = decoder.take(56)?.try_into().ok()?;
            lines.push(Line { name, address, due: decoder.int()? as usize });
        }
        let in_range = |i: usize| i < contents.len();
        if !decoder.is_done()
            || !order.iter().all(|i| in_range(*i as usize))
            || !lines.iter().all(|line| in_range(line.due))
        {
            return None;
        }
        Some(Plan { program: Program { cells: Cells::new(positions), contents, order }, lines })
    }
}
