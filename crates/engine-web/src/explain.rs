//! How an amount was calculated, step by step, with the words of the sheet.

use crate::json::Json;
use crate::view::place;
use alloc::vec::Vec;
use engine::formula::token::{Token, Tokens};
use engine::formula::{compile, Area, Op};
use engine::number::Number;
use engine::program::{Cells, Content, Program};
use engine::refusal::{Position, Text};
use engine::value::Value;
use engine::workbook::Workbook;
use engine::{Schedule, DECIMALS};

/// Cells listed one by one when a formula reads an area. Above, only their number is given.
const LISTED: usize = 12;

struct Calculation<'a> {
    workbook: &'a Workbook,
    schedule: &'a Schedule,
    program: Program,
    values: Vec<Value>,
}

/// The steps from the total to the amount of one line of the table.
pub fn explain(file: &[u8], line: usize, total: i128) -> Option<Json> {
    let schedule = Schedule::read(file).ok()?;
    let workbook = &schedule.workbook;
    let mut contents = Vec::with_capacity(workbook.cells.len());
    for cell in &workbook.cells {
        contents.push(match &cell.formula {
            _ if cell.at == schedule.total_at => Content::Total,
            Some(formula) => Content::Formula(compile(formula, &workbook.names, cell.at.sheet).ok()?),
            None => Content::Value(cell.stored.clone()),
        });
    }
    let program = Program::new(Cells::new(workbook.cells.iter().map(|cell| cell.at).collect()), contents).ok()?;
    let values = program.run(Number::from_units(total, DECIMALS)?, u32::MAX).values;
    let calculation = Calculation { workbook, schedule: &schedule, program, values };
    let due = *schedule.due_at.get(line)?;
    let needed = calculation.needed(calculation.find(due)?);
    let steps = calculation.program.order.iter().map(|i| *i as usize).filter(|i| *needed.get(*i).unwrap_or(&false));
    let steps = steps.filter_map(|i| calculation.step(i));
    let typed =
        (0..needed.len()).filter(|i| needed[*i] && !matches!(calculation.program.contents[*i], Content::Formula(_)));
    let typed = typed.map(|i| {
        let mut cell = calculation.cell(i);
        cell.push(("isTotal", Json::Bool(matches!(calculation.program.contents[i], Content::Total))));
        Json::Object(cell)
    });
    Some(Json::Object(alloc::vec![("typed", typed.collect()), ("steps", steps.collect())]))
}

impl Calculation<'_> {
    fn find(&self, at: Position) -> Option<usize> {
        self.program.cells.find(at.sheet, at.row, at.column)
    }

    /// Which cells lead to one of them.
    fn needed(&self, root: usize) -> Vec<bool> {
        let mut needed = alloc::vec![false; self.program.cells.len()];
        let mut waiting = alloc::vec![root];
        while let Some(i) = waiting.pop() {
            if core::mem::replace(&mut needed[i], true) {
                continue;
            }
            let Content::Formula(ops) = &self.program.contents[i] else { continue };
            for op in ops {
                if let Op::Area(area, _) = op {
                    self.program.cells.each(area, &mut |source| {
                        waiting.push(source);
                        true
                    });
                }
            }
        }
        needed
    }

    fn step(&self, i: usize) -> Option<Json> {
        let cell = self.workbook.cells.get(i)?;
        let formula = cell.formula.as_ref()?;
        let mut fields = self.cell(i);
        fields.push(("formula", formula.as_slice().into()));
        fields.push(("pieces", self.pieces(formula, cell.at.sheet)?.into_iter().collect()));
        Some(Json::Object(fields))
    }

    /// A cell with its value and the words next to it.
    fn cell(&self, i: usize) -> Vec<(&'static str, Json)> {
        let at = self.program.cells.position(i);
        let mut fields = place(self.workbook, at);
        fields.push(("label", self.label(at).unwrap_or_default().as_slice().into()));
        fields.push(("value", self.values[i].display().as_slice().into()));
        fields
    }

    /// The name of the person for an amount due. For another cell, the nearest text on its left,
    /// or without one, the nearest above it.
    fn label(&self, at: Position) -> Option<Text> {
        if let Some(line) = self.schedule.due_at.iter().position(|due| *due == at) {
            return Some(self.schedule.plan.lines[line].name.clone());
        }
        let nearest = |is_near: &dyn Fn(Position) -> bool| {
            let mut cells = self.workbook.cells.iter().rev();
            cells.find_map(|cell| match (&cell.formula, &cell.stored) {
                (None, Value::Text(text)) if cell.at.sheet == at.sheet && is_near(cell.at) => Some(text.clone()),
                _ => None,
            })
        };
        nearest(&|other| other.row == at.row && other.column < at.column)
            .or_else(|| nearest(&|other| other.column == at.column && other.row < at.row))
    }

    /// The formula cut in pieces: plain text, and references with the cells behind them.
    fn pieces(&self, formula: &[u8], sheet: u16) -> Option<Vec<Json>> {
        let mut tokens = Tokens::new(formula);
        let mut cut: Vec<(Token, usize, usize)> = Vec::new();
        loop {
            let start = tokens.at();
            let token = tokens.token()?;
            if token == Token::End {
                break;
            }
            cut.push((token, start, tokens.at()));
        }
        let mut pieces = Vec::new();
        let mut next = 0;
        while let Some((_, start, end)) = cut.get(next) {
            let length = reference_length(&cut[next..]);
            let end = if length > 0 { cut[next + length - 1].2 } else { *end };
            let text = formula[*start..end].trim_ascii_start();
            let mut fields = alloc::vec![("text", Json::from(text))];
            // One reference alone is a formula too: the engine says which cells it means.
            if let (true, Ok(ops)) = (length > 0, compile(text, &self.workbook.names, sheet)) {
                if let [Op::Area(area, _)] = ops.as_slice() {
                    self.add_cells(area, &mut fields);
                }
            }
            pieces.push(Json::Object(fields));
            next += length.max(1);
        }
        Some(pieces)
    }

    fn add_cells(&self, area: &Area, fields: &mut Vec<(&'static str, Json)>) {
        let mut found: Vec<usize> = Vec::new();
        self.program.cells.each(area, &mut |i| {
            found.push(i);
            true
        });
        fields.push(("count", Json::Number(found.len())));
        if found.len() <= LISTED {
            fields.push(("cells", found.iter().map(|i| Json::Object(self.cell(*i))).collect()));
        }
    }
}

/// How many tokens make the reference at the start, 0 if there is none.
fn reference_length(tokens: &[(Token, usize, usize)]) -> usize {
    let sheet = matches!(tokens.first(), Some((Token::Sheet(_), ..))) as usize;
    let is = |i: usize, wanted: fn(&Token) -> bool| tokens.get(sheet + i).is_some_and(|(token, ..)| wanted(token));
    let corner: fn(&Token) -> bool = |token| matches!(token, Token::Corner(_));
    if sheet == 0 && is(0, |token| matches!(token, Token::Word(_))) {
        return 1;
    }
    match (is(0, corner), is(1, |token| *token == Token::Symbol(b':')), is(2, corner)) {
        (true, true, true) => sheet + 3,
        (true, ..) => sheet + 1,
        _ => 0,
    }
}
