//! From a file to amounts, on the real templates written by LibreOffice.

mod common;
use common::*;
use engine::refusal::cell_name;
use engine::{in_turn, DueProblem, Plan, Reason, Schedule};

/// The amounts, when nothing is wrong with them.
fn paid(schedule: &Schedule, units: i128) -> Vec<i128> {
    let dues = schedule.plan.dues(units);
    assert_eq!(dues.problem, None, "for {units} units");
    dues.amounts
}

fn dues(schedule: &Schedule, total: i128) -> Vec<i128> {
    paid(schedule, total * 10_000_000).iter().map(|units| units / 10_000_000).collect()
}

#[test]
fn the_film_template_pays_the_announced_amounts() {
    let film = Schedule::read(&template("film.xlsx")).unwrap();
    assert_eq!(dues(&film, 18_400), [1_840, 14_400, 864, 864, 432]);
    assert_eq!(dues(&film, 28_400), [2_840, 14_400, 4_464, 4_464, 2_232]);
    assert_eq!(dues(&film, 0), [0; 5]);
    assert_eq!(film.formulas, 8);
    assert_eq!(film.workbook.sheet_name(film.total_at), b"Recoupment schedule");
    let names: Vec<String> = film.plan.lines.iter().map(|line| text(&line.name)).collect();
    assert_eq!(
        names,
        [
            "Northlight Distribution",
            "Investors",
            "Maya Lind, producer",
            "Tom Okafor, director",
            "Ines Duarte, composer"
        ]
    );
}

#[test]
fn every_template_is_accepted_and_survives_storage() {
    for name in ["film.xlsx", "film-45-percent.xlsx", "template-film.xlsx", "template-label.xlsx"] {
        let schedule = Schedule::read(&template(name)).unwrap_or_else(|refusal| panic!("{name}: {}", shown(&refusal)));
        let stored = schedule.plan.encode();
        assert_eq!(Plan::decode(&stored).as_ref(), Some(&schedule.plan), "{name}");
        // A damaged plan is noticed, never misread as another one of the same length.
        for length in 0..stored.len() {
            assert_eq!(Plan::decode(&stored[..length]), None, "{name} cut at {length}");
        }
    }
}

#[test]
fn a_hand_made_schedule_works_too() {
    let schedule = small_with(&[]).read().unwrap();
    assert_eq!(dues(&schedule, 1_000), [100, 500, 400]);
    assert_eq!(dues(&schedule, 200), [20, 180, 0]);
    // Only what matters for the payments is kept.
    assert_eq!(schedule.plan.program.contents.len(), 5);
}

#[test]
fn cents_are_cut_down_and_never_created() {
    let schedule = small_with(&[("B2", "0.333333", ""), ("B5", "=B1*B2", "333.333"), ("B7", "=B1-B5-B6", "166.667")])
        .read()
        .unwrap();
    let dues = paid(&schedule, 10_000_001);
    assert_eq!(dues, [3_333_330, 6_666_670, 0]);
    assert!(dues.iter().sum::<i128>() <= 10_000_001);
}

/// Fine for every total tried on arrival, wrong above ten billion: the line that breaks gets
/// nothing, and the others are paid.
#[test]
fn a_line_that_breaks_later_breaks_alone() {
    const LATER: i128 = 20_000_000_000 * 10_000_000;
    let broken = |line: Line<'static>| {
        let schedule = small_with(&[line]).read().unwrap();
        assert_eq!(dues(&schedule, 1_000), [100, 500, 400]);
        let dues = schedule.plan.dues(LATER);
        (dues.amounts.iter().map(|units| units / 10_000_000).collect::<Vec<_>>(), dues.problem.unwrap())
    };
    let (commission, loan) = (2_000_000_000, 500);
    let rest = 18_000_000_000 - loan;
    let negative = ("B7", "=IF(B1>10000000000,-1,B1-B5-B6)", "400");
    assert_eq!(broken(negative), (vec![commission, loan, 0], DueProblem::Negative(2, b"-1".to_vec())));
    let words = ("B7", "=IF(B1>10000000000,\"later\",B1-B5-B6)", "400");
    assert_eq!(broken(words), (vec![commission, loan, 0], DueProblem::NotANumber(2, b"later".to_vec())));
    // With ten digits before the point, spreadsheets do not agree on `MOD`. No guess, even
    // when the formula has a value ready in case of error.
    let doubt = ("B7", "=B1-B5-B6+0*IFERROR(MOD(B1,7),0)", "400");
    assert_eq!(broken(doubt), (vec![commission, loan, 0], DueProblem::Stuck(Reason::UnsupportedFormula)));
    // Too much for everyone: the last line has what is left.
    let greedy = ("B7", "=IF(B1>10000000000,B1,B1-B5-B6)", "400");
    assert_eq!(broken(greedy), (vec![commission, loan, rest], DueProblem::TooMuch(b"22000000500".to_vec())));
    let schedule = small_with(&[]).read().unwrap();
    let beyond = schedule.plan.dues(i128::MAX);
    assert_eq!((beyond.amounts, beyond.problem), (vec![0; 3], Some(DueProblem::Stuck(Reason::NumberOutOfRange))));
}

/// Whoever changed their calculation last is served last.
#[test]
fn the_order_of_service_follows_the_signatures() {
    let change = |old: &Plan, line: Line<'static>| {
        // Here nobody's line reads the line of somebody else.
        let apart = [("B6", "=MIN(500,B1*0.9)", "500"), ("B7", "=MAX(0,B1*0.9-500)", "400"), line];
        let mut plan = small_with(&apart).read().unwrap().plan;
        plan.serve(&in_turn(&old.parties(&sha256), &plan.parties(&sha256)));
        assert_eq!(Plan::decode(&plan.encode()).as_ref(), Some(&plan));
        plan
    };
    let order = |plan: &Plan| plan.lines.iter().map(|line| text(&line.name)).collect::<Vec<_>>();
    let first = change(&small_with(&[]).read().unwrap().plan, ("B5", "=B1*B2", "100"));
    // Alice did not change. Basil and Chloe did, both at once.
    assert_eq!(order(&first), ["Alice", "Basil", "Chloe"]);
    // Alice wants everything above ten billion.
    let second = change(&first, ("B5", "=IF(B1>10000000000,B1,B1*B2)", "100"));
    assert_eq!(order(&second), ["Basil", "Chloe", "Alice"]);
    // She gets what the others leave, which is what she had before.
    let amounts = second.dues(20_000_000_000 * 10_000_000).amounts;
    assert_eq!(
        amounts.iter().map(|units| units / 10_000_000).collect::<Vec<_>>(),
        [500, 17_999_999_500, 2_000_000_000]
    );
    // She takes it back, and stays last. When nobody changes, everybody keeps their place.
    let third = change(&second, ("B5", "=B1*B2", "100"));
    assert_eq!(order(&third), ["Basil", "Chloe", "Alice"]);
    assert_eq!(order(&change(&third, ("B5", "=B1*0.1", "100"))), ["Basil", "Chloe", "Alice"]);
    assert_eq!(order(&change(&third, ("B6", "=MIN(400,B1*0.9)", "400"))), ["Chloe", "Alice", "Basil"]);
}

/// Real money does not come in whole cents: a swap or an interest leaves seven decimals.
#[test]
fn the_templates_share_any_amount() {
    let mut dice = Dice(0x5eed);
    for name in ["film.xlsx", "film-45-percent.xlsx", "template-film.xlsx", "template-label.xlsx"] {
        let schedule = Schedule::read(&template(name)).unwrap();
        for i in 0..3_000 {
            let most: usize = [100_000, 25_000, 220_000][i % 3] * 10_000_000;
            let total = 1 + dice.below(most) as i128;
            let shared: i128 = paid(&schedule, total).iter().sum();
            // Every template gives everything to somebody. Only units are lost in the cuts.
            assert!(total - shared < 10, "{name}: {shared} out of {total}");
        }
    }
}

#[test]
fn the_layout_is_free() {
    // Table on another sheet, columns in another order, extra columns, capitals, spaces and
    // a space that is not one.
    let table = [
        ("B2", " STELLAR address ", ""),
        ("C2", "Notes", ""),
        ("D2", "PAYEE", ""),
        ("E2", "due\u{a0}TO date:", ""),
        ("B3", ALICE, ""),
        ("C3", "hello", ""),
        ("D3", "Alice", ""),
        ("E3", "=Terms!C9/2", "50"),
        ("B4", ALICE, ""),
        ("D4", "Alice again", ""),
        ("E4", "=Terms!C9/4", "25"),
        ("D6", "Not a payee: the table ended above", ""),
    ];
    let book = Book::new(&[("B9", "total received to DATE ", ""), ("C9", "100", "")]).sheet("People", "", &table);
    let schedule = book.read().unwrap();
    assert_eq!(dues(&schedule, 1_000), [500, 250]);
    assert_eq!(schedule.plan.parties(&sha256).len(), 1, "one person, two lines");
}

/// Every rule of docs/FORMAT.md, broken once.
#[test]
fn each_broken_rule_has_its_own_name() {
    let refusal = |book: Book| shown(&book.read().unwrap_err());
    let small = |changes: &[Line<'static>]| refusal(small_with(changes));
    let cases = [
        (small(&[("A1", "Total", "")]), "total_missing"),
        (small(&[("A9", "Total received to date", "")]), "total_twice Terms!A9"),
        (small(&[("B1", "=500+500", "1000")]), "total_not_typed Terms!B1 500+500"),
        (small(&[("B1", "a lot", ""), ("B5", "0", ""), ("B6", "0", ""), ("B7", "0", "")]), "total_not_typed Terms!B1 a lot"),
        (small(&[("B1", "-1", ""), ("B5", "=B1*B2", "-0.1"), ("B6", "=MIN(500,B1-B5)", "-0.9"), ("B7", "=B1-B5-B6", "0")]), "total_not_typed Terms!B1 -1"),
        (small(&[("C4", "Address", "")]), "table_missing"),
        (small(&[("A9", "Payee", ""), ("B9", "Due to date", ""), ("C9", "Stellar address", "")]), "table_twice Terms!C9"),
        (small(&[("A5", " ", "")]), "payee_unnamed Terms!A5"),
        (small(&[("C6", "GD2JODIIXOPLIFFJZTTULB2BCUZPBPOSHGIFNWF4PVR5IVXBMVX2V5TA", "")]), "bad_address Terms!C6 GD2JODIIXOPLIFFJZTTULB2BCUZPBPOSHGIFNWF4PVR5IVXBMVX2V5TA|a typed G... or C... address"),
        (small(&[("C6", "=C5", ALICE)]), "bad_address Terms!C6 GB5BDYC62FAJAAQGPVBFYWTAW4GFXKSTL4SJ5KEP2Y4YGV6DOZJCCI3V|a typed G... or C... address"),
        (small(&[("B5", "=B9", "")]), "never_calculated Terms!B5 |0"),
        (small(&[("B5", "ten", ""), ("B6", "500", ""), ("B7", "400", "")]), "due_not_a_number Terms!B5 ten|for a total of 1000"),
        (small(&[("B7", "=B1-B5-500", "400")]), "due_negative Terms!B7 -499.1|for a total of 1"),
        (small(&[("B7", "=B1-B5", "900")]), "pays_too_much Terms!B5 1500|for a total of 1000"),
        (small(&[("B7", "400", "")]), "pays_too_much Terms!B5 401|for a total of 1"),
        (small(&[("B5", "=B1*B2", "100.01")]), "value_forged Terms!B5 100.01|100"),
        (small(&[("B7", "=B7+1", "400")]), "circular_formula Terms!B7 B7+1"),
        (small(&[("B7", "=TODAY()-TODAY()", "0")]), "changes_by_itself Terms!B7 TODAY"),
        (small(&[("B7", "=XIRR(B5,B6)", "0")]), "unknown_function Terms!B7 XIRR"),
        (small(&[("B1", "1e400", "")]), "number_out_of_range Terms!B1 1e400"),
        (refusal(Book::new(&[("A1", "Total received to date", ""), ("B1", "1", ""), ("A3", "Payee", ""), ("B3", "Due to date", ""), ("C3", "Stellar address", "")])), "no_payees Terms!A3"),
        (refusal(Book::new(&[])), "total_missing"),
    ];
    let wrong: Vec<_> = cases.iter().filter(|(found, expected)| found != expected).collect();
    assert!(wrong.is_empty(), "{wrong:#?}");
}

#[test]
fn a_file_without_any_result_was_never_opened_by_a_spreadsheet() {
    let raw = sheet_data(&SMALL).replace("<v>100</v>", "").replace("<v>500</v>", "").replace("<v>400</v>", "");
    assert_eq!(shown(&Book::raw(&raw).read().unwrap_err()), "never_calculated");
}

#[test]
fn too_many_payees_or_cells() {
    let mut lines: Vec<(String, String)> =
        vec![("A1".into(), "Total received to date".into()), ("B1".into(), "0".into())];
    lines
        .extend([("A2", "Payee"), ("B2", "Due to date"), ("C2", "Stellar address")].map(|(a, b)| (a.into(), b.into())));
    for row in 3..44 {
        lines.extend([
            (format!("A{row}"), "Someone".into()),
            (format!("B{row}"), "0".into()),
            (format!("C{row}"), ALICE.into()),
        ]);
    }
    let book = |lines: &[(String, String)]| {
        Book::new(&lines.iter().map(|line| (line.0.as_str(), line.1.as_str(), "")).collect::<Vec<_>>())
    };
    assert_eq!(shown(&book(&lines).read().unwrap_err()), "too_many_payees Terms!A43");
    assert_eq!(book(&lines[..lines.len() - 3]).read().unwrap().plan.lines.len(), 40);
    let many = |count: u32| {
        let cells = (1..=count).map(|column| (String::from_utf8(cell_name(50, column)).unwrap(), "1".into()));
        lines[..lines.len() - 3].iter().cloned().chain(cells).collect::<Vec<_>>()
    };
    assert!(shown(&book(&many(1_500)).read().unwrap_err()).starts_with("too_many_cells Terms!"));
    assert!(book(&many(1_300)).read().is_ok());
}
