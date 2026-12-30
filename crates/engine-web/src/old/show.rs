//! An old workbook as the page shows it, and what its owner can click on.

use super::graph::Graph;
use super::read::{Look, Old};
use crate::json::Json;
use alloc::{vec, vec::Vec};
use engine::refusal::{cell_name, Position, Text};
use engine::value::Value;

/// All the cells, with those that the contract could not calculate.
pub fn grid(old: &Old) -> Json {
    let graph = Graph::new(old, &[]);
    let cells = (0..graph.len()).map(|cell| {
        let at = graph.program.cells.position(cell);
        let stored = &graph.stored[cell];
        let mut fields = place(at);
        fields.push(("kind", kind(stored).into()));
        fields.push(("value", stored.display().as_slice().into()));
        let source = old.cells.binary_search_by_key(&at, |cell| cell.at).ok().map(|i| &old.cells[i]);
        if let Some(formula) = source.and_then(|cell| cell.formula.as_ref()) {
            fields.push(("formula", formula.as_slice().into()));
        }
        match source.map(|cell| old.look(cell)) {
            Some(Look::Percent) => fields.push(("look", "percent".into())),
            Some(Look::Date) => fields.push(("look", "date".into())),
            _ => {}
        }
        if let Some(strange) = &graph.strange[cell] {
            fields.push(("strange", strange.reason.name().into()));
        }
        Json::Object(fields)
    });
    let cells = cells.collect();
    let hidden = |sheet: &super::read::Sheet| Json::Bool(sheet.hidden);
    Json::Object(vec![
        ("sheets", old.sheets.iter().map(|sheet| sheet.name.as_slice().into()).collect()),
        ("hidden", old.sheets.iter().map(hidden).collect()),
        ("from1904", Json::Bool(old.from_1904)),
        ("cells", cells),
    ])
}

fn kind(value: &Value) -> &'static str {
    match value {
        Value::Number(_) => "number",
        Value::Text(_) => "text",
        Value::Bool(_) => "bool",
        Value::Error(_) => "error",
        Value::Empty => "empty",
    }
}

fn place(at: Position) -> Vec<(&'static str, Json)> {
    vec![
        ("sheet", Json::Number(at.sheet as usize)),
        ("row", Json::Number(at.row as usize)),
        ("column", Json::Number(at.column as usize)),
        ("cell", cell_name(at.row, at.column).as_slice().into()),
    ]
}

/// Where the money of a cell comes from, and which cells follow it.
///
/// `typed` are the typed numbers behind it, or the cell itself when it is typed. One of them
/// will receive the total. `follow` are the formulas that change with the cell.
pub fn trace(old: &Old, at: Position) -> Json {
    let graph = Graph::new(old, &[at]);
    let Some(cell) = graph.find(at) else { return Json::Object(Vec::new()) };
    let needed = graph.needed(&[cell], &|_| false);
    let is_typed = |cell: &usize| {
        needed[*cell] && !graph.is_formula(*cell) && matches!(graph.stored[*cell], Value::Number(_) | Value::Empty)
    };
    let typed: Vec<usize> = (0..graph.len()).filter(is_typed).collect();
    let describe = |cell: usize| {
        let at = graph.program.cells.position(cell);
        let mut fields = place(at);
        fields.push(("value", graph.stored[cell].display().as_slice().into()));
        fields.push(("onRow", words(old, at, true).as_slice().into()));
        fields.push(("above", words(old, at, false).as_slice().into()));
        Json::Object(fields)
    };
    let moves = graph.moving(&[cell]);
    let follow = (0..graph.len()).filter(|other| moves[*other] && *other != cell);
    Json::Object(vec![
        ("formula", Json::Bool(graph.is_formula(cell))),
        ("typed", typed.iter().map(|cell| describe(*cell)).collect()),
        ("follow", follow.map(|cell| Json::Object(place(graph.program.cells.position(cell)))).collect()),
    ])
}

/// The nearest text on the left of a cell, or above it.
pub fn words(old: &Old, at: Position, on_row: bool) -> Text {
    let is_near = |other: &Position| {
        other.sheet == at.sheet
            && if on_row {
                other.row == at.row && other.column < at.column
            } else {
                other.column == at.column && other.row < at.row
            }
    };
    let mut words = old.cells.iter().rev().filter(|cell| is_near(&cell.at));
    let found = words.find_map(|cell| match &cell.stored {
        Value::Text(text) if !text.trim_ascii().is_empty() => Some(text.trim_ascii().to_vec()),
        _ => None,
    });
    found.unwrap_or_default()
}
