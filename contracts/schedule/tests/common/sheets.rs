//! Sheets of any size, each one heavy in its own way, to find what the contract can take.

use engine::address;

/// One way to be large, made from a size and the row of the first payee.
pub type Shape = (&'static str, fn(usize, usize) -> Sheet);

#[derive(Default)]
pub struct Sheet {
    /// Payees: due formula and result.
    dues: Vec<(String, String)>,
    /// Rows of XML after the table, without their number: `{row}` stands for it.
    rows: Vec<String>,
    /// XML around the rows.
    before: String,
    after: String,
    names: String,
    strings: String,
}

const TOTAL: u32 = 10_000;
fn half() -> Vec<(String, String)> {
    vec![("B$1*0.25".into(), "2500".into()); 2]
}

fn column(i: usize) -> String {
    let letter = |i: usize| (b'A' + i as u8) as char;
    if i < 26 {
        letter(i).to_string()
    } else {
        format!("{}{}", letter(i / 26 - 1), letter(i % 26))
    }
}

pub const SHAPES: [Shape; 17] = [
    ("typed numbers, as Excel writes them", |n, _| Sheet {
        dues: half(),
        rows: (0..n).map(|i| format!(r#"<row r="{{row}}"><c r="E{{row}}"><v>{i}</v></c></row>"#)).collect(),
        ..Default::default()
    }),
    ("typed numbers, as LibreOffice does", |n, _| {
        Sheet {
        dues: half(),
        rows: (0..n)
            .map(|i| format!(r#"<row r="{{row}}" customFormat="false" ht="12.8" hidden="false" customHeight="false" outlineLevel="0" collapsed="false"><c r="E{{row}}" s="0" t="n"><v>{i}</v></c></row>"#))
            .collect(),
        ..Default::default()
    }
    }),
    ("empty cells with a border", |n, _| Sheet {
        dues: half(),
        rows: (0..n.div_ceil(50))
            .map(|_| {
                format!(
                    r#"<row r="{{row}}">{}</row>"#,
                    (0..50).map(|i| format!(r#"<c r="{}{{row}}" s="7"/>"#, column(i + 4))).collect::<String>()
                )
            })
            .collect(),
        ..Default::default()
    }),
    ("empty rows", |n, _| Sheet { dues: half(), rows: vec![r#"<row r="{row}"/>"#.into(); n], ..Default::default() }),
    ("short texts", |n, _| {
        Sheet {
        dues: half(),
        rows: (0..n).map(|i| format!(r#"<row r="{{row}}"><c r="E{{row}}" t="inlineStr"><is><t>Clause {i} of the contract</t></is></c></row>"#)).collect(),
        ..Default::default()
    }
    }),
    ("shared texts", |n, _| Sheet {
        dues: half(),
        rows: (0..n).map(|i| format!(r#"<row r="{{row}}"><c r="E{{row}}" t="s"><v>{i}</v></c></row>"#)).collect(),
        strings: (0..n).map(|i| format!("<si><t>Clause {i}</t></si>")).collect(),
        ..Default::default()
    }),
    ("texts full of codes", |n, _| Sheet {
        dues: half(),
        strings: format!("<si><t>{}</t></si>", "&#65;".repeat(n)),
        ..Default::default()
    }),
    ("a chain of cells", |n, first| Sheet {
        dues: vec![(format!("E{}/4", first + 3 + n), "2500".into()); 2],
        rows: (0..n)
            .map(|i| {
                let above = if i == 0 { "B$1".into() } else { format!("E{}", first + 3 + i) };
                format!(r#"<row r="{{row}}"><c r="E{{row}}"><f>MIN({above},B$1)</f><v>{TOTAL}</v></c></row>"#)
            })
            .collect(),
        ..Default::default()
    }),
    ("a table read for every total", |n, first| Sheet {
        dues: vec![
            (
                format!("MIN(B$1,SUMIF(E${0}:E${1},\"<\"&B$1,F${0}:F${1}))/8", first + 10, first + 9 + n),
                format!("{}", n as f64 / 8.0)
            );
            8
        ],
        rows: (0..n)
            .map(|i| format!(r#"<row r="{{row}}"><c r="E{{row}}"><v>{i}</v></c><c r="F{{row}}"><v>1</v></c></row>"#))
            .collect(),
        ..Default::default()
    }),
    ("cells that a condition leaves out", |n, first| Sheet {
        dues: vec![
            (
                format!(
                    "B$1/10{}",
                    format!("+SUM(IF(B$1>30000*30000,E${}:E${},0))", first + 10, first + 109).repeat(n / 100)
                ),
                "1000".into()
            );
            8
        ],
        rows: vec![r#"<row r="{row}"><c r="E{row}"><v>1</v></c></row>"#.into(); 100],
        ..Default::default()
    }),
    ("long labels to compare", |n, first| Sheet {
        dues: vec![
            (
                format!("MIN(B$1,SUMIF(E${0}:E${1},E${0},F${0}:F${1}))/8", first + 10, first + 9 + n),
                format!("{}", n as f64 / 8.0)
            );
            8
        ],
        rows: (0..n)
            .map(|_| r#"<row r="{row}"><c r="E{row}" t="s"><v>0</v></c><c r="F{row}"><v>1</v></c></row>"#.into())
            .collect(),
        strings: format!("<si><t>{}</t></si>", "Recoupable expense ".repeat(8)),
        ..Default::default()
    }),
    ("long formulas", |n, _| Sheet {
        dues: vec![(format!("MIN(1,B$1{})", "+B$1".repeat(n.min(2_000))), "1".into()); n.div_ceil(2_000)],
        ..Default::default()
    }),
    ("formulas stretched over many cells", |n, _| {
        Sheet {
        dues: half(),
        rows: (0..n)
            .map(|i| match i {
                0 => r#"<row r="{row}"><c r="E{row}"><f t="shared" ref="E8:E999" si="0">B$1*0.5+B$1*0.25-F1</f><v>7500</v></c></row>"#.into(),
                _ => r#"<row r="{row}"><c r="E{row}"><f t="shared" si="0"/><v>7500</v></c></row>"#.into(),
            })
            .collect(),
        ..Default::default()
    }
    }),
    ("formulas made of names", |n, _| Sheet {
        dues: half(),
        rows: (0..n)
            .map(|_| r#"<row r="{row}"><c r="E{row}"><f>ZZZ+ZZZ+ZZZ</f><v>30000</v></c></row>"#.into())
            .collect(),
        names: (0..255)
            .map(|i| format!("<definedName name=\"Z{}\">Schedule!$B$1</definedName>", column(i + 26)))
            .collect::<String>()
            + "<definedName name=\"ZZZ\">Schedule!$B$1</definedName>",
        ..Default::default()
    }),
    ("forty people", |n, first| Sheet {
        dues: (0..40).map(|i| (format!("MAX(0,MIN(B$1*0.02,E${}-{i}))", first + 50 + i), "200".into())).collect(),
        rows: (0..n).map(|_| r#"<row r="{row}"><c r="E{row}"><v>5000</v></c></row>"#.into()).collect(),
        ..Default::default()
    }),
    ("columns of all widths", |n, _| Sheet {
        dues: half(),
        before: format!(
            "<cols>{}</cols>",
            (0..250).map(|i| format!(r#"<col min="{0}" max="{0}" width="9"/>"#, i + 100)).collect::<String>()
        ),
        rows: (0..n).map(|i| format!(r#"<row r="{{row}}"><c r="E{{row}}"><v>{i}</v></c></row>"#)).collect(),
        ..Default::default()
    }),
    ("many merged cells", |n, _| Sheet {
        dues: half(),
        rows: (0..n).map(|i| format!(r#"<row r="{{row}}"><c r="E{{row}}"><v>{i}</v></c></row>"#)).collect(),
        after: format!(
            "<mergeCells>{}</mergeCells>",
            (0..200).map(|i| format!(r#"<mergeCell ref="G{0}:H{0}"/>"#, i + 1)).collect::<String>()
        ),
        ..Default::default()
    }),
];

/// Two people, their formulas, and `n` numbers in E10 and below.
pub fn two_people(formulas: &[&str; 2], n: usize) -> Vec<u8> {
    let sheet = Sheet {
        dues: formulas.iter().zip(["2500", "7500"]).map(|(due, result)| ((*due).into(), result.into())).collect(),
        rows: vec![r#"<row r="{row}"><c r="E{row}"><v>1</v></c></row>"#.into(); n + 1],
        ..Default::default()
    };
    sheet.file(5)
}

/// Forty people and long clauses. With another `n`, every cell and every share is different.
pub fn everything(n: usize) -> Vec<u8> {
    let sheet = Sheet {
        dues: (0..40).map(|_| (format!("B$1*{n}/10000"), format!("{n}"))).collect(),
        rows: (0..25)
            .map(|i| {
                format!(
                    r#"<row r="{{row}}"><c r="E{{row}}" t="inlineStr"><is><t>{}</t></is></c></row>"#,
                    format!("{n} {i} ").repeat(20)
                )
            })
            .collect(),
        ..Default::default()
    };
    sheet.file(5)
}

/// A well-formed address that nobody owns.
pub fn somebody(i: usize) -> String {
    let mut body = vec![6u8 << 3];
    body.extend((0..32).map(|byte| (i * 7 + byte * 31) as u8));
    let checksum = body.iter().fold(0u16, |crc, byte| {
        (0..8).fold(crc ^ (*byte as u16) << 8, |crc, _| if crc & 0x8000 != 0 { crc << 1 ^ 0x1021 } else { crc << 1 })
    });
    body.extend(checksum.to_le_bytes());
    let mut text = String::new();
    for chunk in body.chunks(5) {
        let bits = chunk.iter().fold(0u64, |bits, byte| bits << 8 | *byte as u64);
        text.extend((0..8).rev().map(|i| b"ABCDEFGHIJKLMNOPQRSTUVWXYZ234567"[(bits >> (5 * i) & 31) as usize] as char));
    }
    assert!(address::parse(text.as_bytes()).is_some());
    text
}

impl Sheet {
    /// The file, with the first payee on this row.
    pub fn file(&self, first: usize) -> Vec<u8> {
        let inline = |cell: &str, text: &str| format!(r#"<c r="{cell}" t="inlineStr"><is><t>{text}</t></is></c>"#);
        const BLANK: &str = r#"<row r="{row}"/>"#;
        let mut rows = vec![format!(
            r#"<row r="{{row}}">{}<c r="B{{row}}"><v>{TOTAL}</v></c></row>"#,
            inline("A{row}", "Total received to date")
        )];
        rows.resize(first - 2, BLANK.into());
        let titles = [("A{row}", "Payee"), ("B{row}", "Due to date"), ("C{row}", "Stellar address")];
        rows.push(format!(r#"<row r="{{row}}">{}</row>"#, titles.map(|(cell, title)| inline(cell, title)).concat()));
        for (i, (formula, result)) in self.dues.iter().enumerate() {
            let formula = formula.replace('&', "&amp;").replace('<', "&lt;");
            let due = format!(r#"<c r="B{{row}}"><f>{formula}</f><v>{result}</v></c>"#);
            rows.push(format!(
                r#"<row r="{{row}}">{}{due}{}</row>"#,
                inline("A{row}", &format!("Person {i}")),
                inline("C{row}", &somebody(i))
            ));
        }
        // The rows of a shape start at a fixed distance, whatever the number of people.
        let distance = match self.dues.len() {
            40 => 50,
            8 => 10,
            _ => 4,
        };
        rows.resize(first + distance - 1, BLANK.into());
        rows.extend(self.rows.iter().cloned());
        let mut data = String::new();
        for (i, row) in rows.iter().enumerate() {
            data += &row.replace("{row}", &(i + 1).to_string());
        }
        let Sheet { before, after, .. } = self;
        const MAIN: &str = "http://schemas.openxmlformats.org/spreadsheetml/2006/main";
        const LINKS: &str = "http://schemas.openxmlformats.org/officeDocument/2006/relationships";
        let link = |id: &str, kind: &str, target: &str| {
            format!(r#"<Relationship Id="{id}" Type="{LINKS}/{kind}" Target="{target}"/>"#)
        };
        let links = |list: String| format!("<Relationships>{list}</Relationships>");
        zip(&[
            ("_rels/.rels", links(link("rId1", "officeDocument", "xl/workbook.xml"))),
            (
                "xl/_rels/workbook.xml.rels",
                links(
                    link("rId1", "worksheet", "worksheets/sheet1.xml")
                        + &link("rId2", "sharedStrings", "sharedStrings.xml"),
                ),
            ),
            (
                "xl/workbook.xml",
                format!(
                    r#"<workbook xmlns="{MAIN}" xmlns:r="{LINKS}"><sheets><sheet name="Schedule" sheetId="1" r:id="rId1"/></sheets><definedNames>{}</definedNames></workbook>"#,
                    self.names
                ),
            ),
            ("xl/sharedStrings.xml", format!(r#"<sst xmlns="{MAIN}">{}</sst>"#, self.strings)),
            (
                "xl/worksheets/sheet1.xml",
                format!(
                    r#"<worksheet xmlns="{MAIN}" xmlns:r="{LINKS}">{before}<sheetData>{data}</sheetData>{after}</worksheet>"#
                ),
            ),
        ])
    }
}

/// A real archive, packed: unpacking is part of the cost.
fn zip(parts: &[(&str, String)]) -> Vec<u8> {
    let (mut file, mut directory) = (Vec::new(), Vec::new());
    for (name, content) in parts {
        let packed = miniz_oxide::deflate::compress_to_vec(content.as_bytes(), 6);
        let mut common = Vec::new();
        [20u16, 0, 8, 0, 0x21].iter().for_each(|field| common.extend(field.to_le_bytes()));
        for field in
            [engine::package::crc32(content.as_bytes()), packed.len() as u32, content.len() as u32, name.len() as u32]
        {
            common.extend(field.to_le_bytes());
        }
        let offset = file.len() as u32;
        file.extend(b"PK\x03\x04");
        directory.extend(b"PK\x01\x02\x14\x00");
        directory.extend(&common);
        directory.extend([0; 10]);
        directory.extend(offset.to_le_bytes());
        directory.extend(name.as_bytes());
        file.extend(&common);
        file.extend(name.as_bytes());
        file.extend(&packed);
    }
    let (start, count) = (file.len() as u32, parts.len() as u16);
    file.extend(&directory);
    file.extend(b"PK\x05\x06\x00\x00\x00\x00");
    file.extend(count.to_le_bytes().repeat(2));
    file.extend((directory.len() as u32).to_le_bytes());
    file.extend(start.to_le_bytes());
    file.extend([0, 0]);
    file
}
