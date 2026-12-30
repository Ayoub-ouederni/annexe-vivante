//! Reads the cells of any .xlsx file, whatever state it is in.

use alloc::vec::Vec;
use engine::formula::token::{copy_to, parse_corner};
use engine::number::Number;
use engine::package::xml::{Element, Event, Reader};
use engine::package::Archive;
use engine::refusal::{Position, Reason, Refusal, Text};
use engine::value::{Error, Value};
use engine::workbook::{find_main_part, read_shared_strings, rich_text, Relations};

/// Under this height in points, or this width in characters, nothing can be read.
const LEAST_HEIGHT: i64 = 6;
const LEAST_WIDTH: i64 = 1;

/// How a number is shown. It helps people to recognise their sheet.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Look {
    Plain,
    Percent,
    Date,
}

#[derive(Clone, Debug)]
pub struct Cell {
    pub at: Position,
    pub style: Option<u32>,
    /// Without the leading `=`.
    pub formula: Option<Text>,
    pub stored: Value,
    /// Set when the contract would stop on this cell before calculating anything.
    pub strange: Option<Reason>,
}

/// A group of columns with the same look.
#[derive(Clone, Debug)]
pub struct Columns {
    pub first: u32,
    pub last: u32,
    pub width: Option<Text>,
    pub style: Option<u32>,
    pub hidden: bool,
}

#[derive(Clone, Debug)]
pub struct Row {
    pub number: u32,
    pub height: Option<Text>,
    pub hidden: bool,
}

#[derive(Clone, Debug, Default)]
pub struct Sheet {
    pub name: Text,
    pub hidden: bool,
    pub columns: Vec<Columns>,
    /// Rows and columns that are not described are hidden.
    pub hides_rows: bool,
    pub hides_columns: bool,
    pub default_width: Option<Text>,
    /// Only those with a height of their own, or hidden.
    pub rows: Vec<Row>,
    /// Such as `A1:C1`.
    pub merges: Vec<Text>,
    /// Rows and columns that stay in place when the sheet scrolls.
    pub frozen: Option<(u32, u32)>,
    pub grid_lines: bool,
}

/// A name given to a cell, as written in the file.
#[derive(Clone, Debug)]
pub struct Name {
    pub name: Text,
    pub sheet: Option<u16>,
    pub formula: Text,
}

#[derive(Clone, Debug, Default)]
pub struct Old {
    pub sheets: Vec<Sheet>,
    /// In reading order. Some hold nothing but a style.
    pub cells: Vec<Cell>,
    pub names: Vec<Name>,
    pub styles: Option<Text>,
    pub theme: Option<Text>,
    /// How each style shows numbers.
    pub looks: Vec<Look>,
    /// Dates count from 1904, as in old files made on a Mac.
    pub from_1904: bool,
    pub macros: bool,
    pub links: bool,
    /// Pictures, charts, comments and other things that are not cells.
    pub extras: bool,
}

impl Old {
    pub fn read(file: &[u8]) -> Result<Self, Refusal> {
        let mut archive = Archive::open(file)?;
        let mut old = Old::default();
        for name in archive.names() {
            let holds = |piece: &[u8]| name.windows(piece.len()).any(|window| window.eq_ignore_ascii_case(piece));
            old.macros |= holds(b"vbaProject") || holds(b"macrosheets/");
            old.links |= holds(b"externalLinks/");
            old.extras |=
                [&b"drawings/"[..], b"charts/", b"media/", b"comments", b"pivotTables/"].into_iter().any(holds);
        }
        let main = find_main_part(&mut archive)?;
        let relations = Relations::of(&mut archive, &main)?;
        let mut part = |name: &[u8]| -> Result<Option<Text>, Refusal> { archive.read(name) };
        let outline = part(&main)?.ok_or(Reason::ArchiveDamaged)?;
        let ids = old.outline(&outline)?;
        let of_kind = |ending| relations.by_kind(ending).next().map(|relation| relation.target.clone());
        let strings = match of_kind(b"/sharedStrings") {
            Some(target) => read_shared_strings(&part(&target)?.ok_or(Reason::ArchiveDamaged)?)?,
            None => Vec::new(),
        };
        if let Some(target) = of_kind(b"/styles") {
            old.styles = part(&target)?;
        }
        if let Some(target) = of_kind(b"/theme") {
            old.theme = part(&target)?;
        }
        old.looks = old.styles.as_deref().and_then(|styles| read_looks(styles).ok()).unwrap_or_default();
        for (index, id) in ids.iter().enumerate() {
            let target = &relations.by_id(id).ok_or(Reason::ArchiveDamaged)?.target;
            let source = part(target)?.ok_or(Reason::ArchiveDamaged)?;
            let (sheet, cells) = (&mut old.sheets[index], &mut old.cells);
            SheetReader { reader: Reader::new(&source), index: index as u16, sheet, strings: &strings }.read(cells)?;
        }
        Ok(old)
    }

    /// The sheets and the names. Gives back the link to each sheet.
    fn outline(&mut self, source: &[u8]) -> Result<Vec<Text>, Refusal> {
        let mut reader = Reader::new(source);
        let mut ids = Vec::new();
        loop {
            match reader.event()? {
                Event::Open(element) if element.name == b"workbookPr" => self.from_1904 = element.flag(b"date1904"),
                Event::Open(element) if element.name == b"sheet" => {
                    let name = element.text(b"name")?.ok_or(Reason::XmlDamaged)?;
                    if self.sheets.iter().any(|other| other.name.eq_ignore_ascii_case(&name)) {
                        return Err(Refusal::new(Reason::DuplicatePart).found(&name));
                    }
                    let hidden = !matches!(element.attribute(b"state"), None | Some(b"visible"));
                    self.sheets.push(Sheet { name, hidden, grid_lines: true, ..Sheet::default() });
                    ids.push(element.relation_id().ok_or(Reason::XmlDamaged)?.to_vec());
                }
                Event::Open(element) if element.name == b"definedName" => {
                    let name = element.text(b"name")?.ok_or(Reason::XmlDamaged)?;
                    let sheet = element.number(b"localSheetId").map(|i| i as u16);
                    let formula = reader.text()?;
                    // `_xlnm.Print_Area` and other names a spreadsheet keeps for itself.
                    if !name.starts_with(b"_xlnm.") {
                        self.names.push(Name { name, sheet, formula });
                    }
                }
                Event::End if self.sheets.is_empty() => return Err(Reason::NotAWorkbook.into()),
                Event::End => return Ok(ids),
                _ => {}
            }
        }
    }

    pub fn look(&self, cell: &Cell) -> Look {
        cell.style.and_then(|style| self.looks.get(style as usize)).copied().unwrap_or(Look::Plain)
    }

    pub fn sheet_name(&self, at: Position) -> &[u8] {
        &self.sheets[at.sheet as usize].name
    }

    /// A refusal that points to a cell.
    pub fn refuse(&self, reason: Reason, at: Position) -> Refusal {
        Refusal::new(reason).at(self.sheet_name(at), at.row, at.column)
    }
}

impl Sheet {
    pub fn hides_row(&self, number: u32) -> bool {
        match self.rows.binary_search_by_key(&number, |row| row.number) {
            Ok(i) => self.rows[i].hidden || self.rows[i].height.is_none() && self.hides_rows,
            Err(_) => self.hides_rows,
        }
    }

    pub fn hides_column(&self, column: u32) -> bool {
        let mut groups = self.columns.iter().filter(|group| (group.first..=group.last).contains(&column)).peekable();
        match groups.peek() {
            None => self.hides_columns,
            Some(_) => groups.any(|group| group.hidden),
        }
    }

    /// The rows and columns of a merged area.
    pub fn area_of(merge: &[u8]) -> Option<[u32; 4]> {
        let colon = merge.iter().position(|c| *c == b':')?;
        let (first, last) = (parse_corner(&merge[..colon])?, parse_corner(&merge[colon + 1..])?);
        Some([first.row?.index, first.column?.index, last.row?.index, last.column?.index])
    }

    /// Whether a cell lies under a merged area, where only the first cell shows.
    pub fn covers(merge: &[u8], at: Position) -> bool {
        Self::area_of(merge).is_some_and(|[top, left, bottom, right]| {
            (top..=bottom).contains(&at.row)
                && (left..=right).contains(&at.column)
                && (at.row, at.column) != (top, left)
        })
    }
}

fn is_under(least: i64, size: Option<&[u8]>) -> bool {
    size.and_then(Number::parse).is_some_and(|size| size.less_than(Number::from_int(least)))
}

struct SheetReader<'a, 'b> {
    reader: Reader<'a>,
    index: u16,
    sheet: &'b mut Sheet,
    strings: &'b [Text],
}

/// Formulas written once and stretched over several cells, by number.
type Shared = Vec<(u32, Text, Position)>;

impl<'a> SheetReader<'a, '_> {
    fn read(&mut self, cells: &mut Vec<Cell>) -> Result<(), Refusal> {
        loop {
            match self.reader.event()? {
                // A sheet that only shows a chart has no cells.
                Event::Open(element) if element.name == b"worksheet" || element.name == b"sheetViews" => {}
                Event::Open(element) if element.name == b"sheetView" => {
                    self.sheet.grid_lines = element.attribute(b"showGridLines").is_none_or(|flag| flag != b"0");
                }
                Event::Open(element) if element.name == b"pane" => {
                    if element.attribute(b"state") == Some(b"frozen") {
                        let split = |name| element.number(name).unwrap_or(0);
                        self.sheet.frozen = Some((split(b"xSplit"), split(b"ySplit")));
                    }
                }
                Event::Open(element) if element.name == b"sheetFormatPr" => {
                    let height = element.attribute(b"defaultRowHeight");
                    let width = element.attribute(b"defaultColWidth");
                    self.sheet.hides_rows = element.flag(b"zeroHeight") || is_under(LEAST_HEIGHT, height);
                    self.sheet.hides_columns = is_under(LEAST_WIDTH, width);
                    self.sheet.default_width = width.filter(|_| !self.sheet.hides_columns).map(<[u8]>::to_vec);
                }
                Event::Open(element) if element.name == b"cols" || element.name == b"mergeCells" => {}
                Event::Open(element) if element.name == b"col" => {
                    let width = element.attribute(b"width");
                    let hidden = element.flag(b"hidden") || is_under(LEAST_WIDTH, width);
                    if let (Some(first), Some(last)) = (element.number(b"min"), element.number(b"max")) {
                        let width = width.filter(|_| !is_under(LEAST_WIDTH, width)).map(<[u8]>::to_vec);
                        let style = element.number(b"style");
                        self.sheet.columns.push(Columns { first, last, width, style, hidden });
                    }
                }
                Event::Open(element) if element.name == b"mergeCell" => {
                    self.sheet.merges.extend(element.attribute(b"ref").map(<[u8]>::to_vec));
                }
                Event::Open(element) if element.name == b"sheetData" => self.rows(cells)?,
                Event::Open(_) => self.reader.skip()?,
                Event::End => return Ok(()),
                _ => {}
            }
        }
    }

    fn child(&mut self, parent: &[u8]) -> Result<Option<Element<'a>>, Refusal> {
        loop {
            match self.reader.event()? {
                Event::Open(element) => return Ok(Some(element)),
                Event::Close(name) if name == parent => return Ok(None),
                Event::End => return Err(Reason::XmlDamaged.into()),
                _ => {}
            }
        }
    }

    fn rows(&mut self, cells: &mut Vec<Cell>) -> Result<(), Refusal> {
        let mut shared = Shared::new();
        let mut last = 0;
        while let Some(element) = self.child(b"sheetData")? {
            let number = element.number(b"r").unwrap_or(last + 1);
            if element.name != b"row" || number <= last {
                return Err(Refusal::new(Reason::XmlDamaged).in_sheet(&self.sheet.name));
            }
            last = number;
            let height = element.attribute(b"ht");
            let hidden = element.flag(b"hidden") || is_under(LEAST_HEIGHT, height);
            if height.is_some() || hidden {
                let height = height.filter(|_| !is_under(LEAST_HEIGHT, height)).map(<[u8]>::to_vec);
                self.sheet.rows.push(Row { number, height, hidden });
            }
            let mut column = 0;
            while let Some(element) = self.child(b"row")? {
                if element.name != b"c" {
                    self.reader.skip()?;
                    continue;
                }
                let named = element.attribute(b"r").and_then(parse_corner).and_then(|corner| corner.column);
                let next = named.map_or(column + 1, |column| column.index);
                if next <= column {
                    return Err(Refusal::new(Reason::XmlDamaged).in_sheet(&self.sheet.name));
                }
                column = next;
                let at = Position { sheet: self.index, row: number, column };
                let cell = self.cell(&element, at, &mut shared)?;
                if cell.formula.is_some() || !cell.stored.is_empty() || cell.style.is_some() {
                    cells.push(cell);
                }
            }
        }
        Ok(())
    }

    fn cell(&mut self, element: &Element, at: Position, shared: &mut Shared) -> Result<Cell, Refusal> {
        let kind = element.attribute(b"t").unwrap_or(b"n");
        let mut cell = Cell { at, style: element.number(b"s"), formula: None, stored: Value::Empty, strange: None };
        while let Some(element) = self.child(b"c")? {
            match element.name {
                b"f" => self.formula(&element, &mut cell, shared)?,
                b"v" => {
                    let text = self.reader.text()?;
                    cell.stored = self.value(kind, &text, &mut cell.strange);
                }
                b"is" => cell.stored = Value::Text(rich_text(&mut self.reader, b"is")?),
                _ => self.reader.skip()?,
            }
        }
        Ok(cell)
    }

    fn formula(&mut self, element: &Element, cell: &mut Cell, shared: &mut Shared) -> Result<(), Refusal> {
        let kind = element.attribute(b"t").unwrap_or(b"normal");
        let id = element.number(b"si").unwrap_or(u32::MAX);
        let text = self.reader.text()?;
        let known = shared.iter().position(|(other, ..)| *other == id);
        cell.formula = Some(match (kind, known) {
            (b"shared", Some(i)) if text.is_empty() => {
                let (_, first, origin) = &shared[i];
                let (down, right) =
                    (cell.at.row as i64 - origin.row as i64, cell.at.column as i64 - origin.column as i64);
                copy_to(first, down, right).unwrap_or_else(|| {
                    cell.strange = Some(Reason::UnsupportedFormula);
                    first.clone()
                })
            }
            (b"shared", None) if !text.is_empty() => {
                shared.push((id, text.clone(), cell.at));
                text
            }
            (b"normal" | b"shared", _) if !text.is_empty() => text,
            _ => {
                // A formula over a whole area, or a "what if" table.
                cell.strange = Some(Reason::UnsupportedFormula);
                text
            }
        });
        Ok(())
    }

    fn value(&self, kind: &[u8], text: &[u8], strange: &mut Option<Reason>) -> Value {
        let trimmed = text.trim_ascii();
        let shared = |text| self.strings.get(engine::package::xml::parse_u32(text)? as usize).cloned();
        match kind {
            b"str" => Value::Text(text.to_vec()),
            _ if trimmed.is_empty() => Value::Empty,
            b"n" => Number::parse(trimmed).map_or_else(
                || {
                    *strange = Some(Reason::NumberOutOfRange);
                    Value::Text(text.to_vec())
                },
                Value::Number,
            ),
            b"s" => shared(trimmed).map_or(Value::Empty, Value::Text),
            b"b" => Value::Bool(trimmed == b"1" || trimmed == b"true"),
            b"e" => Error::parse(trimmed).map_or(Value::Text(text.to_vec()), Value::Error),
            _ => Value::Text(text.to_vec()),
        }
    }
}

/// What the styles of a workbook do to numbers.
fn read_looks(source: &[u8]) -> Result<Vec<Look>, Refusal> {
    let mut reader = Reader::new(source);
    let mut formats: Vec<(u32, Look)> = Vec::new();
    let mut looks = Vec::new();
    let mut in_cells = false;
    loop {
        match reader.event()? {
            Event::Open(element) if element.name == b"numFmt" => {
                let code = element.text(b"formatCode")?.unwrap_or_default();
                formats.extend(element.number(b"numFmtId").map(|id| (id, look_of(&code))));
            }
            Event::Open(element) if element.name == b"cellXfs" => in_cells = true,
            Event::Close(b"cellXfs") => return Ok(looks),
            Event::Open(element) if in_cells && element.name == b"xf" => {
                let id = element.number(b"numFmtId").unwrap_or(0);
                looks.push(match formats.iter().find(|(known, _)| *known == id) {
                    Some((_, look)) => *look,
                    None if id == 9 || id == 10 => Look::Percent,
                    None if (14..=22).contains(&id) || (45..=47).contains(&id) => Look::Date,
                    None => Look::Plain,
                });
            }
            Event::End => return Ok(looks),
            _ => {}
        }
    }
}

/// `0.0%` is a percentage, `dd/mm/yyyy` a date. Quoted text and `[colours]` do not count.
fn look_of(code: &[u8]) -> Look {
    let mut until = None;
    let mut look = Look::Plain;
    let mut escaped = false;
    for c in code {
        match (until, c) {
            _ if core::mem::take(&mut escaped) => {}
            (Some(end), c) if *c == end => until = None,
            (Some(_), _) => {}
            (None, b'\\' | b'_' | b'*') => escaped = true,
            (None, b'"') => until = Some(b'"'),
            (None, b'[') => until = Some(b']'),
            (None, b'%') => return Look::Percent,
            (None, b'y' | b'Y' | b'd' | b'D' | b'm' | b'M' | b'h' | b'H') => look = Look::Date,
            (None, b';') => break,
            _ => {}
        }
    }
    look
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn knows_dates_and_percentages() {
        for (code, look) in [
            (&b"0.0%"[..], Look::Percent),
            (b"dd/mm/yyyy", Look::Date),
            (b"[$-409]d\\-mmm;@", Look::Date),
            (b"#,##0.00\\ \"day\"", Look::Plain),
            (b"_-[$\xe2\x82\xac-2]* #,##0.00_-", Look::Plain),
            (b"[Red]0", Look::Plain),
            (b"General", Look::Plain),
        ] {
            assert_eq!(look_of(code), look, "{}", core::str::from_utf8(code).unwrap());
        }
    }
}
