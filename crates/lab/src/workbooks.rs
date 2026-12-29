//! Recomputes workbooks written by others and compares with the results they hold.

use engine::formula::compile;
use engine::limits;
use engine::number::Number;
use engine::program::{Cells, Content, Program, Run};
use engine::schedule::{verify, Schedule};
use engine::value::Value;
use engine::workbook::Workbook;
use std::collections::BTreeMap;
use std::panic::{catch_unwind, AssertUnwindSafe};

#[derive(Default)]
struct Count {
    formulas: usize,
    same: usize,
    different: usize,
    /// Refused by name, or never computed by the program that wrote the file.
    refused: usize,
    without_result: usize,
}

fn show(bytes: &[u8]) -> String {
    String::from_utf8_lossy(bytes).into_owned()
}

fn short(path: &str) -> &str {
    path.rsplit('/').next().unwrap_or(path)
}

/// Formulas the engine refuses are replaced by the stored result, so that the rest of the
/// workbook can still be compared.
fn recompute(workbook: &Workbook, differences: &mut Vec<String>) -> Count {
    let mut count = Count::default();
    let mut refused = vec![false; workbook.cells.len()];
    let mut contents: Vec<Content> = Vec::new();
    for (i, cell) in workbook.cells.iter().enumerate() {
        let ops = cell.formula.as_ref().map(|formula| compile(formula, &workbook.names, cell.at.sheet));
        contents.push(match ops {
            Some(Ok(ops)) if cell.stored != Value::Empty => Content::Formula(ops),
            Some(_) => {
                refused[i] = true;
                Content::Value(cell.stored.clone())
            }
            None => Content::Value(cell.stored.clone()),
        });
    }
    let cells = Cells::new(workbook.cells.iter().map(|cell| cell.at).collect());
    let values = loop {
        let program = Program::new(cells.clone(), contents.clone());
        let stuck = match program.map(|program| program.run(Number::ZERO, u32::MAX)) {
            Ok(Run { values, stuck: None, .. }) => break values,
            Ok(Run { stuck: Some(stuck), .. }) | Err(stuck) => stuck,
        };
        let i = workbook.cells.iter().position(|cell| cell.at == stuck.at).unwrap();
        refused[i] = true;
        contents[i] = Content::Value(workbook.cells[i].stored.clone());
    };
    for ((cell, value), refused) in workbook.cells.iter().zip(&values).zip(refused) {
        let Some(formula) = &cell.formula else { continue };
        count.formulas += 1;
        if cell.stored == Value::Empty {
            count.without_result += 1;
        } else if refused {
            count.refused += 1;
        } else if value.matches_stored(&cell.stored) {
            count.same += 1;
        } else {
            count.different += 1;
            let refusal = workbook.refuse(engine::Reason::ValueForged, cell.at);
            differences.push(format!(
                "{}!{} ={}  engine {}  file {}",
                show(&refusal.sheet), show(&refusal.cell), show(formula), show(&value.display()), show(&cell.stored.display())
            ));
        }
    }
    count
}

pub fn compare(files: &[String]) -> bool {
    let mut total = Count::default();
    let mut unread: BTreeMap<&str, usize> = BTreeMap::new();
    let (mut read, mut crashed) = (0, 0);
    for path in files {
        let bytes = std::fs::read(path).expect("a readable file");
        let mut differences = Vec::new();
        let result = catch_unwind(AssertUnwindSafe(|| Workbook::read(&bytes).map(|book| recompute(&book, &mut differences))));
        match result {
            Err(_) => {
                crashed += 1;
                println!("CRASH {path}");
            }
            Ok(Err(refusal)) => *unread.entry(refusal.reason.name()).or_default() += 1,
            Ok(Ok(count)) => {
                read += 1;
                for line in differences.iter().take(4) {
                    println!("{}: {line}", short(path));
                }
                total.formulas += count.formulas;
                total.same += count.same;
                total.different += count.different;
                total.refused += count.refused;
                total.without_result += count.without_result;
            }
        }
    }
    println!("{} files, {read} read, {crashed} crashes", files.len());
    println!("not read: {unread:?}");
    println!(
        "{} formulas: {} same result, {} different, {} refused by name, {} without a stored result",
        total.formulas, total.same, total.different, total.refused, total.without_result
    );
    crashed == 0 && total.different == 0
}

/// One line per file: accepted, or why not.
pub fn verdicts(files: &[String]) -> bool {
    let mut accepted = 0;
    for path in files {
        let bytes = std::fs::read(path).expect("a readable file");
        match Workbook::read(&bytes).and_then(|book| verify(&book, limits::WORK).and_then(|verified| Schedule::check(book).map(|_| verified))) {
            Ok(verified) => {
                accepted += 1;
                let (formulas, work) = (verified.program.order.len(), verified.work);
                println!("{}: {formulas} formulas recomputed, {work} units of work", short(path));
            }
            Err(refusal) => println!(
                "{}: {} {}!{} {} | {}",
                short(path), refusal.reason.name(), show(&refusal.sheet), show(&refusal.cell), show(&refusal.found), show(&refusal.expected)
            ),
        }
    }
    println!("{accepted} accepted out of {}", files.len());
    accepted == files.len()
}
