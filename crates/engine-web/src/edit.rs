//! Changes cells inside a real .xlsx file, and calculates it again as a spreadsheet would.
//!
//! This is for people who want to try a change without leaving the page. The file that comes
//! out is an ordinary one: it opens in Excel, and the contract reads it like any other.

use alloc::vec::Vec;
use engine::formula::compile;
use engine::number::Number;
use engine::package::Archive;
use engine::program::{Cells, Content, Program};
use engine::refusal::{cell_name, Position, Text};
use engine::value::Value;
use engine::workbook::{sheet_parts, SourceCell, Workbook};

/// What to write in a cell.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Entry {
    /// As typed in a spreadsheet: `=A1*2`, `0.45` or a text.
    Typed(Text),
    /// Only the stored result changes, and the formula stays. No spreadsheet does this:
    /// it is how someone would cheat.
    Forged(Text),
}

pub struct Edit {
    pub at: Position,
    pub entry: Entry,
}

/// What a spreadsheet understands when someone types this in a cell.
fn typed(text: &[u8]) -> Value {
    let percent = text.strip_suffix(b"%").and_then(|digits| Number::parse(digits.trim_ascii()));
    if let Some(number) = percent {
        return Value::Number(number.div(Number::from_int(100)));
    }
    match Number::parse(text.trim_ascii()) {
        Some(number) => Value::Number(number),
        None if text.is_empty() => Value::Empty,
        None => Value::Text(text.to_vec()),
    }
}

/// The file with some cells changed. `None` if its sheets are written in a way this editor
/// does not know.
pub fn edit(file: &[u8], edits: &[Edit]) -> Option<Vec<u8>> {
    let mut workbook = Workbook::read(file).ok()?;
    for edit in edits {
        let (formula, stored) = match &edit.entry {
            Entry::Forged(_) => continue,
            Entry::Typed(text) => match text.strip_prefix(b"=") {
                Some(formula) => (Some(formula.to_vec()), Value::Empty),
                None => (None, typed(text)),
            },
        };
        let cell = SourceCell { at: edit.at, formula, stored };
        match workbook.cells.binary_search_by_key(&edit.at, |cell| cell.at) {
            Ok(i) => workbook.cells[i] = cell,
            Err(i) => workbook.cells.insert(i, cell),
        }
    }
    calculate(&mut workbook);
    for edit in edits {
        if let (Entry::Forged(text), Ok(i)) = (&edit.entry, workbook.cells.binary_search_by_key(&edit.at, |c| c.at)) {
            workbook.cells[i].stored = typed(text);
        }
    }
    let parts = sheet_parts(file).ok()?;
    let mut file = file.to_vec();
    for (sheet, part) in parts.iter().enumerate() {
        let edited = |at: Position| edits.iter().any(|edit| edit.at == at);
        let cells = workbook.cells.iter().filter(|cell| cell.at.sheet as usize == sheet);
        // Every formula is written again, with its new result. The rest stays as it was.
        let written: Vec<(Position, Vec<u8>)> = cells
            .filter(|cell| cell.formula.is_some() || edited(cell.at))
            // 1E-300 has no text the engine reads back: its cell stays as it was.
            .filter(|cell| !matches!(cell.stored, Value::Number(number) if number.to_decimal().is_none()))
            .map(|cell| (cell.at, content(cell.formula.as_deref(), &cell.stored)))
            .collect();
        let mut archive = Archive::open(&file).ok()?;
        let source = archive.read(part).ok()??;
        let result = rewrite(&source, &written)?;
        file = archive.with_part(part, &result);
    }
    forget_calculation_order(file)
}

/// Excel keeps a list of the cells with a formula, and calls the file damaged if one of them
/// has none. Without the list, it makes a new one.
fn forget_calculation_order(file: Vec<u8>) -> Option<Vec<u8>> {
    const LIST: &[u8] = b"xl/calcChain.xml";
    if !Archive::open(&file).ok()?.names().any(|name| name == LIST) {
        return Some(file);
    }
    let mut file = Archive::open(&file).ok()?.without_part(LIST);
    for part in [b"[Content_Types].xml".as_slice(), b"xl/_rels/workbook.xml.rels"] {
        let mut archive = Archive::open(&file).ok()?;
        let source = archive.read(part).ok()??;
        let mention = find(&source, b"calcChain.xml")?;
        let start = source[..mention].iter().rposition(|c| *c == b'<')?;
        let end = mention + find(&source[mention..], b">")? + 1;
        file = archive.with_part(part, &[&source[..start], &source[end..]].concat());
    }
    Some(file)
}

/// Gives every formula its result, for the total typed in the file. A formula the engine
/// does not know keeps its old result, and the contract will name it.
fn calculate(workbook: &mut Workbook) {
    let contents = workbook.cells.iter().map(|cell| match &cell.formula {
        Some(formula) => match compile(formula, &workbook.names, cell.at.sheet) {
            Ok(ops) => Content::Formula(ops),
            Err(_) => Content::Value(cell.stored.clone()),
        },
        None => Content::Value(cell.stored.clone()),
    });
    let contents = contents.collect();
    let cells = Cells::new(workbook.cells.iter().map(|cell| cell.at).collect());
    let Ok(program) = Program::new(cells, contents) else { return };
    let run = program.run(Number::ZERO, u32::MAX);
    if run.stuck.is_some() {
        return;
    }
    for (cell, value) in workbook.cells.iter_mut().zip(run.values) {
        if cell.formula.is_some() {
            cell.stored = value;
        }
    }
}

fn escaped(text: &[u8]) -> Vec<u8> {
    let mut output = Vec::with_capacity(text.len());
    for c in text {
        match c {
            b'&' => output.extend_from_slice(b"&amp;"),
            b'<' => output.extend_from_slice(b"&lt;"),
            b'>' => output.extend_from_slice(b"&gt;"),
            _ => output.push(*c),
        }
    }
    output
}

/// The type of a cell and what goes inside it: ` t="str"><f>A1&amp;A2</f><v>ab</v>`.
fn content(formula: Option<&[u8]>, value: &Value) -> Vec<u8> {
    let shown = escaped(&value.display());
    let formula = formula.map(|formula| [b"<f>", escaped(formula).as_slice(), b"</f>"].concat()).unwrap_or_default();
    let (kind, value): (&[u8], Vec<u8>) = match value {
        Value::Number(_) => (b"", [b"<v>", shown.as_slice(), b"</v>"].concat()),
        Value::Bool(value) => (b" t=\"b\"", [b"<v>".as_slice(), if *value { b"1" } else { b"0" }, b"</v>"].concat()),
        Value::Error(_) => (b" t=\"e\"", [b"<v>", shown.as_slice(), b"</v>"].concat()),
        Value::Text(_) if formula.is_empty() => {
            (b" t=\"inlineStr\"", [b"<is><t xml:space=\"preserve\">", shown.as_slice(), b"</t></is>"].concat())
        }
        Value::Text(_) => (b" t=\"str\"", [b"<v>", shown.as_slice(), b"</v>"].concat()),
        Value::Empty => (b"", Vec::new()),
    };
    [kind, b">", &formula, &value].concat()
}

/// A row as written in the file: its opening tag, and its cells by column.
struct Row {
    number: u32,
    tag: Vec<u8>,
    cells: Vec<(u32, Vec<u8>)>,
}

fn find(text: &[u8], mark: &[u8]) -> Option<usize> {
    text.windows(mark.len()).position(|window| window == mark)
}

/// Cuts the first element out of `text`: its tag, what it holds, what follows.
fn element<'a>(text: &'a [u8], name: &[u8]) -> Option<(&'a [u8], &'a [u8], &'a [u8])> {
    let end = find(text, b">")?;
    let (tag, rest) = (&text[..end], &text[end + 1..]);
    if let Some(tag) = tag.strip_suffix(b"/") {
        return Some((tag, b"", rest));
    }
    let closing = [b"</", name, b">"].concat();
    let end = find(rest, &closing)?;
    Some((tag, &rest[..end], &rest[end + closing.len()..]))
}

fn attribute<'a>(tag: &'a [u8], name: &[u8]) -> Option<&'a [u8]> {
    let start = find(tag, &[b" ", name, b"=\""].concat())? + name.len() + 3;
    let end = find(&tag[start..], b"\"")?;
    Some(&tag[start..start + end])
}

/// Puts new cells in a sheet. The other bytes of the sheet stay as they were.
fn rewrite(source: &[u8], written: &[(Position, Vec<u8>)]) -> Option<Vec<u8>> {
    if written.is_empty() {
        return Some(source.to_vec());
    }
    let start = find(source, b"<sheetData")?;
    let (_, mut data, after) = element(&source[start..], b"sheetData")?;
    let mut rows: Vec<Row> = Vec::new();
    while let Some(begin) = find(data, b"<row") {
        let (tag, mut inside, rest) = element(&data[begin..], b"row")?;
        let last = rows.last().map_or(0, |row| row.number);
        let number = match attribute(tag, b"r") {
            Some(digits) => engine::package::xml::parse_u32(digits)?,
            None => last + 1,
        };
        let mut row = Row { number, tag: tag.trim_ascii_end().to_vec(), cells: Vec::new() };
        while let Some(begin) = find(inside, b"<c") {
            let (tag, _, rest) = element(&inside[begin..], b"c")?;
            let last = row.cells.last().map_or(0, |cell| cell.0);
            let column = match attribute(tag, b"r") {
                Some(name) => engine::formula::token::parse_corner(name)?.column?.index,
                None => last + 1,
            };
            let length = inside.len() - begin - rest.len();
            row.cells.push((column, inside[begin..begin + length].to_vec()));
            inside = rest;
        }
        rows.push(row);
        data = rest;
    }
    for (at, content) in written {
        let place = rows.partition_point(|row| row.number < at.row);
        if rows.get(place).is_none_or(|row| row.number != at.row) {
            let tag = alloc::format!("<row r=\"{}\"", at.row).into_bytes();
            rows.insert(place, Row { number: at.row, tag, cells: Vec::new() });
        }
        let cells = &mut rows[place].cells;
        let place = cells.partition_point(|cell| cell.0 < at.column);
        let old = cells.get(place).filter(|cell| cell.0 == at.column);
        // Keep how the cell looks.
        let style = old.and_then(|(_, xml)| attribute(&xml[..find(xml, b">")?], b"s")).map(<[u8]>::to_vec);
        let style = style.map(|style| [b" s=\"", style.as_slice(), b"\""].concat()).unwrap_or_default();
        let name = cell_name(at.row, at.column);
        let xml = [b"<c r=\"", name.as_slice(), b"\"", &style, content, b"</c>"].concat();
        match old.is_some() {
            true => cells[place].1 = xml,
            false => cells.insert(place, (at.column, xml)),
        }
    }
    let mut output = source[..start].to_vec();
    output.extend_from_slice(b"<sheetData>");
    for row in rows {
        output.extend_from_slice(&row.tag);
        output.push(b'>');
        row.cells.iter().for_each(|(_, xml)| output.extend_from_slice(xml));
        output.extend_from_slice(b"</row>");
    }
    output.extend_from_slice(b"</sheetData>");
    output.extend_from_slice(after);
    Some(output)
}
