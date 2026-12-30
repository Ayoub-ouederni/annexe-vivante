//! From the parts of an .xlsx file to a list of cells.
//!
//! The functions that run for every cell are kept apart from each other: inside a contract,
//! a call pays for the whole body of the function, and a loop for its whole body each turn.

use crate::formula::token::{copy_to, parse_corner};
use crate::formula::Names;
use crate::limits::{self, price};
use crate::number::Number;
use crate::package::xml::{Element, Event, Reader};
use crate::package::{xml, Archive};
use crate::refusal::{Position, Reason, Refusal, Text};
use crate::value::{Error, Value};
use alloc::vec::Vec;
use core::ops::RangeInclusive;

/// Under this height, in points, no text can be read.
const LEAST_HEIGHT: i64 = 6;

/// A cell as the file describes it.
#[derive(Clone, Debug, PartialEq)]
pub struct SourceCell {
    pub at: Position,
    /// Without the leading `=`.
    pub formula: Option<Text>,
    /// The typed value, or the result the spreadsheet computed last.
    pub stored: Value,
}

#[derive(Clone, Debug)]
pub struct Workbook {
    pub names: Names,
    /// In reading order: sheet, row, column.
    pub cells: Vec<SourceCell>,
    /// The work spent so far, and what understanding the formulas will take.
    pub work: u32,
}

impl Workbook {
    pub fn read(file: &[u8]) -> Result<Self, Refusal> {
        let mut archive = Archive::open(file)?;
        refuse_unwanted_parts(&archive)?;
        let main = find_main_part(&mut archive)?;
        let relations = Relations::of(&mut archive, &main)?;
        let outline = read_outline(&required(&mut archive, &main)?)?;
        let strings = match relations.by_kind(b"/sharedStrings").next() {
            Some(relation) => read_shared_strings(&required(&mut archive, &relation.target)?)?,
            None => Vec::new(),
        };
        let mut workbook = Workbook { names: outline.names, cells: Vec::new(), work: 0 };
        let mut allowance = Allowance { text: limits::TEXT_BYTES, merges: limits::MERGES, work: 0, most: 0 };
        allowance.work = workbook.names.count() * price::DEFINED_NAME;
        for (sheet, id) in outline.relation_ids.iter().enumerate() {
            let relation = relations.by_id(id).ok_or(Reason::ArchiveDamaged)?;
            let part = required(&mut archive, &relation.target)?;
            let name = workbook.names.sheets[sheet].clone();
            allowance.most = (limits::WORK - archive.work()) as usize;
            SheetReader {
                reader: Reader::new(&part),
                sheet: sheet as u16,
                name: &name,
                strings: &strings,
                allowance: &mut allowance,
            }
            .read_into(&mut workbook.cells)?;
        }
        workbook.work = archive.work() + allowance.work as u32;
        Ok(workbook)
    }

    pub fn sheet_name(&self, at: Position) -> &[u8] {
        &self.names.sheets[at.sheet as usize]
    }

    /// A refusal that points to a cell.
    pub fn refuse(&self, reason: Reason, at: Position) -> Refusal {
        Refusal::new(reason).at(self.sheet_name(at), at.row, at.column)
    }
}

/// The parts of the file that hold the sheets, in order.
#[cfg(feature = "tools")]
pub fn sheet_parts(file: &[u8]) -> Result<Vec<Text>, Refusal> {
    let mut archive = Archive::open(file)?;
    let main = find_main_part(&mut archive)?;
    let relations = Relations::of(&mut archive, &main)?;
    let outline = read_outline(&required(&mut archive, &main)?)?;
    let part = |id: &Text| relations.by_id(id).map(|relation| relation.target.clone());
    outline.relation_ids.iter().map(|id| part(id).ok_or(Reason::ArchiveDamaged.into())).collect()
}

fn contains(text: &[u8], piece: &[u8]) -> bool {
    text.windows(piece.len()).any(|window| window.eq_ignore_ascii_case(piece))
}

fn refuse_unwanted_parts(archive: &Archive) -> Result<(), Refusal> {
    for name in archive.names() {
        if contains(name, b"vbaProject") || contains(name, b"macrosheets/") {
            return Err(Reason::MacrosInside.into());
        }
        if contains(name, b"externalLinks/") {
            return Err(Reason::LinkedWorkbook.into());
        }
    }
    Ok(())
}

fn required(archive: &mut Archive, name: &[u8]) -> Result<Text, Refusal> {
    archive.read(name)?.ok_or_else(|| Refusal::new(Reason::ArchiveDamaged).found(name))
}

pub struct Relation {
    pub id: Text,
    pub kind: Text,
    pub target: Text,
}

/// How one part of the file points to the others.
pub struct Relations(Vec<Relation>);

impl Relations {
    /// The relations of a part, or of the whole package when `part` is empty.
    pub fn of(archive: &mut Archive, part: &[u8]) -> Result<Self, Refusal> {
        let slash = part.iter().rposition(|c| *c == b'/').map_or(0, |i| i + 1);
        let (folder, name) = part.split_at(slash);
        let file = [folder, b"_rels/", name, b".rels"].concat();
        let source = archive.read(&file)?.ok_or(Reason::NotAWorkbook)?;
        let mut reader = Reader::new(&source);
        let mut relations: Vec<Relation> = Vec::new();
        loop {
            match reader.event()? {
                Event::Open(element) if element.name == b"Relationship" => {
                    if element.attribute(b"TargetMode") == Some(b"External") {
                        continue;
                    }
                    let id = element.text(b"Id")?.ok_or(Reason::XmlDamaged)?;
                    if relations.len() == limits::RELATIONS || id.len() > limits::NAME_BYTES {
                        return Err(Refusal::new(Reason::FileTooLarge).found(&file));
                    }
                    if relations.iter().any(|other| other.id == id) {
                        return Err(Refusal::new(Reason::DuplicatePart).found(&id));
                    }
                    relations.push(Relation {
                        id,
                        kind: element.text(b"Type")?.ok_or(Reason::XmlDamaged)?,
                        target: resolve(folder, &element.text(b"Target")?.ok_or(Reason::XmlDamaged)?),
                    });
                }
                Event::End => return Ok(Relations(relations)),
                _ => {}
            }
        }
    }

    pub fn by_kind<'a>(&'a self, ending: &'a [u8]) -> impl Iterator<Item = &'a Relation> {
        self.0.iter().filter(move |relation| relation.kind.ends_with(ending))
    }

    pub fn by_id(&self, id: &[u8]) -> Option<&Relation> {
        self.0.iter().find(|relation| relation.id == id)
    }
}

/// `worksheets/sheet1.xml` seen from `xl/` is `xl/worksheets/sheet1.xml`.
fn resolve(folder: &[u8], target: &[u8]) -> Text {
    if let Some(absolute) = target.strip_prefix(b"/") {
        return absolute.to_vec();
    }
    let mut path = folder.to_vec();
    let mut rest = target;
    loop {
        if let Some(tail) = rest.strip_prefix(b"./") {
            rest = tail;
        } else if let Some(tail) = rest.strip_prefix(b"../") {
            path.pop();
            while path.last().is_some_and(|c| *c != b'/') {
                path.pop();
            }
            rest = tail;
        } else {
            path.extend_from_slice(rest);
            return path;
        }
    }
}

pub fn find_main_part(archive: &mut Archive) -> Result<Text, Refusal> {
    let relations = Relations::of(archive, b"")?;
    let mut mains = relations.by_kind(b"/officeDocument");
    match (mains.next(), mains.next()) {
        (Some(main), None) => Ok(main.target.clone()),
        (Some(_), Some(_)) => Err(Reason::DuplicatePart.into()),
        (None, _) => Err(Reason::NotAWorkbook.into()),
    }
}

/// What `workbook.xml` says: the sheets in order, and the names given to cells.
#[derive(Default)]
struct Outline {
    names: Names,
    relation_ids: Vec<Text>,
}

#[inline(never)]
fn read_outline(source: &[u8]) -> Result<Outline, Refusal> {
    let mut reader = Reader::new(source);
    let mut outline = Outline::default();
    loop {
        match reader.event()? {
            Event::Open(element) if element.name == b"sheet" => {
                let name = element.text(b"name")?.ok_or(Reason::XmlDamaged)?;
                if !matches!(element.attribute(b"state"), None | Some(b"visible")) {
                    return Err(Refusal::new(Reason::HiddenSheet).in_sheet(&name));
                }
                if outline.names.sheets.iter().any(|other| other.eq_ignore_ascii_case(&name)) {
                    return Err(Refusal::new(Reason::DuplicatePart).found(&name));
                }
                if outline.names.sheets.len() == limits::SHEETS {
                    return Err(Reason::FileTooLarge.into());
                }
                outline.names.sheets.push(name);
                outline.relation_ids.push(element.relation_id().ok_or(Reason::XmlDamaged)?.to_vec());
            }
            Event::Open(element) if element.name == b"definedName" => {
                let name = element.text(b"name")?.ok_or(Reason::XmlDamaged)?;
                let sheet = element.number(b"localSheetId").map(|i| i as u16);
                let formula = reader.text()?;
                // `_xlnm.Print_Area` and other names a spreadsheet keeps for itself.
                if !name.starts_with(b"_xlnm.") && !outline.names.define(&name, sheet, &formula) {
                    return Err(Refusal::new(Reason::BadNames).found(&name));
                }
            }
            Event::End if outline.names.sheets.is_empty() => return Err(Reason::NotAWorkbook.into()),
            Event::End => return Ok(outline),
            _ => {}
        }
    }
}

/// Texts used by several cells are stored once, in a part of their own.
#[inline(never)]
pub fn read_shared_strings(source: &[u8]) -> Result<Vec<Text>, Refusal> {
    let mut reader = Reader::new(source);
    let mut strings = Vec::new();
    loop {
        match reader.event()? {
            Event::Open(element) if element.name == b"si" => strings.push(rich_text(&mut reader, b"si")?),
            Event::End => return Ok(strings),
            _ => {}
        }
    }
}

/// The text of an `<si>` or `<is>` element: its `<t>` pieces, without the pronunciation guides.
#[inline(never)]
pub fn rich_text(reader: &mut Reader, end: &[u8]) -> Result<Text, Refusal> {
    let mut text = Text::new();
    loop {
        match reader.event()? {
            Event::Open(element) if element.name == b"t" => text.extend(reader.text()?),
            Event::Open(element) if element.name == b"rPh" => reader.skip()?,
            Event::Close(name) if name == end => return Ok(text),
            Event::End => return Err(Reason::XmlDamaged.into()),
            _ => {}
        }
    }
}

/// A formula written once and stretched over several cells.
type Shared = Vec<Option<(Text, Position)>>;

/// What the sheets still to read may use.
struct Allowance {
    text: usize,
    merges: usize,
    /// The work of the cells already read, and the most it can be.
    work: usize,
    most: usize,
}

struct SheetReader<'a> {
    reader: Reader<'a>,
    sheet: u16,
    name: &'a [u8],
    strings: &'a [Text],
    allowance: &'a mut Allowance,
}

impl<'a> SheetReader<'a> {
    fn refuse(&self, reason: Reason, row: u32, column: u32) -> Refusal {
        Refusal::new(reason).at(self.name, row, column)
    }

    #[inline(never)]
    fn spend(&mut self, work: usize, at: Position) -> Result<(), Refusal> {
        self.allowance.work += work;
        match self.allowance.work > self.allowance.most {
            true => Err(self.refuse(Reason::TooMuchWork, at.row, at.column)),
            false => Ok(()),
        }
    }

    fn read_into(&mut self, cells: &mut Vec<SourceCell>) -> Result<(), Refusal> {
        let mut hiding = Hiding::default();
        let first_cell = cells.len();
        let (mut root, mut read, mut described) = (true, false, false);
        loop {
            match self.reader.event()? {
                Event::Open(element) if root => {
                    root = false;
                    if element.name != b"worksheet" {
                        // A sheet that only shows a chart.
                        return Ok(());
                    }
                }
                // Always before the columns, and once.
                Event::Open(element) if element.name == b"sheetFormatPr" && !described => {
                    described = true;
                    hiding.other_rows =
                        element.flag(b"zeroHeight") || is_under(LEAST_HEIGHT, element.attribute(b"defaultRowHeight"));
                    hiding.other_columns = is_under(1, element.attribute(b"defaultColWidth"));
                }
                Event::Open(element) if element.name == b"cols" => described = true,
                Event::Open(element) if element.name == b"sheetFormatPr" => {
                    return Err(Refusal::new(Reason::XmlDamaged).in_sheet(self.name));
                }
                Event::Open(element) if element.name == b"col" => {
                    let range = element.number(b"min").zip(element.number(b"max")).ok_or(Reason::XmlDamaged)?;
                    let hidden = element.flag(b"hidden") || is_under(1, element.attribute(b"width"));
                    if !hiding.add_columns(range.0..=range.1, hidden) {
                        return Err(Refusal::new(Reason::FileTooLarge).in_sheet(self.name));
                    }
                }
                Event::Open(element) if element.name == b"sheetData" => {
                    if core::mem::replace(&mut read, true) {
                        return Err(Refusal::new(Reason::XmlDamaged).in_sheet(self.name));
                    }
                    // Here, a cell that Excel would ignore is a trap.
                    self.reader.strict = true;
                    self.rows(cells, &hiding)?;
                    self.reader.strict = false;
                }
                Event::Open(element) if element.name == b"mergeCells" => {}
                Event::Open(element) if element.name == b"mergeCell" => self.merge(&element, &cells[first_cell..])?,
                Event::Open(_) => self.reader.skip()?,
                Event::End => return Ok(()),
                _ => {}
            }
        }
    }

    /// Only the first cell of a merged area is visible. The others must hold nothing.
    #[inline(never)]
    fn merge(&mut self, element: &Element, cells: &[SourceCell]) -> Result<(), Refusal> {
        let corners = || {
            let area = element.attribute(b"ref")?;
            let colon = area.iter().position(|c| *c == b':')?;
            let (first, last) = (parse_corner(&area[..colon])?, parse_corner(&area[colon + 1..])?);
            Some((first.row?.index..=last.row?.index, first.column?.index..=last.column?.index))
        };
        let (rows, columns) = corners().ok_or_else(|| Refusal::new(Reason::XmlDamaged).in_sheet(self.name))?;
        let covered = |at: Position| {
            rows.contains(&at.row)
                && columns.contains(&at.column)
                && (at.row, at.column) != (*rows.start(), *columns.start())
        };
        let first = cells.partition_point(|cell| cell.at.row < *rows.start());
        let last = cells.partition_point(|cell| cell.at.row <= *rows.end());
        let nearby = cells.get(first..last).unwrap_or_default();
        let left = self.allowance.merges.checked_sub(1 + nearby.len());
        self.allowance.merges = left.ok_or_else(|| Refusal::new(Reason::TooMuchWork).in_sheet(self.name))?;
        match nearby.iter().find(|cell| covered(cell.at)) {
            Some(cell) => Err(self.refuse(Reason::HiddenByMerge, cell.at.row, cell.at.column)),
            None => Ok(()),
        }
    }

    #[inline(never)]
    fn rows(&mut self, cells: &mut Vec<SourceCell>, hiding: &Hiding) -> Result<(), Refusal> {
        let mut shared: Shared = Vec::new();
        let mut last = 0;
        while let Some(element) = self.child(b"sheetData")? {
            if element.name == b"row" {
                last = self.row(&element, last, cells, hiding, &mut shared)?;
            } else {
                self.reader.skip()?;
            }
        }
        Ok(())
    }

    /// The next element inside `parent`, or `None` at the end of it.
    #[inline(never)]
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

    /// Reads a row and gives back its number.
    #[inline(never)]
    fn row(
        &mut self,
        element: &Element,
        last: u32,
        cells: &mut Vec<SourceCell>,
        hiding: &Hiding,
        shared: &mut Shared,
    ) -> Result<u32, Refusal> {
        let row = match element.attribute(b"r") {
            Some(number) => xml::parse_u32(number).ok_or(Reason::XmlDamaged)?,
            None => last + 1,
        };
        if row <= last || row > limits::ROWS {
            return Err(Refusal::new(Reason::XmlDamaged).in_sheet(self.name));
        }
        let first_cell = cells.len();
        let mut last_column = 0;
        while let Some(element) = self.child(b"row")? {
            if element.name == b"c" {
                last_column = self.cell(&element, row, last_column, cells, shared)?;
            } else {
                self.reader.skip()?;
            }
        }
        let height = element.attribute(b"ht");
        let hidden = element.flag(b"hidden") || is_under(LEAST_HEIGHT, height) || height.is_none() && hiding.other_rows;
        if let Some(cell) = cells.get(first_cell).filter(|_| hidden) {
            return Err(self.refuse(Reason::HiddenRow, row, cell.at.column));
        }
        if let Some(cell) = cells.iter().skip(first_cell).find(|cell| hiding.hides_column(cell.at.column)) {
            return Err(self.refuse(Reason::HiddenColumn, row, cell.at.column));
        }
        Ok(row)
    }

    /// Reads a cell and gives back its column.
    #[inline(never)]
    fn cell(
        &mut self,
        element: &Element,
        row: u32,
        last: u32,
        cells: &mut Vec<SourceCell>,
        shared: &mut Shared,
    ) -> Result<u32, Refusal> {
        let [name, kind] = element.pair(*b"rt");
        let column = match name {
            Some(name) => column_in_row(name, row).ok_or(Reason::XmlDamaged)?,
            None => last + 1,
        };
        if column <= last || column > limits::COLUMNS {
            return Err(self.refuse(Reason::XmlDamaged, row, column));
        }
        let at = Position { sheet: self.sheet, row, column };
        let kind = kind.unwrap_or(b"n");
        let mut cell = SourceCell { at, formula: None, stored: Value::Empty };
        if let Some(text) = self.reader.lone_child(b"c", b"<v>", b"</v></c>") {
            cell.stored = self.value(kind, text, at)?;
        } else {
            self.cell_parts(kind, &mut cell, shared)?;
        }
        if cell.formula.is_some() || cell.stored != Value::Empty {
            self.keep(cell, cells)?;
        }
        Ok(column)
    }

    #[inline(never)]
    fn keep(&mut self, cell: SourceCell, cells: &mut Vec<SourceCell>) -> Result<(), Refusal> {
        let text = match &cell.stored {
            Value::Text(text) => text.len(),
            _ => 0,
        };
        let formula = cell.formula.as_ref().map(Text::len);
        self.spend(price::CELL + formula.map_or(0, |bytes| price::FORMULA + bytes * price::FORMULA_BYTE), cell.at)?;
        let used = text + formula.unwrap_or(0);
        let reason = match self.allowance.text.checked_sub(used) {
            Some(left) if cells.len() < limits::CELLS => {
                self.allowance.text = left;
                cells.push(cell);
                return Ok(());
            }
            Some(_) => Reason::TooManyCells,
            None => Reason::FileTooLarge,
        };
        Err(self.refuse(reason, cell.at.row, cell.at.column))
    }

    /// The elements of a cell: its formula, its result or its text. Each comes once.
    #[inline(never)]
    fn cell_parts(&mut self, kind: &[u8], cell: &mut SourceCell, shared: &mut Shared) -> Result<(), Refusal> {
        while let Some(element) = self.child(b"c")? {
            match element.name {
                b"f" if cell.formula.is_none() => cell.formula = Some(self.formula(&element, cell.at, shared)?),
                b"v" if cell.stored.is_empty() => {
                    let text = self.reader.text()?;
                    cell.stored = self.value(kind, &text, cell.at)?;
                }
                b"is" if cell.stored.is_empty() => cell.stored = Value::Text(rich_text(&mut self.reader, b"is")?),
                b"f" | b"v" | b"is" => return Err(self.refuse(Reason::XmlDamaged, cell.at.row, cell.at.column)),
                _ => self.reader.skip()?,
            }
        }
        Ok(())
    }

    #[inline(never)]
    fn formula(&mut self, element: &Element, at: Position, shared: &mut Shared) -> Result<Text, Refusal> {
        let kind = element.attribute(b"t").unwrap_or(b"normal");
        let id = element.number(b"si").map(|id| id as usize);
        let text = self.reader.text()?;
        let refuse = |reason| Refusal::new(reason).at(self.name, at.row, at.column);
        match kind {
            b"normal" => Ok(text),
            b"shared" => {
                let id = id.filter(|id| *id < limits::CELLS).ok_or_else(|| refuse(Reason::XmlDamaged))?;
                if shared.len() <= id {
                    shared.resize(id + 1, None);
                }
                if !text.is_empty() {
                    if shared[id].is_none() {
                        shared[id] = Some((text.clone(), at));
                    }
                    return Ok(text);
                }
                let (first, origin) = shared[id].as_ref().ok_or_else(|| refuse(Reason::XmlDamaged))?;
                self.spend(first.len() * price::COPIED_BYTE, at)?;
                let (down, right) = (at.row as i64 - origin.row as i64, at.column as i64 - origin.column as i64);
                copy_to(first, down, right).ok_or_else(|| refuse(Reason::UnsupportedFormula).found(first))
            }
            // Formulas over whole areas and "what if" tables.
            _ => Err(refuse(Reason::UnsupportedFormula).found(&text)),
        }
    }

    #[inline(never)]
    fn value(&self, kind: &[u8], text: &[u8], at: Position) -> Result<Value, Refusal> {
        if kind == b"n" && !text.is_empty() {
            return match Number::parse(text.trim_ascii()) {
                Some(number) => Ok(Value::Number(number)),
                None => Err(self.refuse(Reason::NumberOutOfRange, at.row, at.column).found(text)),
            };
        }
        self.other_value(kind, text).ok_or_else(|| self.refuse(Reason::XmlDamaged, at.row, at.column))
    }

    #[inline(never)]
    fn other_value(&self, kind: &[u8], text: &[u8]) -> Option<Value> {
        Some(match kind {
            b"str" => Value::Text(text.to_vec()),
            _ if text.is_empty() => Value::Empty,
            b"s" => Value::Text(self.strings.get(xml::parse_u32(text.trim_ascii())? as usize)?.clone()),
            b"b" => Value::Bool(text == b"1" || text == b"true"),
            b"e" => Value::Error(Error::parse(text)?),
            b"inlineStr" | b"d" => Value::Text(text.to_vec()),
            _ => return None,
        })
    }
}

/// The column of `B9`, provided the row is the expected one.
#[inline(never)]
fn column_in_row(name: &[u8], row: u32) -> Option<u32> {
    let corner = parse_corner(name)?;
    (corner.row?.index == row).then_some(corner.column?.index)
}

/// The rows and columns of a sheet that do not show.
#[derive(Default)]
struct Hiding {
    hidden: Vec<RangeInclusive<u32>>,
    /// Only kept when the other columns are hidden.
    shown: Vec<RangeInclusive<u32>>,
    /// Whether the rows and the columns without a description are hidden.
    other_rows: bool,
    other_columns: bool,
}

impl Hiding {
    /// `false` if there are too many groups to look at for each cell.
    fn add_columns(&mut self, columns: RangeInclusive<u32>, hidden: bool) -> bool {
        let list = if hidden { &mut self.hidden } else { &mut self.shown };
        if hidden || self.other_columns {
            list.push(columns);
        }
        list.len() <= limits::COLUMN_GROUPS
    }

    fn hides_column(&self, column: u32) -> bool {
        let among = |list: &[RangeInclusive<u32>]| list.iter().any(|columns| columns.contains(&column));
        among(&self.hidden) || self.other_columns && !among(&self.shown)
    }
}

/// Whether a height in points, or a width in characters, is too small to show anything.
#[inline(never)]
fn is_under(least: i64, size: Option<&[u8]>) -> bool {
    size.is_some_and(|text| Number::parse(text).is_none_or(|size| size.less_than(Number::from_int(least))))
}
