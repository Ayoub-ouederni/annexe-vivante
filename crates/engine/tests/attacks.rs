//! Files made to fool the reader. Each one must be refused by name, without a crash.

mod common;
use common::*;
use engine::package::pack;
use engine::{Refusal, Schedule};

fn refusal(file: &[u8]) -> String {
    match Schedule::read(file) {
        Ok(_) => "accepted".into(),
        Err(refusal) => shown(&refusal),
    }
}

fn with_sheet(edit: impl Fn(String) -> String) -> String {
    refusal(&Book::raw(&edit(sheet_data(&SMALL))).file())
}

#[test]
fn a_second_sheet_under_the_same_name() {
    let good = small_with(&[]);
    let mut parts = good.parts();
    let forged = sheet_data(&SMALL).replace("0.1", "0.9");
    parts.push(("xl/worksheets/sheet1.xml".into(), format!("<worksheet>{forged}</worksheet>").into_bytes()));
    assert_eq!(refusal(&zip(&parts)), "duplicate_part xl/worksheets/sheet1.xml");
    // Windows and macOS do not tell these two names apart.
    parts.last_mut().unwrap().0 = "XL/Worksheets/Sheet1.xml".into();
    assert_eq!(refusal(&zip(&parts)), "duplicate_part XL/Worksheets/Sheet1.xml");
}

#[test]
fn an_archive_that_contradicts_itself() {
    let good = template("film.xlsx");
    assert_eq!(refusal(&good), "accepted");
    let find = |mark: &[u8]| good.windows(4).position(|window| window == mark).unwrap();
    let changed = |at: usize| {
        let mut file = good.clone();
        file[at] ^= 1;
        refusal(&file)
    };
    let directory = find(b"PK\x01\x02");
    for at in [
        8,               // method in the first local header
        30,              // its name
        directory + 10,  // method in the directory
        directory + 16,  // checksum
        directory + 24,  // size
        directory + 42,  // offset
        good.len() - 6,  // start of the directory
        good.len() - 12, // number of parts
    ] {
        assert!(changed(at).starts_with("archive_damaged"), "byte {at}: {}", changed(at));
    }
    assert_eq!(refusal(&[good.as_slice(), b"more"].concat()), "archive_damaged");
    assert_eq!(refusal(&[b"MZ", good.as_slice()].concat()), "not_a_workbook");
}

#[test]
fn a_part_that_unpacks_to_more_than_it_says() {
    // 300 KB of zeros packed in 320 bytes, then announced as smaller than it is.
    let good = small_with(&[]);
    let mut parts = good.parts();
    parts.push(("xl/sharedStrings.xml".into(), vec![b' '; 310 * 1024]));
    let links = parts.iter_mut().find(|part| part.0.ends_with("workbook.xml.rels")).unwrap();
    let kind = "http://schemas.openxmlformats.org/officeDocument/2006/relationships/sharedStrings";
    links.1 = text(&links.1)
        .replace(
            "</Relationships>",
            &format!(r#"<Relationship Id="s" Type="{kind}" Target="sharedStrings.xml"/></Relationships>"#),
        )
        .into_bytes();
    assert_eq!(refusal(&zip(&parts)), "file_too_large xl/sharedStrings.xml");
    assert_eq!(refusal(&vec![b'P'; 600 * 1024]), "file_too_large");
}

#[test]
fn one_long_text_repeated_everywhere() {
    let cells: String =
        (1..300).map(|row| format!(r#"<row r="{row}"><c r="A{row}" t="s"><v>0</v></c></row>"#)).collect();
    let long = "x".repeat(20_000);
    let kind = "http://schemas.openxmlformats.org/officeDocument/2006/relationships/sharedStrings";
    let mut parts = Book::raw(&format!("<sheetData>{cells}</sheetData>")).parts();
    parts.push(("xl/sharedStrings.xml".into(), format!("<sst><si><t>{long}</t></si></sst>").into_bytes()));
    let links = parts.iter_mut().find(|part| part.0.ends_with("workbook.xml.rels")).unwrap();
    links.1 = text(&links.1)
        .replace(
            "</Relationships>",
            &format!(r#"<Relationship Id="s" Type="{kind}" Target="sharedStrings.xml"/></Relationships>"#),
        )
        .into_bytes();
    assert_eq!(refusal(&zip(&parts)), "file_too_large Terms!A3");
}

#[test]
fn a_long_formula_stretched_over_everything() {
    let formula = format!("1{}", "+1".repeat(3_000));
    let first = format!(r#"<row r="1"><c r="A1"><f t="shared" ref="A1:A2000" si="0">{formula}</f><v>1</v></c></row>"#);
    let rest: String = (2..2_000)
        .map(|row| format!(r#"<row r="{row}"><c r="A{row}"><f t="shared" si="0"/><v>1</v></c></row>"#))
        .collect();
    assert_eq!(
        refusal(&Book::raw(&format!("<sheetData>{first}{rest}</sheetData>")).file()),
        "too_much_work xl/worksheets/sheet1.xml"
    );
}

#[test]
fn a_text_that_doubles_from_cell_to_cell() {
    let lines: Vec<(String, String)> = (2..40).map(|row| (format!("A{row}"), format!("=A{0}&A{0}", row - 1))).collect();
    let mut cells = vec![("A1", "ab", "")];
    cells.extend(lines.iter().map(|line| (line.0.as_str(), line.1.as_str(), "x")));
    assert_eq!(refusal(&Book::new(&cells).file()), "unsupported_formula Terms!A10 A9&A9");
}

#[test]
fn what_the_eye_cannot_see() {
    let hidden = |attributes| refusal(&small_with(&[]).sheet("Secret", attributes, &[("A1", "1", "")]).file());
    assert_eq!(hidden(r#"state="hidden""#), "hidden_sheet Secret");
    assert_eq!(hidden(r#"state="veryHidden""#), "hidden_sheet Secret");
    assert_eq!(hidden(r#"state="visible""#), "accepted");
    assert_eq!(with_sheet(|xml| xml.replace(r#"<row r="2">"#, r#"<row r="2" hidden="1">"#)), "hidden_row Terms!A2");
    assert_eq!(with_sheet(|xml| xml.replace(r#"<row r="2">"#, r#"<row r="2" hidden="true">"#)), "hidden_row Terms!A2");
    assert_eq!(with_sheet(|xml| xml.replace(r#"<row r="2">"#, r#"<row r="2" ht="0.0">"#)), "hidden_row Terms!A2");
    assert_eq!(with_sheet(|xml| xml.replace(r#"<row r="2">"#, r#"<row r="2" hidden="&#49;">"#)), "hidden_row Terms!A2");
    assert_eq!(with_sheet(|xml| xml.replace(r#"<row r="2">"#, r#"<row r="2" ht="0.3">"#)), "hidden_row Terms!A2");
    assert_eq!(with_sheet(|xml| format!(r#"<sheetFormatPr zeroHeight="1"/>{xml}"#)), "hidden_row Terms!A1");
    assert_eq!(with_sheet(|xml| format!(r#"<sheetFormatPr defaultColWidth="0"/>{xml}"#)), "hidden_column Terms!A1");
    assert_eq!(
        with_sheet(|xml| format!(r#"<cols><col min="2" max="2" width="0.2"/></cols>{xml}"#)),
        "hidden_column Terms!B1"
    );
    assert_eq!(
        with_sheet(|xml| format!(r#"<cols><col min="2" max="2" hidden="1"/></cols>{xml}"#)),
        "hidden_column Terms!B1"
    );
    assert_eq!(with_sheet(|xml| format!(r#"<cols><col min="4" max="9" hidden="1"/></cols>{xml}"#)), "accepted");
    assert_eq!(
        with_sheet(|xml| format!(r#"{xml}<mergeCells><mergeCell ref="A2:B2"/></mergeCells>"#)),
        "hidden_by_merge Terms!B2"
    );
    assert_eq!(with_sheet(|xml| format!(r#"{xml}<mergeCells><mergeCell ref="B2:F2"/></mergeCells>"#)), "accepted");
}

/// Excel skips what is declared "ignorable": those cells would exist for the contract only.
#[test]
fn cells_that_excel_is_told_to_ignore() {
    let ghost = |row: &str| with_sheet(|xml| xml.replace("</sheetData>", &format!("{row}</sheetData>")));
    assert_eq!(ghost(r#"<row r="9"><c r="A9"><v>1</v></c></row>"#), "accepted");
    for row in [
        r#"<q:row r="9"><c r="A9"><v>1</v></c></q:row>"#,
        r#"<row r="9"><q:c r="A9"><v>1</v></q:c></row>"#,
        r#"<row r="9"><c r="A9" xmlns="urn:other"><v>1</v></c></row>"#,
        r#"<row r="9"><c r="A9"><v>1<q:v>2</q:v></v></c></row>"#,
        r#"<mc:AlternateContent><mc:Choice Requires="q"><row r="9"><c r="A9"><v>1</v></c></row></mc:Choice></mc:AlternateContent>"#,
    ] {
        assert_eq!(ghost(row), "xml_damaged", "{row}");
    }
    // An attribute of another namespace does not move a cell.
    assert_eq!(with_sheet(|xml| xml.replace(r#"<c r="B2">"#, r#"<c q:r="Z99" r="B2">"#)), "accepted");
    // Which of the two sheets would Excel open?
    let mut parts = small_with(&[]).parts();
    let workbook = parts.iter_mut().find(|part| part.0 == "xl/workbook.xml").unwrap();
    workbook.1 = text(&workbook.1).replace(r#"r:id="rId1""#, r#"r:id="rId1" q:id="rId2""#).into_bytes();
    assert_eq!(refusal(&zip(&parts)), "xml_damaged");
}

#[test]
fn a_sheet_with_two_versions_of_the_same_thing() {
    assert_eq!(with_sheet(|xml| format!("{xml}{xml}")), "xml_damaged Terms");
    assert_eq!(with_sheet(|xml| xml.replace("<v>0.1</v>", "<v>0.1</v><v>0.2</v>")), "xml_damaged Terms!B2");
    assert_eq!(with_sheet(|xml| xml.replace("<f>B1*B2</f>", "<f>B1*B2</f><f>B1</f>")), "xml_damaged Terms!B5");
    assert_eq!(with_sheet(|xml| xml.replace(r#"<c r="B2">"#, r#"<c r="A2">"#)), "xml_damaged Terms!A2");
    assert_eq!(with_sheet(|xml| xml.replace(r#"<row r="2">"#, r#"<row r="1">"#)), "xml_damaged Terms");
    assert_eq!(with_sheet(|xml| xml.replace(r#"<c r="B2">"#, r#"<c r="B3">"#)), "xml_damaged");
}

#[test]
fn xml_tricks() {
    for (trick, expected) in [
        ("<!DOCTYPE x [<!ENTITY a \"b\">]>", "xml_damaged"),
        ("<![CDATA[x]]>", "xml_damaged"),
        ("&undefined;", "accepted"), // Text between elements says nothing.
        ("<a><b></a></b>", "xml_damaged"),
        ("<open>", "xml_damaged"),
    ] {
        assert_eq!(with_sheet(|xml| format!("{trick}{xml}")), expected, "{trick}");
    }
    assert_eq!(with_sheet(|xml| xml.replace("Commission", "Com&evil;mission")), "xml_damaged");
    let deep = "<x>".repeat(5_000);
    assert_eq!(with_sheet(|xml| format!("{deep}{xml}")), "xml_damaged");
}

#[test]
fn macros_links_and_passwords() {
    let with = |name: &str| refusal(&small_with(&[]).part(name, b"x").file());
    assert_eq!(with("xl/vbaProject.bin"), "macros_inside");
    assert_eq!(with("xl/externalLinks/externalLink1.xml"), "linked_workbook");
    assert_eq!(refusal(b"\xd0\xcf\x11\xe0\xa1\xb1\x1a\xe1 locked"), "password_protected");
    assert_eq!(refusal(&pack(&[(b"readme.txt", b"hello")])), "not_a_workbook");
    assert_eq!(refusal(b"%PDF-1.7"), "not_a_workbook");
}

/// Cells that each need the one before, or the one after.
fn chain(length: u32, forwards: bool) -> Vec<u8> {
    let line = |i: u32| match forwards {
        true => (format!("H{}", 10 + i), format!("=H{}+1", 9 + i), (i + 1).to_string()),
        false => (format!("H{}", 9 + i), format!("=H{}+1", 10 + i), (length - i).to_string()),
    };
    let lines: Vec<(String, String, String)> = (0..length).map(line).collect();
    let end = format!("H{}", 9 + length);
    let mut cells: Vec<Line> = SMALL.to_vec();
    if forwards {
        cells.push(("H9", "0", ""));
    }
    cells.extend(lines.iter().map(|(cell, formula, result)| (cell.as_str(), formula.as_str(), result.as_str())));
    if !forwards {
        cells.push((&end, "0", ""));
    }
    Book::new(&cells).file()
}

#[test]
fn a_long_chain_of_cells() {
    for forwards in [true, false] {
        let schedule = Schedule::read(&chain(500, forwards)).unwrap();
        assert_eq!(schedule.formulas, 503);
        assert!(refusal(&chain(900, forwards)).starts_with("too_much_work Terms!H"));
    }
}

#[test]
fn a_calculation_that_would_never_end() {
    // Many sums of many cells each.
    let sums = |count: u32| {
        let lines: Vec<(String, String)> = (1..=count).map(|row| (format!("A{row}"), format!("B{row}"))).collect();
        let result = count.to_string();
        let mut cells: Vec<Line> = Vec::new();
        for (number, sum) in &lines {
            cells.push((number, "1", ""));
            cells.push((sum, "=SUM(A:A)", &result));
        }
        refusal(&Book::new(&cells).file())
    };
    assert_eq!(sums(60), "total_missing");
    assert!(sums(300).starts_with("too_much_work Terms!B"));
}

/// A small deterministic generator, so that a failure can be replayed.
struct Dice(u64);

impl Dice {
    fn below(&mut self, limit: usize) -> usize {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        self.0 as usize % limit
    }
}

/// Damages the inside of the parts too: in the packed file, the checksum catches everything.
#[test]
fn random_damage_never_crashes_and_never_passes_unseen() {
    let mut dice = Dice(0xa11_600d);
    let good = small_with(&[]);
    let (parts, reference) = (good.parts(), good.read().unwrap());
    let film = template("film.xlsx");
    let film_plan = Schedule::read(&film).unwrap().plan;
    for _ in 0..4_000 {
        let mut file = film.clone();
        let at = dice.below(file.len());
        file[at] = dice.below(256) as u8;
        // Colours and dates are not read. Everything that is read has a checksum.
        if let Ok(schedule) = Schedule::read(&file) {
            assert_eq!(schedule.plan, film_plan, "byte {at}");
        }
    }
    let mut results: Vec<Result<Schedule, Refusal>> = Vec::new();
    for _ in 0..12_000 {
        let mut parts = parts.clone();
        let part = dice.below(parts.len());
        let content = &mut parts[part].1;
        let at = dice.below(content.len());
        match dice.below(3) {
            0 => content[at] = b"<>/\"'=&;0123456789ABf \0\xff"[dice.below(24)],
            1 => drop(content.drain(at..(at + 1 + dice.below(12)).min(content.len()))),
            _ => {
                let copy = content[at..(at + 1 + dice.below(40)).min(content.len())].to_vec();
                content.splice(at..at, copy);
            }
        }
        results.push(Schedule::read(&zip(&parts)));
    }
    // What still passes is a consistent schedule, not a half-read one.
    for schedule in results.iter().flatten() {
        assert!(!schedule.plan.lines.is_empty() && schedule.plan.lines.len() <= reference.plan.lines.len());
        assert!(schedule.plan.dues(1_000_000_000).is_ok());
    }
}
