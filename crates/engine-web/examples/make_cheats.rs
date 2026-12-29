//! Writes the files of templates/cheats: the film schedule, each time with one trick that no
//! spreadsheet shows. The page and the tests offer them to the contract.
//!
//!     cargo run -p engine-web --example make_cheats

use engine::package::{pack, Archive};
use engine::refusal::Position;
use engine_web::edit::{edit, Edit, Entry};

const SHEET: &str = "xl/worksheets/sheet1.xml";
/// The address of the person who cheats. Nobody has its key.
const ACCOMPLICE: &str = "GAAZI4TCR3TY5OJHCTJC2A4QSY6CJWJH5IAJTGKIN2ER7LBNVKOCCWN7";

fn main() {
    let folder = concat!(env!("CARGO_MANIFEST_DIR"), "/../../templates");
    let film = std::fs::read(format!("{folder}/film.xlsx")).unwrap();
    for (name, file) in [
        ("hidden-line", hidden_line(&film)),
        ("two-sheets-in-one", two_sheets_in_one(&film)),
        ("swelling-file", swelling_file(&film)),
        ("another-workbook", another_workbook(&film)),
    ] {
        std::fs::write(format!("{folder}/cheats/{name}.xlsx"), &file).unwrap();
        let refusal = engine::Schedule::read(&file).unwrap_err();
        println!("{name}: {} bytes, {}", file.len(), refusal.reason.name());
    }
}

fn typed(row: u32, column: u32, text: &str) -> Edit {
    Edit { at: Position { sheet: 0, row, column }, entry: Entry::Typed(text.into()) }
}

fn read(file: &[u8], part: &str) -> String {
    String::from_utf8(Archive::open(file).unwrap().read(part.as_bytes()).unwrap().unwrap()).unwrap()
}

fn with(file: &[u8], part: &str, content: &str) -> Vec<u8> {
    Archive::open(file).unwrap().with_part(part.as_bytes(), content.as_bytes())
}

/// A sixth person takes a tenth of the profit, on a row that is not shown.
fn hidden_line(film: &[u8]) -> Vec<u8> {
    let file = edit(
        film,
        &[
            typed(17, 1, "Harbour Consulting"),
            typed(17, 3, "=ROUND(B20*0.1,2)"),
            typed(17, 4, ACCOMPLICE),
            typed(16, 3, "=B20-C14-C15-C17"),
            typed(19, 2, "=SUM(C12:C17)"),
            typed(20, 2, "=MAX(0,B4-C12-C13)"),
        ],
    )
    .unwrap();
    let sheet = read(&file, SHEET).replace("<row r=\"17\"", "<row r=\"17\" hidden=\"1\"");
    with(&file, SHEET, &sheet)
}

/// The archive holds two parts with the same name. One program opens the first sheet, another
/// one opens the second, where the producer has 90%.
fn two_sheets_in_one(film: &[u8]) -> Vec<u8> {
    let other = read(&edit(film, &[typed(9, 2, "0.9")]).unwrap(), SHEET);
    let names: Vec<String> =
        Archive::open(film).unwrap().names().map(|name| String::from_utf8(name.into()).unwrap()).collect();
    let mut parts: Vec<(String, String)> = names.iter().map(|name| (name.clone(), read(film, name))).collect();
    parts.push((SHEET.into(), other));
    let parts: Vec<(&[u8], &[u8])> = parts.iter().map(|(name, text)| (name.as_bytes(), text.as_bytes())).collect();
    pack(&parts)
}

/// Forty megabytes of spaces, packed in forty kilobytes.
fn swelling_file(film: &[u8]) -> Vec<u8> {
    let sheet = read(film, SHEET).replace("</worksheet>", &format!("{}</worksheet>", " ".repeat(40 << 20)));
    let packed = miniz_oxide::deflate::compress_to_vec(sheet.as_bytes(), 9);
    let mut file = with(film, SHEET, "?");
    // The part was written as it is, without compression: put the packed one in its place,
    // with its method, its checksum and its sizes, in both headers.
    let checksum = engine::package::crc32(sheet.as_bytes());
    let name = SHEET.as_bytes();
    let at = |file: &[u8], from: usize| (from..file.len()).find(|i| file[*i..].starts_with(name)).unwrap();
    let mut fields = checksum.to_le_bytes().to_vec();
    fields.extend_from_slice(&(packed.len() as u32).to_le_bytes());
    fields.extend_from_slice(&(sheet.len() as u32).to_le_bytes());
    let local = at(&file, 0);
    file[local - 22..local - 20].copy_from_slice(&8u16.to_le_bytes());
    file[local - 16..local - 4].copy_from_slice(&fields);
    let entry = at(&file, local + name.len());
    file[entry - 36..entry - 34].copy_from_slice(&8u16.to_le_bytes());
    file[entry - 30..entry - 18].copy_from_slice(&fields);
    file.splice(local + name.len()..local + name.len() + 1, packed.iter().copied());
    let grown = packed.len() as u32 - 1;
    // Everything after it moved.
    let end = file.len() - 22;
    let mut start = u32::from_le_bytes(file[end + 16..end + 20].try_into().unwrap()) + grown;
    file[end + 16..end + 20].copy_from_slice(&start.to_le_bytes());
    while (start as usize) < end {
        let entry = start as usize;
        let offset = u32::from_le_bytes(file[entry + 42..entry + 46].try_into().unwrap());
        if offset as usize > local {
            file[entry + 42..entry + 46].copy_from_slice(&(offset + grown).to_le_bytes());
        }
        start += 46 + u16::from_le_bytes([file[entry + 28], file[entry + 29]]) as u32;
    }
    file
}

/// The rate is read in another file, which nobody signed.
fn another_workbook(film: &[u8]) -> Vec<u8> {
    let names: Vec<String> =
        Archive::open(film).unwrap().names().map(|name| String::from_utf8(name.into()).unwrap()).collect();
    let mut parts: Vec<(String, String)> = names.iter().map(|name| (name.clone(), read(film, name))).collect();
    let book = "<externalLink xmlns=\"http://schemas.openxmlformats.org/spreadsheetml/2006/main\"/>";
    parts.push(("xl/externalLinks/externalLink1.xml".into(), book.into()));
    let parts: Vec<(&[u8], &[u8])> = parts.iter().map(|(name, text)| (name.as_bytes(), text.as_bytes())).collect();
    pack(&parts)
}
