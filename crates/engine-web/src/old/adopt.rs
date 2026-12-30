//! Makes a workbook that the contract accepts, from an old one and the choices of its owner.
//!
//! A new sheet comes first, with the total and the table the contract looks for. Its amounts
//! point to the cells of the old sheets, and one cell of the old sheets points to its total.
//! That is all that changes in the calculation. What cannot stay as it was is reported: a
//! result kept without its formula, a hidden sheet that now shows, a sheet left out.

use super::graph::{names_of, Graph, Input, Strange};
use super::read::{Cell, Old, Sheet};
use super::write::{write, Look, Page};
use crate::json::Json;
use crate::view::refusal;
use alloc::{vec, vec::Vec};
use engine::formula::{compile, Names, Op};
use engine::limits;
use engine::number::Number;
use engine::program::{Cells, Content, Program};
use engine::refusal::{cell_name, Position, Reason, Refusal, Text};
use engine::value::Value;

/// What the owner of the file says about it.
#[derive(Clone, Debug)]
pub struct Plan {
    pub title: Text,
    /// The name of the old file.
    pub source: Text,
    /// The typed cell where the money that comes in is written.
    pub income: Position,
    /// What was received and shared before the contract. The new money is added to it, and
    /// people start from what the sheet gives them for it. Nothing when all starts today.
    pub before: Option<Number>,
    /// Other cells that the owner changes, such as an amount "already paid back".
    pub fixes: Vec<(Position, Text)>,
    pub lines: Vec<Line>,
    /// Keep only the cells that decide the payments, and the words next to them.
    pub compact: bool,
}

#[derive(Clone, Debug)]
pub struct Line {
    pub name: Text,
    pub address: Text,
    pub amount: Position,
    /// What this person already got outside the contract, when the owner says so. Otherwise
    /// it is what the sheet gives them today, or nothing if the sheet starts with the contract.
    pub paid: Option<Number>,
}

impl Line {
    /// The formula is in [`Book::first_sheet`].
    fn due(&self, in_sheet: Number, before: Number) -> Number {
        let due = in_sheet.sub(before).fifteen_digits();
        if self.paid.is_some() && due.is_negative() {
            return Number::ZERO;
        }
        due
    }
}

/// Where the new sheet has its total: B4.
const TOTAL_ROW: u32 = 4;
const HEADER_ROW: u32 = 6;

impl Plan {
    fn places(&self) -> Vec<Position> {
        let mut places = vec![self.income];
        places.extend(self.fixes.iter().map(|(at, _)| *at));
        places.extend(self.lines.iter().map(|line| line.amount));
        places
    }

    fn inputs(&self, total: Number) -> Vec<Input> {
        let mut inputs: Vec<Input> = self.fixes.iter().map(|(at, text)| (*at, typed(text))).collect();
        inputs.push((self.income, Value::Number(self.before.unwrap_or(Number::ZERO).add(total))));
        inputs
    }

    fn income_in(&self, old: &Old) -> Number {
        match old.cells.binary_search_by_key(&self.income, |cell| cell.at).map(|i| &old.cells[i].stored) {
            Ok(Value::Number(number)) => *number,
            _ => Number::ZERO,
        }
    }
}

pub fn typed(text: &[u8]) -> Value {
    match Number::parse(text.trim_ascii()) {
        Some(number) => Value::Number(number),
        None if text.is_empty() => Value::Empty,
        None => Value::Text(text.to_vec()),
    }
}

/// What the old sheet gives to each line, for several totals received by the contract.
pub fn try_out(old: &Old, plan: &Plan, totals: &[Number]) -> Json {
    let graph = Graph::new(old, &plan.places());
    let shares = |total| {
        let values = graph.values(&plan.inputs(total));
        let of_line = |line: &Line| graph.find(line.amount).map_or(Value::Empty, |cell| values[cell].clone());
        plan.lines.iter().map(of_line).collect::<Vec<Value>>()
    };
    let start = if plan.before.is_some() { shares(Number::ZERO) } else { Vec::new() };
    let rows = totals.iter().map(|total| {
        let row = shares(*total).into_iter().zip(&plan.lines).enumerate().map(|(i, (value, line))| {
            let before = match (line.paid, start.get(i)) {
                (Some(paid), _) => Some(paid),
                (None, Some(Value::Number(before))) => Some(*before),
                _ => None,
            };
            match (&value, before) {
                (Value::Number(now), Some(before)) => Value::Number(line.due(*now, before)),
                _ => value,
            }
        });
        row.map(|value| Json::from(value.display().as_slice())).collect()
    });
    rows.collect()
}

/// Everything about the new workbook, and the workbook itself when nothing is in the way.
pub struct Adopted {
    pub file: Option<Text>,
    problems: Vec<Refusal>,
    frozen: Vec<(Position, Reason, Text, bool)>,
    shown: Vec<(&'static str, u16, Text)>,
    left_out: Vec<u16>,
    reworded: Vec<Position>,
    cells_left_out: usize,
    /// What each line had before the contract, when the money goes on.
    before: Vec<Number>,
}

impl Adopted {
    pub fn report(&self, old: &Old) -> Json {
        let place = |at: &Position| {
            vec![
                ("sheet", Json::from(old.sheet_name(*at))),
                ("cell", Json::from(cell_name(at.row, at.column).as_slice())),
            ]
        };
        let frozen = self.frozen.iter().map(|(at, reason, value, used)| {
            let mut fields = place(at);
            fields.push(("reason", reason.name().into()));
            fields.push(("value", value.as_slice().into()));
            fields.push(("used", Json::Bool(*used)));
            Json::Object(fields)
        });
        let shown = self.shown.iter().map(|(kind, sheet, what)| {
            let sheet = old.sheets[*sheet as usize].name.as_slice();
            Json::Object(vec![("kind", (*kind).into()), ("sheet", sheet.into()), ("what", what.as_slice().into())])
        });
        let lost = [("macros", old.macros), ("links", old.links), ("extras", old.extras)];
        Json::Object(vec![
            ("problems", self.problems.iter().map(refusal).collect()),
            ("frozen", frozen.collect()),
            ("shown", shown.collect()),
            ("leftOut", self.left_out.iter().map(|i| old.sheets[*i as usize].name.as_slice().into()).collect()),
            ("reworded", self.reworded.iter().map(|at| Json::Object(place(at))).collect()),
            ("lost", lost.iter().filter(|(_, is)| *is).map(|(name, _)| Json::from(*name)).collect()),
            ("cellsLeftOut", Json::Number(self.cells_left_out)),
            (
                "before",
                self.before.iter().map(|amount| Value::Number(*amount).display().as_slice().into()).collect(),
            ),
        ])
    }
}

pub fn adopt(old: &Old, plan: &Plan) -> Adopted {
    let mut result = Adopted {
        file: None,
        problems: Vec::new(),
        frozen: Vec::new(),
        shown: Vec::new(),
        left_out: Vec::new(),
        reworded: Vec::new(),
        cells_left_out: 0,
        before: Vec::new(),
    };
    let graph = Graph::new(old, &plan.places());
    let Some(income) = graph.find(plan.income) else { return result };
    let roots: Vec<usize> = plan.lines.iter().filter_map(|line| graph.find(line.amount)).collect();
    if graph.is_formula(income) {
        result.problems.push(old.refuse(Reason::TotalNotTyped, plan.income));
    }
    let moves = graph.moving(&[income]);
    let is_strange = |cell: usize| graph.strange[cell].is_some();
    let ends = |cell: usize| cell == income || is_strange(cell) || plan.compact && !moves[cell];
    let needed = graph.needed(&roots, &ends);
    let position = |cell: usize| graph.program.cells.position(cell);

    for cell in (0..graph.len()).filter(|cell| needed[*cell]) {
        if let Some(Strange { reason, found, expected, sure }) = &graph.strange[cell] {
            if moves[cell] || !sure || *reason == Reason::NeverCalculated {
                result.problems.push(old.refuse(*reason, position(cell)).found(found).expected(expected));
            }
        }
    }
    if plan.before.is_some() || plan.lines.iter().any(|line| line.paid.is_some()) {
        let values = graph.values(&plan.inputs(Number::ZERO));
        for (line, root) in plan.lines.iter().zip(&roots) {
            let today = match &values[*root] {
                _ if plan.before.is_none() => Number::ZERO,
                Value::Number(number) => number.fifteen_digits(),
                other => {
                    result.problems.push(old.refuse(Reason::DueNotANumber, line.amount).found(&other.display()));
                    continue;
                }
            };
            let before = line.paid.unwrap_or(today);
            if before.less_than(today) {
                // The contract would owe money that it never received.
                let refusal = old.refuse(Reason::PaysTooMuch, line.amount).found(&Value::Number(today).display());
                result.problems.push(refusal.expected(b"for a total of 0"));
            }
            result.before.push(before);
        }
    }
    if !result.problems.is_empty() || roots.len() != plan.lines.len() {
        return result;
    }

    // A sheet stays if a payment is made of one of its cells, even an empty one.
    let mut stays = vec![false; old.sheets.len()];
    for cell in (0..graph.len()).filter(|cell| needed[*cell]) {
        stays[position(cell).sheet as usize] = true;
        if !ends(cell) {
            graph.each_sheet(cell, &mut |sheet| stays[sheet as usize] = true);
        }
    }
    let mut new_index = vec![None; old.sheets.len()];
    for (count, sheet) in (0..old.sheets.len()).filter(|sheet| stays[*sheet]).enumerate() {
        new_index[sheet] = Some(count as u16 + 1);
    }
    result.left_out = (0..old.sheets.len() as u16).filter(|sheet| !stays[*sheet as usize]).collect();

    let mut book = Book::new(old, &new_index);
    let ends_at = corners(old);
    let words = if plan.compact { words_near(old, &graph, &needed) } else { Vec::new() };
    for cell in &old.cells {
        let Some(sheet) = new_index[cell.at.sheet as usize] else { continue };
        let known = graph.find(cell.at);
        let has_content = cell.formula.is_some() || !cell.stored.is_empty();
        let is_needed = known.is_some_and(|cell| needed[cell]);
        // Google Sheets describes a thousand empty rows. They cost as much as full ones.
        let (last_row, last_column) = ends_at[cell.at.sheet as usize];
        if !has_content && (cell.at.row > last_row || cell.at.column > last_column) {
            continue;
        }
        if plan.compact && !is_needed && !words.contains(&cell.at) {
            result.cells_left_out += has_content as usize;
            continue;
        }
        let at = Position { sheet, ..cell.at };
        let mut content = cell.formula.clone();
        let mut value = cell.stored.clone();
        if let (Some(known), true) = (known, content.is_some()) {
            let strange = graph.strange[known].as_ref();
            let mut reads_left_out = false;
            graph.each_sheet(known, &mut |sheet| reads_left_out |= !stays[sheet as usize]);
            let reason = match strange {
                Some(strange) => Some(strange.reason),
                None if reads_left_out => Some(Reason::LinkedWorkbook),
                None if ends(known) && known != income => Some(Reason::TooMuchWork),
                None => None,
            };
            if let Some(reason) = reason {
                content = None;
                result.frozen.push((cell.at, reason, value.display(), is_needed));
            }
        }
        if cell.strange == Some(Reason::NumberOutOfRange) {
            // Kept as text: no payment reads it, and the contract refuses such a number.
            result.frozen.push((cell.at, Reason::NumberOutOfRange, value.display(), false));
        }
        if let Some((_, text)) = plan.fixes.iter().find(|(at, _)| *at == cell.at) {
            (content, value) = (None, typed(text));
        }
        if content.is_none() && is_total_label(&value) {
            // The contract wants to see these words only once.
            value = Value::Text([value.display().as_slice(), b" (in this sheet)"].concat());
            result.reworded.push(cell.at);
        }
        if cell.at == plan.income {
            content = Some(book.income_formula(plan.before));
        }
        book.add(at, content, value, cell.style.map(Look::Old));
    }
    // Places where the old file has nothing at all.
    for (at, text) in &plan.fixes {
        if !book.has(*at) {
            book.insert(*at, None, typed(text));
        }
    }
    if !book.has(plan.income) {
        let formula = book.income_formula(plan.before);
        book.insert(plan.income, Some(formula), Value::Empty);
    }
    result.shown = reveal(old, &book, &new_index);
    book.first_sheet(old, plan, &result.before);
    match book.calculate(old) {
        Ok(()) => result.file = Some(book.write(old)),
        Err(problem) => result.problems.push(problem),
    }
    result
}

/// The last row and the last column that hold something, for each sheet.
fn corners(old: &Old) -> Vec<(u32, u32)> {
    let mut corners = vec![(0, 0); old.sheets.len()];
    for cell in old.cells.iter().filter(|cell| cell.formula.is_some() || !cell.stored.is_empty()) {
        let (row, column) = &mut corners[cell.at.sheet as usize];
        *row = cell.at.row.max(*row);
        *column = cell.at.column.max(*column);
    }
    corners
}

fn is_total_label(value: &Value) -> bool {
    let Value::Text(text) = value else { return false };
    let letters = text.iter().filter(|c| c.is_ascii_alphanumeric()).map(u8::to_ascii_lowercase);
    letters.eq(b"totalreceivedtodate".iter().copied())
}

/// The words that say what the needed cells are: on their row, and above them.
fn words_near(old: &Old, graph: &Graph, needed: &[bool]) -> Vec<Position> {
    let is_word = |cell: &Cell| cell.formula.is_none() && matches!(cell.stored, Value::Text(_));
    let wanted: Vec<Position> =
        (0..graph.len()).filter(|cell| needed[*cell]).map(|cell| graph.program.cells.position(cell)).collect();
    let mut words: Vec<Position> = Vec::new();
    // The nearest words above, by column.
    let mut above: Vec<(u16, u32, Position)> = Vec::new();
    for cell in old.cells.iter().filter(|cell| is_word(cell)) {
        let on_row = |at: &Position| (at.sheet, at.row) == (cell.at.sheet, cell.at.row);
        if wanted.iter().any(on_row) {
            words.push(cell.at);
        }
        above.push((cell.at.sheet, cell.at.column, cell.at));
    }
    for at in &wanted {
        let over = above.iter().rev().find(|(sheet, column, word)| {
            (*sheet, *column) == (at.sheet, at.column) && word.row < at.row
        });
        words.extend(over.map(|(_, _, word)| *word));
    }
    words
}

/// What was hidden and now shows, because people sign what they see.
fn reveal(old: &Old, book: &Book, new_index: &[Option<u16>]) -> Vec<(&'static str, u16, Text)> {
    let mut shown: Vec<(&'static str, u16, Text)> = Vec::new();
    let mut add = |kind, sheet: usize, what: Text| {
        let one = (kind, sheet as u16, what);
        if !shown.contains(&one) {
            shown.push(one);
        }
    };
    for (index, sheet) in old.sheets.iter().enumerate() {
        let Some(new) = new_index[index] else { continue };
        if sheet.hidden {
            add("sheet", index, Text::new());
        }
        for cell in book.cells.iter().filter(|cell| cell.at.sheet == new && !cell.is_blank()) {
            let name = cell_name(cell.at.row, cell.at.column);
            let letters = name.iter().take_while(|c| c.is_ascii_alphabetic()).count();
            if sheet.hides_row(cell.at.row) {
                add("row", index, name[letters..].to_vec());
            }
            if sheet.hides_column(cell.at.column) {
                add("column", index, name[..letters].to_vec());
            }
            if sheet.merges.iter().any(|merge| Sheet::covers(merge, cell.at)) {
                add("merged", index, name);
            }
        }
    }
    shown
}

/// A cell of the new workbook.
#[derive(Clone, Debug)]
pub struct New {
    pub at: Position,
    pub formula: Option<Text>,
    pub value: Value,
    pub look: Option<Look>,
}

impl New {
    pub fn is_blank(&self) -> bool {
        self.formula.is_none() && self.value.is_empty()
    }
}

/// The new workbook. Its sheet 0 is the one the contract looks for.
struct Book<'a> {
    name: Text,
    new_index: &'a [Option<u16>],
    cells: Vec<New>,
}

impl<'a> Book<'a> {
    fn new(old: &Old, new_index: &'a [Option<u16>]) -> Self {
        let mut name = b"Live Schedule".to_vec();
        while old.sheets.iter().any(|sheet| sheet.name.eq_ignore_ascii_case(&name)) {
            name.extend_from_slice(b" new");
        }
        Book { name, new_index, cells: Vec::with_capacity(old.cells.len() + 64) }
    }

    fn moved(&self, at: Position) -> Position {
        Position { sheet: self.new_index[at.sheet as usize].unwrap_or(0), ..at }
    }

    fn add(&mut self, at: Position, formula: Option<Text>, value: Value, look: Option<Look>) {
        self.cells.push(New { at, formula, value, look });
    }

    fn has(&self, at: Position) -> bool {
        self.cells.binary_search_by_key(&self.moved(at), |cell| cell.at).is_ok()
    }

    fn insert(&mut self, at: Position, formula: Option<Text>, value: Value) {
        let at = self.moved(at);
        let place = self.cells.partition_point(|cell| cell.at < at);
        self.cells.insert(place, New { at, formula, value, look: None });
    }

    /// `5000+'Live Schedule'!$B$4`
    fn income_formula(&self, before: Option<Number>) -> Text {
        let mut formula = Text::new();
        if let Some(before) = before.filter(|before| !before.is_zero()) {
            formula.extend_from_slice(&Value::Number(before).display());
            formula.push(b'+');
        }
        formula.extend_from_slice(&quoted(&self.name));
        formula.extend_from_slice(b"!$B$4");
        formula
    }

    /// The sheet the contract reads: the total, then one line for each person.
    fn first_sheet(&mut self, old: &Old, plan: &Plan, before: &[Number]) {
        let mut cells: Vec<New> = Vec::new();
        let mut put = |row: u32, column: u32, look: Look, content: Result<Value, Text>| {
            let (value, formula) = match content {
                Ok(value) => (value, None),
                Err(formula) => (Value::Empty, Some(formula)),
            };
            cells.push(New { at: Position { sheet: 0, row, column }, formula, value, look: Some(look) });
        };
        let words = |text: &[u8]| Ok(Value::Text(text.to_vec()));
        put(1, 1, Look::Title, words(&plan.title));
        let made = [b"Made from ", plan.source.as_slice(), b". The contract reads this sheet and pays each line."].concat();
        put(2, 1, Look::Note, words(&made));
        put(TOTAL_ROW, 1, Look::Label, words(b"Total received to date"));
        let example = if plan.before.is_some() { Number::ZERO } else { plan.income_in(old) };
        let example = if example.is_negative() { Number::ZERO } else { example };
        put(TOTAL_ROW, 2, Look::Total, Ok(Value::Number(example)));
        put(TOTAL_ROW, 3, Look::Note, words(b"Everything the contract has received since it began"));

        let goes_on = before.iter().any(|amount| !amount.is_zero());
        let headers: &[&[u8]] = match goes_on {
            true => &[b"Payee", b"In the sheet", b"Before the contract", b"Due to date", b"Stellar address"],
            false => &[b"Payee", b"Due to date", b"Stellar address"],
        };
        for (column, header) in (1..).zip(headers) {
            put(HEADER_ROW, column, Look::Header, words(header));
        }
        let due_column = headers.len() as u32 - 1;
        let first = HEADER_ROW + 1;
        for (row, (i, line)) in (first..).zip(plan.lines.iter().enumerate()) {
            let sheet = &old.sheets[line.amount.sheet as usize].name;
            let amount = [&quoted(sheet), b"!".as_slice(), &cell_name(line.amount.row, line.amount.column)].concat();
            put(row, 1, Look::Text, Ok(Value::Text(line.name.clone())));
            if goes_on {
                put(row, 2, Look::Money, Err(amount));
                put(row, 3, Look::Money, Ok(Value::Number(before[i])));
                let mut difference = [&cell_name(row, 2), b"-".as_slice(), &cell_name(row, 3)].concat();
                if line.paid.is_some() {
                    difference = [b"MAX(0,".as_slice(), &difference, b")"].concat();
                }
                put(row, 4, Look::Due, Err(difference));
            } else {
                put(row, 2, Look::Due, Err(amount));
            }
            put(row, due_column + 1, Look::Address, Ok(Value::Text(line.address.clone())));
        }
        let last = first + plan.lines.len() as u32 - 1;
        let sum = [b"SUM(".as_slice(), &cell_name(first, due_column), b":", &cell_name(last, due_column), b")"].concat();
        put(last + 2, 1, Look::Note, words(b"Shared in all"));
        put(last + 2, due_column, Look::Money, Err(sum));
        put(last + 3, 1, Look::Note, words(b"Left in the contract"));
        let rest = [b"$B$4-".as_slice(), &cell_name(last + 2, due_column)].concat();
        put(last + 3, due_column, Look::Money, Err(rest));
        cells.append(&mut self.cells);
        self.cells = cells;
    }

    fn sheet_names(&self, old: &Old) -> Vec<Text> {
        let mut names = vec![self.name.clone()];
        let kept = old.sheets.iter().zip(self.new_index).filter(|(_, index)| index.is_some());
        names.extend(kept.map(|(sheet, _)| sheet.name.clone()));
        names
    }

    /// The names of the old file that still mean something.
    fn kept_names(&self, old: &Old) -> Vec<super::read::Name> {
        let before = names_of(old);
        let stays = |name: &super::read::Name| {
            let on = match name.sheet {
                Some(sheet) => self.new_index.get(sheet as usize).copied().flatten()?,
                None => 0,
            };
            let meaning = compile(&name.name, &before, name.sheet.unwrap_or(0)).ok()?;
            let known = meaning.iter().all(|op| match op {
                Op::Area(area, _) => self.new_index[area.sheet as usize].is_some(),
                _ => true,
            });
            known.then(|| super::read::Name { sheet: name.sheet.map(|_| on), ..name.clone() })
        };
        old.names.iter().filter_map(stays).collect()
    }

    /// Gives every formula its result.
    fn calculate(&mut self, old: &Old) -> Result<(), Refusal> {
        let sheets = self.sheet_names(old);
        let mut names = Names::default();
        names.sheets = sheets;
        for name in self.kept_names(old) {
            names.define(&name.name, name.sheet, &name.formula);
        }
        let refuse = |reason, at: Position| {
            Refusal::new(reason).at(&names.sheets[at.sheet as usize], at.row, at.column)
        };
        let filled: Vec<usize> = (0..self.cells.len()).filter(|i| !self.cells[*i].is_blank()).collect();
        let mut contents = Vec::with_capacity(filled.len());
        for cell in filled.iter().map(|i| &self.cells[*i]) {
            contents.push(match &cell.formula {
                Some(formula) => Content::Formula(
                    compile(formula, &names, cell.at.sheet)
                        .map_err(|problem| refuse(problem.reason, cell.at).found(&problem.found))?,
                ),
                None => Content::Value(cell.value.clone()),
            });
        }
        let places = Cells::new(filled.iter().map(|i| self.cells[*i].at).collect());
        let program = Program::new(places, contents).map_err(|stuck| refuse(stuck.reason, stuck.at))?;
        let run = program.run(Number::ZERO, limits::WORK);
        if let Some(stuck) = run.stuck {
            return Err(refuse(stuck.reason, stuck.at));
        }
        for (i, value) in filled.iter().zip(run.values) {
            self.cells[*i].value = value;
        }
        Ok(())
    }

    fn write(&self, old: &Old) -> Text {
        let mut pages = vec![Page { name: &self.name, sheet: None, cells: Vec::new() }];
        for (sheet, _) in old.sheets.iter().zip(self.new_index).filter(|(_, index)| index.is_some()) {
            pages.push(Page { name: &sheet.name, sheet: Some(sheet), cells: Vec::new() });
        }
        for cell in &self.cells {
            pages[cell.at.sheet as usize].cells.push(cell);
        }
        write(old, &pages, &self.kept_names(old))
    }
}

/// `Terms` as `'Terms'`: quotes are always allowed.
fn quoted(sheet: &[u8]) -> Text {
    let mut text = b"'".to_vec();
    for c in sheet {
        text.push(*c);
        if *c == b'\'' {
            text.push(b'\'');
        }
    }
    text.push(b'\'');
    text
}
