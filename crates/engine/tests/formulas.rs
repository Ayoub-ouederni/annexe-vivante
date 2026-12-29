//! What each function and operator gives, one line per case.
//! `libreoffice.rs` does the same on thousands of formulas computed by LibreOffice.

use engine::formula::{compile, Function, Names};
use engine::number::Number;
use engine::program::{Cells, Content, Program};
use engine::refusal::{Position, Reason};
use engine::value::Value;
use std::collections::BTreeSet;

fn number(text: &str) -> Value {
    Value::Number(Number::parse(text.as_bytes()).unwrap())
}

/// The grid every case below works on. Row 5 is empty.
///
/// |   | A      | B     | C  | D     |
/// |---|--------|-------|----|-------|
/// | 1 | 10     | Music | 1  | 100   |
/// | 2 | 20     | Film  | 5  | 200   |
/// | 3 | -3.5   | music | 10 | 300   |
/// | 4 | text   | TRUE  | 20 | 400   |
/// | 6 | 0.1    | #N/A  |    |       |
fn grid() -> Vec<(u32, u32, Value)> {
    let text = |text: &str| Value::Text(text.as_bytes().to_vec());
    vec![
        (1, 1, number("10")),
        (1, 2, text("Music")),
        (1, 3, number("1")),
        (1, 4, number("100")),
        (2, 1, number("20")),
        (2, 2, text("Film")),
        (2, 3, number("5")),
        (2, 4, number("200")),
        (3, 1, number("-3.5")),
        (3, 2, text("music")),
        (3, 3, number("10")),
        (3, 4, number("300")),
        (4, 1, text("text")),
        (4, 2, Value::Bool(true)),
        (4, 3, number("20")),
        (4, 4, number("400")),
        (6, 1, number("0.1")),
        (6, 2, Value::Error(engine::value::Error::NotAvailable)),
    ]
}

fn names() -> Names {
    let mut names = Names::default();
    names.sheets = vec!["Terms".into(), "It's 2".into()];
    for (name, formula) in [("Rate", "Terms!$C$2"), ("Five", "5"), ("Loose", "Terms!C2")] {
        assert!(names.define(name.as_bytes(), None, formula.as_bytes()));
        assert!(!names.define(name.to_uppercase().as_bytes(), None, b"6"));
    }
    names
}

/// The result as shown on screen, or the name of the refusal.
fn result(formula: &str) -> String {
    let mut cells = grid();
    // The formula sits alone, far below.
    cells.push((100, 1, Value::Empty));
    let positions = cells.iter().map(|cell| Position { sheet: 0, row: cell.0, column: cell.1 }).collect();
    let mut contents: Vec<Content> = cells.into_iter().map(|cell| Content::Value(cell.2)).collect();
    let ops = match compile(formula.as_bytes(), &names(), 0) {
        Ok(ops) => ops,
        Err(problem) => return format!("{}: {}", problem.reason.name(), String::from_utf8_lossy(&problem.found)),
    };
    *contents.last_mut().unwrap() = Content::Formula(ops);
    let program = Program::new(Cells::new(positions), contents).unwrap();
    let run = program.run(Number::ZERO, 10_000);
    match run.stuck {
        None => String::from_utf8(run.values.last().unwrap().display()).unwrap(),
        Some(stuck) => stuck.reason.name().into(),
    }
}

/// Every case, with the functions they cover.
const CASES: &[(&str, &str)] = &[
    // Operators and their order
    ("1+2*3", "7"),
    ("(1+2)*3", "9"),
    ("-2^2", "4"),
    ("2^3^2", "64"),
    ("10-4-3", "3"),
    ("100/10/5", "2"),
    ("50%", "0.5"),
    ("200*10%%", "0.2"),
    ("+-+3", "-3"),
    ("1=1", "TRUE"),
    ("1<>1", "FALSE"),
    ("2>=2", "TRUE"),
    ("\"a\"<\"B\"", "TRUE"),
    ("\"x\"&1+1&TRUE", "x2TRUE"),
    ("1+1=2", "TRUE"),
    ("0.1+0.2=0.3", "TRUE"),
    ("0.3-0.2-0.1", "0"),
    ("(0.3-0.2-0.1)*1E20=0", "FALSE"),
    ("1/0", "#DIV/0!"),
    ("\"a\"+1", "#VALUE!"),
    ("\"5\"+1", "6"),
    ("TRUE+1", "2"),
    ("A5+1", "1"),
    ("A5", "0"),
    ("A5=\"\"", "TRUE"),
    ("A5=0", "TRUE"),
    ("#REF!+1", "#REF!"),
    ("B6+1", "#N/A"),
    ("2^-1", "0.5"),
    ("0^-1", "#DIV/0!"),
    ("-1^2", "1"),
    ("1E30^11", "#NUM!"),
    ("\"say \"\"hi\"\"\"", "say \"hi\""),
    ("Rate*2", "10"),
    ("Five+1", "6"),
    ("Terms!A1+terms!a2", "30"),
    ("'It''s 2'!A1+1", "1"),
    ("$A$1+A$2", "30"),
    // One number from many
    ("SUM(A1:A6)", "26.6"),
    ("SUM(A1,A2,5)", "35"),
    ("SUM(\"5\",TRUE)", "6"),
    ("SUM(B1)", "0"),
    ("SUM(A6:B6)", "#N/A"),
    ("SUM(C:C)", "36"),
    ("SUM(1:1)", "111"),
    ("SUM(A5)", "0"),
    ("SUM(D4:C1)", "1036"),
    ("AVERAGE(A1:A3)", "8.83333333333333"),
    ("AVERAGE(A5)", "#DIV/0!"),
    ("COUNT(A1:A6)", "4"),
    ("COUNT(1,\"2\",\"x\")", "2"),
    ("COUNTA(A1:B6)", "10"),
    ("COUNTA(A5:D5)", "0"),
    ("MIN(A1:A6)", "-3.5"),
    ("MAX(A1:A6,50)", "50"),
    ("MIN(A5)", "0"),
    ("MAX(B1:B3)", "0"),
    ("MEDIAN(C1:C4)", "7.5"),
    ("MEDIAN(C1:C3)", "5"),
    ("LARGE(C1:C4,1)", "20"),
    ("LARGE(C1:C4,5)", "#NUM!"),
    ("SMALL(C1:C4,2)", "5"),
    // Rounding
    ("ROUND(2.675,2)", "2.68"),
    ("ROUND(-2.5,0)", "-3"),
    ("ROUND(1234,-2)", "1200"),
    ("ROUNDUP(2.001,2)", "2.01"),
    ("ROUNDUP(-2.1,0)", "-3"),
    ("ROUNDDOWN(2.999,2)", "2.99"),
    ("ROUNDDOWN(-2.9,0)", "-2"),
    ("INT(-2.1)", "-3"),
    ("INT(2.9)", "2"),
    ("TRUNC(-2.9)", "-2"),
    ("TRUNC(2.99,1)", "2.9"),
    ("CEILING(4.1,0.5)", "4.5"),
    ("CEILING(4,0.5)", "4"),
    ("FLOOR(4.9,0.5)", "4.5"),
    ("FLOOR(5,0)", "#DIV/0!"),
    ("ABS(A3)", "3.5"),
    ("SIGN(A3)", "-1"),
    ("SIGN(0)", "0"),
    ("MOD(10,3)", "1"),
    ("MOD(-10,3)", "2"),
    ("MOD(1,0)", "#DIV/0!"),
    ("POWER(2,10)", "1024"),
    // Choices
    ("IF(A1>5,\"yes\",\"no\")", "yes"),
    ("IF(A1>50,1)", "FALSE"),
    ("IF(A1>5,,1)", "0"),
    ("IF(TRUE,A5)", "0"),
    ("IF(\"x\",1,2)", "#VALUE!"),
    ("IF(B6,1,2)", "#N/A"),
    ("IF(FALSE,1/0,7)", "7"),
    ("IFS(A1>50,1,A1>5,2)", "2"),
    ("IFS(A1>50,1)", "#N/A"),
    ("IFERROR(1/0,9)", "9"),
    ("IFERROR(A1,9)", "10"),
    ("AND(TRUE,A1>5)", "TRUE"),
    ("AND(A1:A2,FALSE)", "FALSE"),
    ("AND(B1:B2)", "#VALUE!"),
    ("OR(FALSE,A1>50)", "FALSE"),
    ("OR(C1:C2)", "TRUE"),
    ("NOT(A1>5)", "FALSE"),
    ("CHOOSE(2,\"a\",\"b\")", "b"),
    ("CHOOSE(3,1,2)", "#VALUE!"),
    ("TRUE()", "TRUE"),
    ("FALSE()", "FALSE"),
    ("ISBLANK(A5)", "TRUE"),
    ("ISBLANK(A1)", "FALSE"),
    ("ISNUMBER(A1)", "TRUE"),
    ("ISNUMBER(A4)", "FALSE"),
    ("ISERROR(B6)", "TRUE"),
    ("ISERROR(A1)", "FALSE"),
    // Lookups
    ("VLOOKUP(5,C1:D4,2,FALSE)", "200"),
    ("VLOOKUP(7,C1:D4,2)", "200"),
    ("VLOOKUP(0,C1:D4,2)", "#N/A"),
    ("VLOOKUP(5,C1:D4,3,0)", "#REF!"),
    ("VLOOKUP(\"MUSIC\",B1:D4,3,FALSE)", "100"),
    ("HLOOKUP(1,C1:D4,3,FALSE)", "10"),
    ("INDEX(A1:D4,2,4)", "200"),
    ("INDEX(D1:D4,3)", "300"),
    ("INDEX(A1:D1,4)", "100"),
    ("INDEX(A1:D4,9,1)", "#REF!"),
    ("MATCH(10,C1:C4,0)", "3"),
    ("MATCH(12,C1:C4)", "3"),
    ("MATCH(12,C1:C4,0)", "#N/A"),
    ("INDEX(D1:D4,MATCH(\"film\",B1:B4,0))", "200"),
    // Conditional sums
    ("SUMIF(B1:B4,\"music\",D1:D4)", "400"),
    ("SUMIF(C1:C4,\">=5\")", "35"),
    ("SUMIF(C1:C4,5,D1:D4)", "200"),
    ("SUMIF(B1:B4,\"<>Film\",D1:D4)", "800"),
    ("SUMIFS(D1:D4,C1:C4,\">1\",B1:B4,\"music\")", "300"),
    ("COUNTIF(C1:C6,\">4\")", "3"),
    ("COUNTIF(A1:A6,\"<>text\")", "5"),
    ("SUMPRODUCT(C1:C4,D1:D4)", "12100"),
    ("SUMPRODUCT(A1:A4,C1:C4)", "75"),
    ("SUMPRODUCT(A1:A4,C1:C3)", "#VALUE!"),
    // Refused rather than guessed
    ("SQRT(4)", "unknown_function: SQRT"),
    ("NOW()", "changes_by_itself: NOW"),
    ("4^0.5", "unsupported_formula"),
    ("0^0", "unsupported_formula"),
    ("A1:A3+1", "unsupported_formula"),
    ("IFERROR(4^0.5,1)", "unsupported_formula"),
    ("VLOOKUP(\"mu*\",B1:D4,3,FALSE)", "unsupported_formula"),
    ("AND(\"TRUE\")", "unsupported_formula"),
    ("\"1,000\"+1", "unsupported_formula"),
    ("LARGE(C1:C4,1.5)", "unsupported_formula"),
    ("TRUE>1", "unsupported_formula"),
    ("B4=\"x\"", "unsupported_formula"),
    ("ISNUMBER(B4)", "unsupported_formula"),
    ("MOD(1E11,7)", "unsupported_formula"),
    ("SUM(B1:B4)", "unsupported_formula"),
    ("COUNT(B1:B4)", "unsupported_formula"),
    ("SUMPRODUCT(B1:B4,C1:C4)", "unsupported_formula"),
    ("COUNTIF(C1:C4,B6)", "unsupported_formula"),
    ("ROUND(1,99)", "unsupported_formula"),
    ("MATCH(5,A1:A6)", "unsupported_formula"),
    ("Loose+1", "unsupported_formula: Loose"),
    ("Nobody+1", "unsupported_formula: Nobody"),
    ("[1]Sheet!A1", "unsupported_formula: [1]Sheet!A1"),
    ("Table1[Amount]", "unsupported_formula: Table1[Amount]"),
    ("{1,2}", "unsupported_formula: {1,2}"),
    ("SUM(A1", "unsupported_formula: SUM(A1"),
    ("ROUND(1)", "unsupported_formula: ROUND(1)"),
    ("", "unsupported_formula: "),
    ("Gone!A1", "unsupported_formula: Gone!A1"),
];

#[test]
fn every_case_gives_the_expected_result() {
    let wrong: Vec<String> = CASES
        .iter()
        .filter_map(|(formula, expected)| {
            let found = result(formula);
            (found != *expected).then(|| format!("={formula} gives {found}, expected {expected}"))
        })
        .collect();
    assert!(wrong.is_empty(), "\n{}", wrong.join("\n"));
}

#[test]
fn every_function_has_a_case() {
    let tested: String = CASES.iter().map(|case| format!(" {}", case.0)).collect();
    let missing: BTreeSet<String> = Function::names()
        .map(|name| String::from_utf8(name.to_vec()).unwrap())
        .filter(|name| !tested.contains(&format!(" {name}(")))
        .collect();
    assert!(missing.is_empty(), "{missing:?}");
}

#[test]
fn deep_nesting_is_refused_without_exhausting_the_stack() {
    let nested = |depth: usize| format!("{}1{}", "(".repeat(depth), ")".repeat(depth));
    assert_eq!(result(&nested(20)), "1");
    assert!(result(&nested(3_000)).starts_with("unsupported_formula"));
    assert!(result(&"-".repeat(3_000)).starts_with("unsupported_formula"));
    assert_eq!(compile(&[b'1'; 9_000], &names(), 0).unwrap_err().reason, Reason::TooMuchWork);
}
