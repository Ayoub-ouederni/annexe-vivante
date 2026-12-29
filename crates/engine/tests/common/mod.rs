//! Builds small workbooks by hand, including the ones no spreadsheet would ever write.
#![allow(dead_code)]

use engine::package::pack;
use engine::{Refusal, Schedule};
use sha2::{Digest, Sha256};

pub const ALICE: &str = "GB5BDYC62FAJAAQGPVBFYWTAW4GFXKSTL4SJ5KEP2Y4YGV6DOZJCCI3V";
pub const BASIL: &str = "GD2JODIIXOPLIFFJZTTULB2BCUZPBPOSHGIFNWF4PVR5IVXBMVX2V5TE";
pub const CHLOE: &str = "GDOCLQO72UHA5ZKB3AWSJCF64YU2A6JDL4I6XWEWE3LCPOIK4PUHVNPT";

/// `(cell, content, result)`. A content that starts with `=` is a formula.
pub type Line<'a> = (&'a str, &'a str, &'a str);

pub fn cell_xml((cell, content, result): Line) -> String {
    let escaped = content.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;");
    let number = |text: &str| text.parse::<f64>().is_ok();
    match content.strip_prefix('=') {
        // Never calculated.
        Some(_) if result.is_empty() => format!(r#"<c r="{cell}"><f>{}</f></c>"#, &escaped[1..]),
        Some(_) if number(result) => format!(r#"<c r="{cell}"><f>{}</f><v>{result}</v></c>"#, &escaped[1..]),
        Some(_) => format!(r#"<c r="{cell}" t="str"><f>{}</f><v>{result}</v></c>"#, &escaped[1..]),
        None if number(content) => format!(r#"<c r="{cell}"><v>{content}</v></c>"#),
        None => format!(r#"<c r="{cell}" t="inlineStr"><is><t>{escaped}</t></is></c>"#),
    }
}

fn row_of(cell: &str) -> u32 {
    cell.trim_start_matches(|c: char| c.is_ascii_alphabetic()).parse().unwrap()
}

/// The `<sheetData>` element. Cells must come in reading order.
pub fn sheet_data(lines: &[Line]) -> String {
    let mut xml = String::from("<sheetData>");
    let mut row = 0;
    for line in lines {
        if row_of(line.0) != row {
            if row > 0 {
                xml += "</row>";
            }
            row = row_of(line.0);
            xml += &format!(r#"<row r="{row}">"#);
        }
        xml += &cell_xml(*line);
    }
    xml + if row > 0 { "</row></sheetData>" } else { "</sheetData>" }
}

pub struct Book {
    /// `(name, attributes, content of the worksheet element)`
    pub sheets: Vec<(String, String, String)>,
    pub defined_names: String,
    pub extra_parts: Vec<(String, Vec<u8>)>,
}

impl Book {
    pub fn new(lines: &[Line]) -> Self {
        Self::raw(&sheet_data(lines))
    }

    pub fn raw(worksheet: &str) -> Self {
        let sheets = vec![("Terms".into(), String::new(), worksheet.into())];
        Book { sheets, defined_names: String::new(), extra_parts: Vec::new() }
    }

    pub fn sheet(mut self, name: &str, attributes: &str, lines: &[Line]) -> Self {
        self.sheets.push((name.into(), attributes.into(), sheet_data(lines)));
        self
    }

    pub fn name(mut self, name: &str, formula: &str) -> Self {
        self.defined_names += &format!(r#"<definedName name="{name}">{formula}</definedName>"#);
        self
    }

    pub fn part(mut self, name: &str, content: &[u8]) -> Self {
        self.extra_parts.push((name.into(), content.into()));
        self
    }

    pub fn parts(&self) -> Vec<(String, Vec<u8>)> {
        const RELATIONS: &str = "http://schemas.openxmlformats.org/officeDocument/2006/relationships";
        let relations = |lines: &str| format!("<Relationships>{lines}</Relationships>").into_bytes();
        let (mut sheets, mut links) = (String::new(), String::new());
        let mut parts = vec![(
            "_rels/.rels".to_string(),
            relations(&format!(
                r#"<Relationship Id="rId1" Type="{RELATIONS}/officeDocument" Target="xl/workbook.xml"/>"#
            )),
        )];
        for (i, (name, attributes, content)) in self.sheets.iter().enumerate() {
            let id = i + 1;
            sheets += &format!(r#"<sheet name="{name}" sheetId="{id}" r:id="rId{id}" {attributes}/>"#);
            links += &format!(
                r#"<Relationship Id="rId{id}" Type="{RELATIONS}/worksheet" Target="worksheets/sheet{id}.xml"/>"#
            );
            parts.push((
                format!("xl/worksheets/sheet{id}.xml"),
                format!("<worksheet>{content}</worksheet>").into_bytes(),
            ));
        }
        let names = &self.defined_names;
        let workbook = format!("<workbook><sheets>{sheets}</sheets><definedNames>{names}</definedNames></workbook>");
        parts.push(("xl/workbook.xml".into(), workbook.into_bytes()));
        parts.push(("xl/_rels/workbook.xml.rels".into(), relations(&links)));
        parts.extend(self.extra_parts.iter().cloned());
        parts
    }

    pub fn file(&self) -> Vec<u8> {
        zip(&self.parts())
    }

    pub fn read(&self) -> Result<Schedule, Refusal> {
        Schedule::read(&self.file())
    }
}

pub fn zip(parts: &[(String, Vec<u8>)]) -> Vec<u8> {
    let parts: Vec<(&[u8], &[u8])> =
        parts.iter().map(|(name, content)| (name.as_bytes(), content.as_slice())).collect();
    pack(&parts)
}

/// 10 % to Alice, then 500 to pay back to Basil, then the rest to Chloe.
pub const SMALL: [Line; 16] = [
    ("A1", "Total received to date", ""),
    ("B1", "1000", ""),
    ("A2", "Commission", ""),
    ("B2", "0.1", ""),
    ("A4", "Payee", ""),
    ("B4", "Due to date", ""),
    ("C4", "Stellar address", ""),
    ("A5", "Alice", ""),
    ("B5", "=B1*B2", "100"),
    ("C5", ALICE, ""),
    ("A6", "Basil", ""),
    ("B6", "=MIN(500,B1-B5)", "500"),
    ("C6", BASIL, ""),
    ("A7", "Chloe", ""),
    ("B7", "=B1-B5-B6", "400"),
    ("C7", CHLOE, ""),
];

/// The small schedule with some cells replaced or added.
pub fn small_with(changes: &[Line<'static>]) -> Book {
    let mut lines: Vec<Line> = SMALL.to_vec();
    for change in changes {
        match lines.iter_mut().find(|line| line.0 == change.0) {
            Some(line) => *line = *change,
            None => lines.push(*change),
        }
    }
    lines.sort_by_key(|line| (row_of(line.0), line.0.len(), line.0));
    Book::new(&lines)
}

pub fn sha256(data: &[u8]) -> [u8; 32] {
    Sha256::digest(data).into()
}

pub fn text(bytes: &[u8]) -> String {
    String::from_utf8_lossy(bytes).into_owned()
}

/// `reason Sheet!Cell found|expected`, the way tests like to compare refusals.
pub fn shown(refusal: &Refusal) -> String {
    let place = match (refusal.sheet.is_empty(), refusal.cell.is_empty()) {
        (true, _) => String::new(),
        (false, true) => format!(" {}", text(&refusal.sheet)),
        _ => format!(" {}!{}", text(&refusal.sheet), text(&refusal.cell)),
    };
    let detail = match (refusal.found.is_empty(), refusal.expected.is_empty()) {
        (true, true) => String::new(),
        (_, true) => format!(" {}", text(&refusal.found)),
        _ => format!(" {}|{}", text(&refusal.found), text(&refusal.expected)),
    };
    format!("{}{place}{detail}", refusal.reason.name())
}

pub fn template(name: &str) -> Vec<u8> {
    let path = concat!(env!("CARGO_MANIFEST_DIR"), "/../../templates/");
    std::fs::read(format!("{path}{name}")).unwrap_or_else(|error| panic!("{name}: {error}"))
}

/// A small deterministic generator, so that a failure can be replayed.
pub struct Dice(pub u64);

impl Dice {
    pub fn below(&mut self, limit: usize) -> usize {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        self.0 as usize % limit
    }
}
