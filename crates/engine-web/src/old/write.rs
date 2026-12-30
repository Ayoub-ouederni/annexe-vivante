//! Writes the new workbook: an ordinary .xlsx, that opens in any spreadsheet.
//!
//! The old styles are kept as they were, and ours are added after them, so a cell keeps the
//! number of its style. Pictures, charts, comments and links stay behind.

use super::adopt::New;
use super::read::{Name, Old, Sheet};
use alloc::string::{String, ToString};
use alloc::{format, vec, vec::Vec};
use engine::package::pack_small;
use engine::package::xml::{Event, Reader};
use engine::refusal::{cell_name, Refusal, Text};
use engine::value::Value;

/// How a cell looks.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Look {
    /// The style it had in the old file.
    Old(u32),
    Title,
    Note,
    Label,
    Text,
    Header,
    Total,
    Money,
    Due,
    Address,
}

/// Ours, in the order they are added to the styles.
const OURS: [Look; 9] = [
    Look::Title,
    Look::Note,
    Look::Label,
    Look::Text,
    Look::Header,
    Look::Total,
    Look::Money,
    Look::Due,
    Look::Address,
];
const FONTS: &str = concat!(
    r#"<font><b/><sz val="16"/><color rgb="FF14241D"/><name val="Calibri"/></font>"#,
    r#"<font><sz val="10"/><color rgb="FF5B6B62"/><name val="Calibri"/></font>"#,
    r#"<font><b/><sz val="11"/><color rgb="FF14241D"/><name val="Calibri"/></font>"#,
    r#"<font><sz val="11"/><color rgb="FF14241D"/><name val="Calibri"/></font>"#,
    r#"<font><b/><sz val="11"/><color rgb="FFFFFFFF"/><name val="Calibri"/></font>"#,
);
const FILLS: &str = concat!(
    r#"<fill><patternFill patternType="solid"><fgColor rgb="FF1D4B3A"/></patternFill></fill>"#,
    r#"<fill><patternFill patternType="solid"><fgColor rgb="FFFFEEA0"/></patternFill></fill>"#,
    r#"<fill><patternFill patternType="solid"><fgColor rgb="FFE0EFE2"/></patternFill></fill>"#,
);
/// `#,##0.00`, in every spreadsheet.
const MONEY: u32 = 4;

pub struct Page<'a> {
    pub name: &'a [u8],
    /// Absent for the sheet we add.
    pub sheet: Option<&'a Sheet>,
    /// In reading order.
    pub cells: Vec<&'a New>,
}

pub fn write(old: &Old, pages: &[Page], names: &[Name]) -> Text {
    let (styles, first_look) = match old.styles.as_deref().and_then(|styles| with_ours(styles).ok().flatten()) {
        Some(found) => found,
        None => with_ours(NO_STYLES.as_bytes()).ok().flatten().unwrap_or_default(),
    };
    let keeps_old_styles = first_look > 1;
    let mut strings = Strings::default();
    let mut parts: Vec<(String, Text)> = Vec::new();
    for (i, page) in pages.iter().enumerate() {
        let look = |look: Look| match look {
            Look::Old(style) => (keeps_old_styles && style < first_look).then_some(style),
            ours => OURS.iter().position(|other| *other == ours).map(|place| first_look + place as u32),
        };
        parts.push((format!("xl/worksheets/sheet{}.xml", i + 1), sheet_xml(page, &look, &mut strings)));
    }
    parts.push(("xl/sharedStrings.xml".into(), strings.xml()));
    parts.push(("xl/styles.xml".into(), styles));
    if let Some(theme) = &old.theme {
        parts.push(("xl/theme/theme1.xml".into(), theme.clone()));
    }
    parts.push(("xl/workbook.xml".into(), workbook_xml(old, pages, names)));
    let links = relations(parts.iter().filter(|(name, _)| name != "xl/workbook.xml").map(|(name, _)| name.as_str()));
    parts.push(("xl/_rels/workbook.xml.rels".into(), links));
    let types = content_types(parts.iter().map(|(name, _)| name.as_str()));
    let mut all = vec![("[Content_Types].xml".to_string(), types), ("_rels/.rels".into(), ROOT.as_bytes().to_vec())];
    all.append(&mut parts);
    let all: Vec<(&[u8], &[u8])> = all.iter().map(|(name, content)| (name.as_bytes(), content.as_slice())).collect();
    pack_small(&all, |content| miniz_oxide::deflate::compress_to_vec(content, 9))
}

const DECLARATION: &str = r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>"#;
const MAIN: &str = "http://schemas.openxmlformats.org/spreadsheetml/2006/main";
const LINKS: &str = "http://schemas.openxmlformats.org/officeDocument/2006/relationships";
const ROOT: &str = concat!(
    r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>"#,
    r#"<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships">"#,
    r#"<Relationship Id="rId1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/officeDocument" "#,
    r#"Target="xl/workbook.xml"/></Relationships>"#,
);
const NO_STYLES: &str = concat!(
    r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>"#,
    r#"<styleSheet xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main">"#,
    r#"<fonts count="1"><font><sz val="11"/><name val="Calibri"/></font></fonts>"#,
    r#"<fills count="2"><fill><patternFill patternType="none"/></fill><fill><patternFill patternType="gray125"/></fill></fills>"#,
    r#"<borders count="1"><border><left/><right/><top/><bottom/><diagonal/></border></borders>"#,
    r#"<cellStyleXfs count="1"><xf numFmtId="0" fontId="0" fillId="0" borderId="0"/></cellStyleXfs>"#,
    r#"<cellXfs count="1"><xf numFmtId="0" fontId="0" fillId="0" borderId="0" xfId="0"/></cellXfs>"#,
    r#"<cellStyles count="1"><cellStyle name="Normal" xfId="0" builtinId="0"/></cellStyles></styleSheet>"#,
);

/// The kind of a part, for the two lists that name them all.
fn kind_of(name: &str) -> (&'static str, &'static str) {
    match name {
        "xl/workbook.xml" => ("officeDocument", "sheet.main"),
        "xl/sharedStrings.xml" => ("sharedStrings", "sharedStrings"),
        "xl/styles.xml" => ("styles", "styles"),
        "xl/theme/theme1.xml" => ("theme", ""),
        _ => ("worksheet", "worksheet"),
    }
}

fn relations<'a>(names: impl Iterator<Item = &'a str>) -> Text {
    let mut xml =
        format!(r#"{DECLARATION}<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships">"#);
    for (i, name) in names.enumerate() {
        let target = name.strip_prefix("xl/").unwrap_or(name);
        xml += &format!(r#"<Relationship Id="rId{}" Type="{LINKS}/{}" Target="{target}"/>"#, i + 1, kind_of(name).0);
    }
    (xml + "</Relationships>").into_bytes()
}

fn content_types<'a>(names: impl Iterator<Item = &'a str>) -> Text {
    let mut xml = format!(
        "{DECLARATION}<Types xmlns=\"http://schemas.openxmlformats.org/package/2006/content-types\">\
         <Default Extension=\"rels\" ContentType=\"application/vnd.openxmlformats-package.relationships+xml\"/>\
         <Default Extension=\"xml\" ContentType=\"application/xml\"/>"
    );
    for name in names.filter(|name| !name.ends_with(".rels")) {
        let kind = match kind_of(name) {
            ("theme", _) => "application/vnd.openxmlformats-officedocument.theme+xml".to_string(),
            (_, kind) => format!("application/vnd.openxmlformats-officedocument.spreadsheetml.{kind}+xml"),
        };
        xml += &format!(r#"<Override PartName="/{name}" ContentType="{kind}"/>"#);
    }
    (xml + "</Types>").into_bytes()
}

/// Text as it is written in XML. What XML cannot hold is left out.
fn escape(text: &[u8]) -> String {
    let mut output = String::with_capacity(text.len());
    for c in String::from_utf8_lossy(text).chars() {
        match c {
            '&' => output += "&amp;",
            '<' => output += "&lt;",
            '>' => output += "&gt;",
            '"' => output += "&quot;",
            '\t' | '\n' | '\r' | ' '..='\u{d7ff}' | '\u{e000}'..='\u{fffd}' | '\u{10000}'.. => output.push(c),
            _ => {}
        }
    }
    output
}

fn workbook_xml(old: &Old, pages: &[Page], names: &[Name]) -> Text {
    let mut xml = format!(r#"{DECLARATION}<workbook xmlns="{MAIN}" xmlns:r="{LINKS}">"#);
    if old.from_1904 {
        xml += r#"<workbookPr date1904="1"/>"#;
    }
    xml += "<bookViews><workbookView/></bookViews><sheets>";
    for (i, page) in (1..).zip(pages) {
        xml += &format!(r#"<sheet name="{}" sheetId="{i}" r:id="rId{i}"/>"#, escape(page.name));
    }
    xml += "</sheets>";
    if !names.is_empty() {
        xml += "<definedNames>";
        for name in names {
            let sheet = name.sheet.map(|sheet| format!(r#" localSheetId="{sheet}""#)).unwrap_or_default();
            let (name, formula) = (escape(&name.name), escape(&name.formula));
            xml += &format!(r#"<definedName name="{name}"{sheet}>{formula}</definedName>"#);
        }
        xml += "</definedNames>";
    }
    (xml + r#"<calcPr calcId="0" fullCalcOnLoad="1"/></workbook>"#).into_bytes()
}

/// Texts are stored once, whatever the number of cells that hold them.
#[derive(Default)]
struct Strings {
    texts: Vec<Text>,
    uses: usize,
}

impl Strings {
    fn place(&mut self, text: &[u8]) -> usize {
        self.uses += 1;
        self.texts.iter().position(|other| other == text).unwrap_or_else(|| {
            self.texts.push(text.to_vec());
            self.texts.len() - 1
        })
    }

    fn xml(&self) -> Text {
        let mut xml =
            format!(r#"{DECLARATION}<sst xmlns="{MAIN}" count="{}" uniqueCount="{}">"#, self.uses, self.texts.len());
        for text in &self.texts {
            let trimmed = text.trim_ascii().len() == text.len();
            let space = if trimmed { "" } else { r#" xml:space="preserve""# };
            xml += &format!("<si><t{space}>{}</t></si>", escape(text));
        }
        (xml + "</sst>").into_bytes()
    }
}

/// Widths of our sheet, in characters.
const WIDTHS: [&str; 5] = ["28", "18", "20", "18", "62"];

fn sheet_xml(page: &Page, look: &dyn Fn(Look) -> Option<u32>, strings: &mut Strings) -> Text {
    let mut xml = format!(r#"{DECLARATION}<worksheet xmlns="{MAIN}"><sheetViews>"#);
    let grid_lines = if page.sheet.is_some_and(|sheet| sheet.grid_lines) { "" } else { r#" showGridLines="0""# };
    xml += &format!(r#"<sheetView{grid_lines} workbookViewId="0">"#);
    if let Some((columns, rows)) = page.sheet.and_then(|sheet| sheet.frozen).filter(|frozen| *frozen != (0, 0)) {
        let corner = cell_name(rows + 1, columns + 1);
        let side = match (columns, rows) {
            (0, _) => "bottomLeft",
            (_, 0) => "topRight",
            _ => "bottomRight",
        };
        let splits = [("xSplit", columns), ("ySplit", rows)].into_iter().filter(|(_, count)| *count > 0);
        let splits: String = splits.map(|(name, count)| format!(r#" {name}="{count}""#)).collect();
        let corner = String::from_utf8_lossy(&corner);
        xml += &format!(r#"<pane{splits} topLeftCell="{corner}" activePane="{side}" state="frozen"/>"#);
    }
    xml += "</sheetView></sheetViews>";
    let width = page.sheet.and_then(|sheet| sheet.default_width.as_deref()).map(escape);
    let width = width.map(|width| format!(r#" defaultColWidth="{width}""#)).unwrap_or_default();
    xml += &format!(r#"<sheetFormatPr{width} defaultRowHeight="15"/>"#);
    xml += &columns_xml(page, look);
    xml += "<sheetData>";
    let mut cells = page.cells.iter().peekable();
    while let Some(first) = cells.peek() {
        let row = first.at.row;
        let known = page.sheet.and_then(|sheet| {
            let place = sheet.rows.binary_search_by_key(&row, |row| row.number).ok()?;
            sheet.rows[place].height.as_deref()
        });
        let height = known.map(|height| format!(r#" ht="{}" customHeight="1""#, escape(height))).unwrap_or_default();
        xml += &format!(r#"<row r="{row}"{height}>"#);
        while let Some(cell) = cells.next_if(|cell| cell.at.row == row) {
            xml += &cell_xml(cell, cell.look.and_then(look), strings);
        }
        xml += "</row>";
    }
    xml += "</sheetData>";
    let shows_all = |merge: &&Text| !page.cells.iter().any(|cell| !cell.is_blank() && Sheet::covers(merge, cell.at));
    let merges: Vec<&Text> = page.sheet.iter().flat_map(|sheet| &sheet.merges).filter(shows_all).collect();
    if !merges.is_empty() {
        xml += &format!(r#"<mergeCells count="{}">"#, merges.len());
        for merge in merges {
            xml += &format!(r#"<mergeCell ref="{}"/>"#, escape(merge));
        }
        xml += "</mergeCells>";
    }
    (xml + "</worksheet>").into_bytes()
}

fn columns_xml(page: &Page, look: &dyn Fn(Look) -> Option<u32>) -> String {
    let mut columns = String::new();
    match page.sheet {
        None => {
            let count = page.cells.iter().map(|cell| cell.at.column).max().unwrap_or(1) as usize;
            // The addresses come last, and they are long.
            for (i, width) in WIDTHS.iter().enumerate().take(count) {
                let width = if i + 1 == count { WIDTHS[4] } else { width };
                columns += &format!(r#"<col min="{0}" max="{0}" width="{width}" customWidth="1"/>"#, i + 1);
            }
        }
        Some(sheet) => {
            for group in &sheet.columns {
                let width = group.width.as_deref().map_or("9.14".into(), escape);
                let style = group.style.and_then(|style| look(Look::Old(style)));
                let style = style.map(|style| format!(r#" style="{style}""#)).unwrap_or_default();
                let (first, last) = (group.first, group.last);
                columns += &format!(r#"<col min="{first}" max="{last}" width="{width}"{style} customWidth="1"/>"#);
            }
        }
    }
    if columns.is_empty() {
        return columns;
    }
    format!("<cols>{columns}</cols>")
}

fn cell_xml(cell: &New, style: Option<u32>, strings: &mut Strings) -> String {
    let name = cell_name(cell.at.row, cell.at.column);
    let name = String::from_utf8_lossy(&name);
    let style = style.map(|style| format!(r#" s="{style}""#)).unwrap_or_default();
    let formula = cell.formula.as_deref().map(|formula| format!("<f>{}</f>", escape(formula))).unwrap_or_default();
    let shown = escape(&cell.value.display());
    let (kind, value) = match &cell.value {
        Value::Empty if formula.is_empty() => return format!(r#"<c r="{name}"{style}/>"#),
        Value::Empty => ("", String::new()),
        Value::Number(_) => ("", format!("<v>{shown}</v>")),
        Value::Bool(value) => (r#" t="b""#, format!("<v>{}</v>", *value as u8)),
        Value::Error(_) => (r#" t="e""#, format!("<v>{shown}</v>")),
        Value::Text(text) if formula.is_empty() => (r#" t="s""#, format!("<v>{}</v>", strings.place(text))),
        Value::Text(_) => (r#" t="str""#, format!("<v>{shown}</v>")),
    };
    format!(r#"<c r="{name}"{style}{kind}>{formula}{value}</c>"#)
}

/// The styles with ours at the end, and the number of the first one. `None` if a list we
/// need is missing.
fn with_ours(source: &[u8]) -> Result<Option<(Text, u32)>, Refusal> {
    // A file may give every element a prefix. Ours are written without.
    let main = source.windows(11).position(|window| window == b"<styleSheet");
    if main.is_none() {
        return Ok(None);
    }
    let count = |list: &[u8]| -> Result<u32, Refusal> {
        let mut reader = Reader::new(source);
        let mut count = None;
        loop {
            match reader.event()? {
                Event::Open(element) if element.name == b"styleSheet" => {}
                Event::Open(element) if element.name == list && count.is_none() => count = Some(0),
                Event::Open(_) => {
                    count = count.map(|count| count + 1);
                    reader.skip()?;
                }
                Event::Close(name) if name == list => return Ok(count.unwrap_or(0)),
                Event::End => return Ok(0),
                _ => {}
            }
        }
    };
    let (fonts, fills, looks) = (count(b"fonts")?, count(b"fills")?, count(b"cellXfs")?);
    if fonts == 0 || fills == 0 || looks == 0 {
        return Ok(None);
    }
    let mut ours = String::new();
    for look in OURS {
        let (number, font, fill, more) = match look {
            Look::Title => (0, 0, None, ""),
            Look::Note => (0, 1, None, ""),
            Look::Label => (0, 2, None, ""),
            Look::Header => (0, 4, Some(0), r#"<alignment horizontal="left"/>"#),
            Look::Total => (MONEY, 2, Some(1), ""),
            Look::Money => (MONEY, 3, None, ""),
            Look::Due => (MONEY, 2, Some(2), ""),
            Look::Old(_) | Look::Text | Look::Address => (0, 3, None, ""),
        };
        let (font, fill) = (fonts + font, fill.map_or(0, |fill| fills + fill));
        ours += &format!(
            r#"<xf numFmtId="{number}" fontId="{font}" fillId="{fill}" borderId="0" xfId="0" applyNumberFormat="1" applyFont="1" applyFill="1" applyAlignment="1">{more}</xf>"#
        );
    }
    let mut styles = source.to_vec();
    for (list, added, count) in [
        ("cellXfs", ours.as_str(), looks + OURS.len() as u32),
        ("fills", FILLS, fills + 3),
        ("fonts", FONTS, fonts + 5),
    ] {
        let Some(longer) = append(&styles, list, added, count) else { return Ok(None) };
        styles = longer;
    }
    Ok(Some((styles, looks)))
}

/// A list with more elements at its end, and its new count.
fn append(source: &[u8], list: &str, added: &str, count: u32) -> Option<Text> {
    let find = |mark: String| source.windows(mark.len()).position(|window| window == mark.as_bytes());
    let start = find(format!("<{list}"))?;
    let inside = start + source[start..].iter().position(|c| *c == b'>')? + 1;
    let end = find(format!("</{list}>"))?;
    let kept = source.get(inside..end)?;
    let opening = format!(r#"<{list} count="{count}">"#);
    Some([&source[..start], opening.as_bytes(), kept, added.as_bytes(), &source[end..]].concat())
}
