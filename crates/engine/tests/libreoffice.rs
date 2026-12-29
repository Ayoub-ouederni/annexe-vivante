//! 40 workbooks of random formulas, calculated and saved by LibreOffice 26.8.
//! crates/lab/libreoffice/make_sheets.py makes more of them.

use engine::schedule::verify;
use engine::workbook::Workbook;

#[test]
fn thousands_of_formulas_give_what_libreoffice_gives() {
    let folder = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/libreoffice");
    let (mut files, mut formulas) = (0, 0);
    for entry in std::fs::read_dir(folder).unwrap() {
        let path = entry.unwrap().path();
        let workbook = Workbook::read(&std::fs::read(&path).unwrap()).unwrap();
        match verify(&workbook, u32::MAX) {
            Ok(verified) => formulas += verified.program.order.len(),
            Err(refusal) => panic!("{}: {refusal:?}", path.display()),
        }
        files += 1;
    }
    assert_eq!((files, formulas), (40, 7_920));
}
