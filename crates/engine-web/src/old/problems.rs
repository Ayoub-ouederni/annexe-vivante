//! Everything that is wrong with a file, at once.
//!
//! The contract stops at the first thing it refuses. For someone who prepares a file, that
//! means as many tries as there are mistakes. Here the search goes on after each one. The
//! contract still has the last word: see `check` in the page and in the command, which add
//! its own refusal when it is not in this list.

use super::graph::{names_of, Graph};
use super::read::{Old, Sheet};
use alloc::vec::Vec;
use engine::address;
use engine::formula::Names;
use engine::limits;
use engine::number::Number;
use engine::refusal::{Position, Reason, Refusal, Text};
use engine::schedule::DECIMALS;
use engine::value::Value;

/// More would not help anybody.
const MOST: usize = 200;

pub fn problems(file: &[u8]) -> Vec<Refusal> {
    let old = match Old::read(file) {
        Ok(old) => old,
        Err(refusal) => return alloc::vec![refusal],
    };
    let mut found = Vec::new();
    if old.macros {
        found.push(Reason::MacrosInside.into());
    }
    if old.links {
        found.push(Reason::LinkedWorkbook.into());
    }
    hidden(&old, &mut found);
    names(&old, &mut found);
    let graph = Graph::new(&old, &[]);
    formulas(&old, &graph, &mut found);
    if let Some(table) = layout(&old, &mut found) {
        amounts(&old, &graph, &table, &mut found);
    }
    found.truncate(MOST);
    found
}

/// One problem for each hidden sheet, row and column, and for each covered cell.
fn hidden(old: &Old, found: &mut Vec<Refusal>) {
    for sheet in old.sheets.iter().filter(|sheet| sheet.hidden) {
        found.push(Refusal::new(Reason::HiddenSheet).in_sheet(&sheet.name));
    }
    let mut columns: Vec<(u16, u32)> = Vec::new();
    let mut last_row = None;
    for cell in old.cells.iter().filter(|cell| cell.formula.is_some() || !cell.stored.is_empty()) {
        let sheet = &old.sheets[cell.at.sheet as usize];
        let row = (cell.at.sheet, cell.at.row);
        if last_row != Some(row) && sheet.hides_row(cell.at.row) {
            found.push(old.refuse(Reason::HiddenRow, cell.at));
        }
        last_row = Some(row);
        let column = (cell.at.sheet, cell.at.column);
        if sheet.hides_column(cell.at.column) && !columns.contains(&column) {
            columns.push(column);
            found.push(old.refuse(Reason::HiddenColumn, cell.at));
        }
        if sheet.merges.iter().any(|merge| Sheet::covers(merge, cell.at)) {
            found.push(old.refuse(Reason::HiddenByMerge, cell.at));
        }
    }
}

fn names(old: &Old, found: &mut Vec<Refusal>) {
    let mut known = Names::default();
    known.sheets = names_of(old).sheets;
    for name in &old.names {
        if !known.define(&name.name, name.sheet, &name.formula) {
            found.push(Refusal::new(Reason::BadNames).found(&name.name));
        }
    }
}

fn formulas(old: &Old, graph: &Graph, found: &mut Vec<Refusal>) {
    let mut formulas = old.cells.iter().filter(|cell| cell.formula.is_some()).peekable();
    let never = formulas.peek().is_some() && formulas.all(|cell| cell.stored.is_empty());
    if never {
        found.push(Reason::NeverCalculated.into());
    }
    for (cell, strange) in graph.strange.iter().enumerate() {
        let strange = strange.as_ref().filter(|strange| !never || strange.reason != Reason::NeverCalculated);
        if let Some(strange) = strange {
            let refusal = old.refuse(strange.reason, graph.program.cells.position(cell));
            found.push(refusal.found(&strange.found).expected(&strange.expected));
        }
    }
}

struct Table {
    total_at: Position,
    total: Number,
    dues: Vec<Position>,
}

/// The total and the table, when both are there. Only what is typed counts.
fn layout(old: &Old, found: &mut Vec<Refusal>) -> Option<Table> {
    const HEADERS: [&[u8]; 3] = [b"payee", b"duetodate", b"stellaraddress"];
    let label = |value: &Value| match value {
        Value::Text(text) => {
            text.iter().filter(|c| c.is_ascii_alphanumeric()).map(u8::to_ascii_lowercase).collect::<Text>()
        }
        _ => Text::new(),
    };
    let find = |sheet, row, column| {
        let at = Position { sheet, row, column };
        old.cells.binary_search_by_key(&at, |cell| cell.at).ok().map(|i| &old.cells[i])
    };
    let mut total_label = None;
    let mut headers: Vec<(Position, usize)> = Vec::new();
    let mut tables: Vec<[Position; 3]> = Vec::new();
    for cell in old.cells.iter().filter(|cell| cell.formula.is_none()) {
        let text = label(&cell.stored);
        if text == b"totalreceivedtodate" {
            match total_label {
                None => total_label = Some(cell.at),
                Some(_) => found.push(old.refuse(Reason::TotalTwice, cell.at)),
            }
        }
        let Some(kind) = HEADERS.iter().position(|header| *header == text.as_slice()) else { continue };
        headers.retain(|(at, _)| (at.sheet, at.row) == (cell.at.sheet, cell.at.row));
        headers.push((cell.at, kind));
        let place = |kind| headers.iter().find(|header| header.1 == kind).map(|header| header.0);
        if let (Some(payee), Some(due), Some(address)) = (place(0), place(1), place(2)) {
            if headers.len() > 3 || !tables.is_empty() {
                found.push(old.refuse(Reason::TableTwice, cell.at));
            }
            tables.push([payee, due, address]);
        }
    }
    let total = match total_label {
        None => {
            found.push(Reason::TotalMissing.into());
            None
        }
        Some(at) => {
            let at = Position { column: at.column + 1, ..at };
            match find(at.sheet, at.row, at.column) {
                Some(cell) if cell.formula.is_none() && is_amount(&cell.stored) => Some((at, cell.stored.clone())),
                cell => {
                    let shown = cell.map(|cell| cell.formula.clone().unwrap_or_else(|| cell.stored.display()));
                    found.push(old.refuse(Reason::TotalNotTyped, at).found(&shown.unwrap_or_default()));
                    None
                }
            }
        }
    };
    let Some([payee, due, address]) = tables.first().copied() else {
        found.push(Reason::TableMissing.into());
        return None;
    };
    let mut dues = Vec::new();
    let mut lines = 0;
    for row in payee.row + 1..=limits::ROWS {
        let at = |column| Position { sheet: payee.sheet, row, column };
        let shown = |column| find(payee.sheet, row, column).map(|cell| cell.stored.display()).unwrap_or_default();
        let (name, written) = (shown(payee.column), shown(address.column));
        let (name, written) = (name.trim_ascii(), written.trim_ascii());
        if name.is_empty() && written.is_empty() {
            break;
        }
        lines += 1;
        if name.is_empty() {
            found.push(old.refuse(Reason::PayeeUnnamed, at(payee.column)));
        }
        let typed = find(payee.sheet, row, address.column).is_some_and(|cell| cell.formula.is_none());
        if !typed || address::parse(written).is_none() {
            let refusal = old.refuse(Reason::BadAddress, at(address.column)).found(written);
            found.push(refusal.expected(b"a typed G... or C... address"));
        }
        match find(payee.sheet, row, due.column) {
            Some(cell) if cell.formula.is_some() || !cell.stored.is_empty() => dues.push(at(due.column)),
            _ => found.push(old.refuse(Reason::DueNotANumber, at(due.column))),
        }
        if lines == limits::PAYEES + 1 {
            found.push(old.refuse(Reason::TooManyPayees, at(payee.column)));
        }
    }
    if lines == 0 {
        found.push(old.refuse(Reason::NoPayees, payee));
    }
    match total {
        Some((total_at, Value::Number(total))) => Some(Table { total_at, total, dues }),
        _ => None,
    }
}

fn is_amount(value: &Value) -> bool {
    matches!(value, Value::Number(number) if !number.is_negative())
}

/// Tries some totals, as the contract does. What depends on a strange cell is left aside:
/// that cell is already in the list.
fn amounts(old: &Old, graph: &Graph, table: &Table, found: &mut Vec<Refusal>) {
    let mut totals = alloc::vec![table.total];
    totals.extend([1, 100, 10_000, 1_000_000, 100_000_000].map(Number::from_int));
    let strange: Vec<usize> = (0..graph.len()).filter(|cell| graph.strange[*cell].is_some()).collect();
    let unsure = graph.moving(&strange);
    let dues: Vec<(Position, usize)> = table
        .dues
        .iter()
        .filter_map(|at| graph.find(*at).map(|cell| (*at, cell)))
        .filter(|(_, cell)| !unsure[*cell])
        .collect();
    let cent = 100_000;
    let mut known: Vec<(Position, Reason)> = Vec::new();
    for total in totals {
        let values = graph.values(&[(table.total_at, Value::Number(total))]);
        let when = [b"for a total of ", Value::Number(total).display().as_slice()].concat();
        let mut add = |reason, at: Position, shown: Text| {
            if !known.contains(&(at, reason)) {
                known.push((at, reason));
                found.push(old.refuse(reason, at).found(&shown).expected(&when));
            }
        };
        let mut sum = 0i128;
        for (at, cell) in &dues {
            let units = match &values[*cell] {
                Value::Number(number) => number.to_units(DECIMALS),
                _ => None,
            };
            match units {
                None => add(Reason::DueNotANumber, *at, values[*cell].display()),
                Some(units) if units < -cent => add(Reason::DueNegative, *at, values[*cell].display()),
                Some(units) => sum = sum.saturating_add(units.max(0)),
            }
        }
        let received = total.to_units(DECIMALS).unwrap_or(0);
        if let Some((first, _)) = dues.first().filter(|_| sum > received + cent * dues.len() as i128) {
            let shown = Number::from_units(sum, DECIMALS).map_or_else(Text::new, |sum| Value::Number(sum).display());
            add(Reason::PaysTooMuch, *first, shown);
        }
    }
}
