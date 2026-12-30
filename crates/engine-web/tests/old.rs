//! From a workbook nobody made for the contract to one it accepts.
#![cfg(feature = "old")]

use engine::number::Number;
use engine::refusal::{Position, Reason};
use engine::Schedule;
use engine_web::old::adopt::{adopt, try_out, Line, Plan};
use engine_web::old::problems::problems;
use engine_web::old::{read_plan, show, Old};

const ONE: i128 = 10_000_000;

fn template(name: &str) -> Vec<u8> {
    std::fs::read(format!("{}/../../templates/{name}.xlsx", env!("CARGO_MANIFEST_DIR"))).unwrap()
}

fn at(sheet: u16, cell: &str) -> Position {
    let column = (cell.as_bytes()[0] - b'A' + 1) as u32;
    Position { sheet, row: cell[1..].parse().unwrap(), column }
}

/// Valid addresses, from the demonstration file.
fn addresses() -> Vec<Vec<u8>> {
    let film = Schedule::read(&template("film")).unwrap();
    film.plan.lines.iter().map(|line| line.address.to_vec()).collect()
}

fn plan() -> Plan {
    let lines = [("Zoé Marchetti", "C16"), ("Idris Bello", "C17"), ("Paper Lanterns Records", "C18")];
    let line = |((name, cell), address): ((&str, &str), Vec<u8>)| Line {
        name: name.into(),
        address,
        amount: at(0, cell),
        paid: None,
    };
    Plan {
        title: b"Paper Lanterns".to_vec(),
        source: b"split & co.xlsx".to_vec(),
        income: at(0, "B5"),
        before: None,
        fixes: Vec::new(),
        lines: lines.into_iter().zip(addresses()).map(line).collect(),
        compact: false,
    }
}

fn text(json: engine_web::Json) -> String {
    String::from_utf8(json.write()).unwrap()
}

fn dues(schedule: &Schedule, total: i128) -> Vec<i128> {
    let dues = schedule.plan.dues(total * ONE);
    assert_eq!(dues.problem, None);
    dues.amounts.iter().map(|units| units / (ONE / 100)).collect()
}

fn made(plan: &Plan) -> (Vec<u8>, Schedule) {
    let old = Old::read(&template("old-label")).unwrap();
    let adopted = adopt(&old, plan);
    let file = adopted.file.as_ref().unwrap_or_else(|| panic!("{}", text(adopted.report(&old)))).clone();
    assert_eq!(problems(&file), []);
    let schedule = Schedule::read(&file).unwrap();
    (file, schedule)
}

#[test]
fn an_old_split_sheet_becomes_a_schedule() {
    let (_, schedule) = made(&plan());
    // 15% to the distributor, 5,000 of costs, then 35%, 15% and the rest.
    assert_eq!(dues(&schedule, 0), [0, 0, 0]);
    assert_eq!(dues(&schedule, 4_000), [0, 0, 340_000]);
    assert_eq!(dues(&schedule, 12_000), [182_000, 78_000, 760_000]);
    assert_eq!(dues(&schedule, 24_000), [539_000, 231_000, 1_270_000]);
    let names: Vec<&[u8]> = schedule.plan.lines.iter().map(|line| line.name.as_slice()).collect();
    assert_eq!(names, ["Zoé Marchetti".as_bytes(), b"Idris Bello", b"Paper Lanterns Records"]);
}

#[test]
fn what_changed_is_said() {
    let old = Old::read(&template("old-label")).unwrap();
    let report = text(adopt(&old, &plan()).report(&old));
    // The date is kept as a number, the hidden costs show, the contacts stay at home.
    assert!(report.contains(r#""cell":"B2","reason":"changes_by_itself""#), "{report}");
    assert!(report.contains(r#""used":false"#), "{report}");
    assert!(report.contains(r#""shown":[{"kind":"sheet","sheet":"Costs","what":""}]"#), "{report}");
    assert!(report.contains(r#""leftOut":["Contacts"]"#), "{report}");
    assert!(report.contains(r#""problems":[]"#), "{report}");
}

#[test]
fn the_preview_is_what_the_contract_will_pay() {
    let old = Old::read(&template("old-label")).unwrap();
    let mut plan = plan();
    for (before, paid) in [(None, None), (Some(12_000), None), (None, Some(1_000)), (Some(12_000), Some(2_500))] {
        plan.before = before.map(Number::from_int);
        plan.lines[0].paid = paid.map(Number::from_int);
        let (_, schedule) = made(&plan);
        for total in [0, 500, 12_000, 50_000] {
            let shown = text(try_out(&old, &plan, &[Number::from_int(total as i64)]));
            let shown: Vec<i128> = shown
                .trim_matches(['[', ']'])
                .split(',')
                .map(|amount| (amount.trim_matches('"').parse::<f64>().unwrap() * 100.0).round() as i128)
                .collect();
            assert_eq!(shown, dues(&schedule, total), "{before:?} {paid:?} {total}");
        }
    }
}

#[test]
fn money_from_before_is_not_paid_again() {
    let mut plan = plan();
    plan.before = Some(Number::from_int(12_000));
    let (_, schedule) = made(&plan);
    assert_eq!(dues(&schedule, 0), [0, 0, 0]);
    // The costs were paid back by the 12,000 of before: everything is shared now.
    assert_eq!(dues(&schedule, 1_000), [29_750, 12_750, 42_500]);
    // An advance larger than what the sheet gives today is taken from what comes next.
    plan.lines[0].paid = Some(Number::from_int(2_000));
    let (_, schedule) = made(&plan);
    assert_eq!(dues(&schedule, 1_000), [11_750, 12_750, 42_500]);
    // Less than what the sheet gives: the contract would owe money it never had.
    plan.lines[0].paid = Some(Number::from_int(1_000));
    let old = Old::read(&template("old-label")).unwrap();
    let adopted = adopt(&old, &plan);
    assert!(adopted.file.is_none());
    assert!(text(adopted.report(&old)).contains("pays_too_much"));
}

#[test]
fn a_fix_replaces_a_typed_cell() {
    let mut plan = plan();
    plan.fixes = vec![(at(0, "B11"), b"5000".to_vec())];
    let (_, schedule) = made(&plan);
    assert_eq!(dues(&schedule, 10_000), [297_500, 127_500, 425_000]);
}

#[test]
fn a_compact_file_pays_the_same() {
    let mut plan = plan();
    let (whole, schedule) = made(&plan);
    plan.compact = true;
    let (small, compact) = made(&plan);
    assert!(small.len() < whole.len());
    assert!(compact.workbook.cells.len() < schedule.workbook.cells.len());
    for total in [0, 3_333, 12_000, 77_777] {
        assert_eq!(dues(&schedule, total), dues(&compact, total));
    }
}

#[test]
fn a_total_that_is_a_formula_is_refused_and_traced() {
    let old = Old::read(&template("old-label")).unwrap();
    let mut wrong = plan();
    wrong.income = at(0, "B7");
    let adopted = adopt(&old, &wrong);
    assert!(adopted.file.is_none());
    assert!(text(adopted.report(&old)).contains("total_not_typed"));
    let trace = text(show::trace(&old, at(0, "B7")));
    assert!(trace.contains(r#""formula":true"#), "{trace}");
    assert!(trace.contains(r#""cell":"B5","value":"12000","onRow":"Received from the distributor""#), "{trace}");
    let trace = text(show::trace(&old, at(0, "B5")));
    for cell in ["B7", "B12", "B13", "C16", "C17", "C18", "C19"] {
        assert!(trace.contains(&format!(r#""cell":"{cell}""#)), "{cell} in {trace}");
    }
}

#[test]
fn a_date_that_decides_a_payment_stops_everything() {
    let old = Old::read(&template("old-label")).unwrap();
    let mut wrong = plan();
    wrong.lines[1].amount = at(0, "B2");
    // It does not depend on the money, and its value is known: kept, and said.
    let report = text(adopt(&old, &wrong).report(&old));
    assert!(report.contains(r#""cell":"B2","reason":"changes_by_itself","value":"#), "{report}");
    assert!(report.contains(r#""used":true"#), "{report}");
}

#[test]
fn every_problem_is_listed_at_once() {
    let reasons = |name: &str| -> Vec<(Reason, String)> {
        let found = problems(&template(name));
        found.iter().map(|one| (one.reason, String::from_utf8(one.cell.clone()).unwrap())).collect()
    };
    let none = String::new;
    assert_eq!(
        reasons("old-label"),
        [
            (Reason::HiddenSheet, none()),
            (Reason::ChangesByItself, "B2".into()),
            (Reason::TotalMissing, none()),
            (Reason::TableMissing, none()),
        ]
    );
    assert_eq!(reasons("film"), []);
    assert_eq!(reasons("template-label"), []);
    assert_eq!(reasons("film-forged"), [(Reason::ValueForged, "C14".into())]);
}

#[test]
fn a_schedule_with_several_mistakes_names_them_all() {
    use engine_web::edit::{edit, Edit, Entry};
    let typed = |cell, text: &str| Edit { at: at(0, cell), entry: Entry::Typed(text.into()) };
    let edits = [typed("D13", "GABC"), typed("A15", ""), typed("C16", "=B4*2"), typed("B4", "=1+1")];
    let file = edit(&template("film"), &edits).unwrap();
    let found = problems(&file);
    let found: Vec<(&str, &[u8])> = found.iter().map(|one| (one.reason.name(), one.cell.as_slice())).collect();
    for (reason, cell) in [("total_not_typed", "B4"), ("bad_address", "D13"), ("payee_unnamed", "A15")] {
        assert!(found.contains(&(reason, cell.as_bytes())), "{reason} at {cell} in {found:?}");
    }
    let file = edit(&template("film"), &edits[2..3]).unwrap();
    let found = problems(&file);
    assert_eq!(found.iter().map(|one| one.reason).collect::<Vec<_>>(), [Reason::PaysTooMuch]);
}

#[test]
fn a_plan_is_read_from_text() {
    let plan = read_plan(
        b"title\tA film\nincome\t0\t5\t2\nbefore\t500\nfix\t1\t2\t3\t0\nline\t0\t7\t3\tGABC\t12.5\tZo\xc3\xa9",
    )
    .unwrap();
    assert_eq!((plan.income, plan.before, plan.compact), (at(0, "B5"), Some(Number::from_int(500)), false));
    assert_eq!(plan.fixes, [(at(1, "C2"), b"0".to_vec())]);
    assert_eq!(plan.lines[0].name, "Zoé".as_bytes());
    assert_eq!(plan.lines[0].paid, Number::parse(b"12.5"));
    assert!(read_plan(b"title\tNo income").is_none());
    assert!(read_plan(b"income\t0\t5").is_none());
}
