//! The tools of the page, on the demonstration files.

use engine::refusal::Position;
use engine::{Reason, Schedule, Snapshot};
use engine_web::edit::{edit, Edit, Entry};
use engine_web::{explain, view};

const ONE: i128 = 10_000_000;

fn template(name: &str) -> Vec<u8> {
    std::fs::read(format!("{}/../../templates/{name}.xlsx", env!("CARGO_MANIFEST_DIR"))).unwrap()
}

/// A cell of the first sheet, by its name.
fn at(cell: &str) -> Position {
    let column = (cell.as_bytes()[0] - b'A' + 1) as u32;
    Position { sheet: 0, row: cell[1..].parse().unwrap(), column }
}

fn typed(cell: &str, text: &str) -> Edit {
    Edit { at: at(cell), entry: Entry::Typed(text.into()) }
}

fn forged(cell: &str, text: &str) -> Edit {
    Edit { at: at(cell), entry: Entry::Forged(text.into()) }
}

fn snapshot(schedule: &Schedule) -> Snapshot {
    Snapshot::new(schedule, Vec::new())
}

fn text(json: engine_web::Json) -> String {
    String::from_utf8(json.write()).unwrap()
}

#[test]
fn nothing_changed_is_the_same_schedule() {
    for name in ["film", "film-with-note", "template-film", "template-label"] {
        let original = template(name);
        let copy = edit(&original, &[]).unwrap();
        let (a, b) = (Schedule::read(&original).unwrap(), Schedule::read(&copy).unwrap());
        assert_eq!(a.plan, b.plan, "{name}");
        assert_eq!(snapshot(&a).changes_to(&snapshot(&b)).count, 0, "{name}");
    }
}

#[test]
fn a_rate_typed_in_the_page_is_the_file_made_with_libreoffice() {
    let expected = Schedule::read(&template("film-45-percent")).unwrap();
    for rate in ["0.45", "45%", "45 %", " 0.45 "] {
        let mine = Schedule::read(&edit(&template("film"), &[typed("B9", rate)]).unwrap()).unwrap();
        assert_eq!(mine.plan, expected.plan, "{rate:?}");
        assert_eq!(snapshot(&mine).changes_to(&snapshot(&expected)).count, 0);
    }
}

#[test]
fn a_forged_result_is_named() {
    let forged = edit(&template("film"), &[forged("C14", "1864")]).unwrap();
    let refusal = Schedule::read(&forged).unwrap_err();
    assert_eq!(refusal.reason, Reason::ValueForged);
    assert_eq!((refusal.cell.as_slice(), refusal.found.as_slice()), (b"C14".as_slice(), b"1864".as_slice()));
    let ready_made = Schedule::read(&template("film-forged")).unwrap_err();
    assert_eq!(ready_made, refusal);
}

#[test]
fn what_is_typed_can_be_wrong_and_the_contract_says_why() {
    let film = template("film");
    let refusal = |cell: &str, text: &str| {
        let refusal = Schedule::read(&edit(&film, &[typed(cell, text)]).unwrap()).unwrap_err();
        (refusal.reason, String::from_utf8(refusal.cell.clone()).unwrap())
    };
    assert_eq!(refusal("C14", "=RAND()"), (Reason::ChangesByItself, "C14".into()));
    assert_eq!(refusal("C14", "=(B4"), (Reason::UnsupportedFormula, "C14".into()));
    assert_eq!(refusal("C14", "=C14+1"), (Reason::CircularFormula, "C14".into()));
    assert_eq!(refusal("D14", "nobody").0, Reason::BadAddress);
    assert_eq!(refusal("C13", "=B4").0, Reason::PaysTooMuch);
}

#[test]
fn addresses_and_new_cells_can_be_written() {
    let film = template("film");
    let known = "GAAZI4TCR3TY5OJHCTJC2A4QSY6CJWJH5IAJTGKIN2ER7LBNVKOCCWN7";
    let changed = edit(&film, &[typed("D14", known), typed("A30", "R&D <notes>"), typed("C30", "=B4*2")]).unwrap();
    let schedule = Schedule::read(&changed).unwrap();
    assert_eq!(schedule.plan.lines[2].address, known.as_bytes());
    let grid = text(view::read(&changed, 0));
    assert!(grid.contains(r#""row":30,"column":1,"kind":"text","value":"R&D <notes>""#), "{grid}");
    assert!(grid.contains(r#""row":30,"column":3,"kind":"number","value":"36800","formula":"B4*2""#), "{grid}");
}

#[test]
fn the_page_and_the_contract_give_the_same_amounts() {
    let dues = text(view::dues(&template("film"), 28_400 * ONE).unwrap());
    for amount in [2_840, 14_400, 4_464, 4_464, 2_232] {
        assert!(dues.contains(&format!(r#""due":"{}""#, amount * ONE)), "{amount} in {dues}");
    }
    let compared = text(view::compare(&template("film"), &template("film-45-percent"), 18_400 * ONE).unwrap());
    assert!(compared.contains(r#""cell":"B9","before":"0.4","after":"0.45""#), "{compared}");
    assert_eq!(compared.matches(r#""before":"8640000000","after":"#).count(), 2, "{compared}");
}

/// The page of a contract whose active version breaks for the money received.
#[test]
fn a_line_that_breaks_is_shown_with_the_others() {
    let trap = "=IF(AND(B4>168*168,B4<169*169),\"nothing\",B20-C14-C15)";
    let broken = edit(&template("film"), &[typed("C16", trap)]).unwrap();
    let before = text(view::read(&broken, 18_400 * ONE));
    assert!(before.contains(r#""schedule":"#) && !before.contains(r#""refused":"#), "{before}");
    let now = text(view::read(&broken, 28_400 * ONE));
    assert!(now.contains(r#""schedule":"#) && now.contains(r#""reason":"due_not_a_number""#), "{now}");
    let dues = text(view::dues(&broken, 28_400 * ONE).unwrap());
    assert!(dues.contains(&format!(r#""due":"{}""#, 4_464 * ONE)) && dues.contains(r#""due":"0""#), "{dues}");
    // The correction is a change like another.
    assert!(view::compare(&broken, &template("film"), 28_400 * ONE).is_some());
}

#[test]
fn an_amount_is_explained_from_the_total_to_the_person() {
    let explained = text(explain::explain(&template("film"), 2, 28_400 * ONE).unwrap());
    let steps: Vec<&str> = explained.split(r#""formula":"#).skip(1).collect();
    println!("{explained}");
    // Commission, investors, net profit, then the producer.
    assert_eq!(steps.len(), 4);
    assert!(steps[0].starts_with(r#""ROUND(B4*B7,2)""#));
    assert!(steps[3].starts_with(r#""ROUND(B20*B9,2)""#));
    assert!(explained.contains(r#""label":"Net profit","value":"11160""#));
    // The name of the person, not the note between the name and the amount.
    assert!(explained.contains(r#""label":"Maya Lind, producer""#));
    assert!(explained.contains(r#""isTotal":true"#));
    // Someone who is not in the table.
    assert!(explain::explain(&template("film"), 5, 0).is_none());
}

#[test]
fn damaged_files_get_no_answer_and_no_crash() {
    let film = template("film");
    for cut in (0..film.len()).step_by(97) {
        assert!(edit(&film[..cut], &[typed("B9", "1")]).is_none());
        assert!(explain::explain(&film[..cut], 0, 0).is_none());
    }
}
