//! Who must sign a new version, and which cells it names.

mod common;
use common::*;
use engine::{Schedule, Snapshot};

fn film(name: &str) -> Schedule {
    Schedule::read(&template(name)).unwrap()
}

/// The names of the people whose calculation differs.
fn touched(old: &Schedule, new: &Schedule) -> Vec<String> {
    let (before, after) = (old.plan.parties(&sha256), new.plan.parties(&sha256));
    let name = |schedule: &Schedule, address| {
        text(&schedule.plan.lines.iter().find(|line| line.address == address).unwrap().name)
    };
    let mut names: Vec<String> = Vec::new();
    for party in &before {
        if !after.contains(party) {
            names.push(name(old, party.address));
        }
    }
    for party in &after {
        if !before.iter().any(|other| other.address == party.address) {
            names.push(name(new, party.address));
        }
    }
    names
}

/// `cell: before -> after`, one per change.
fn changes(old: &Schedule, new: &Schedule) -> Vec<String> {
    // Through the stored form, as in the contract.
    let stored = |schedule: &Schedule| Snapshot::decode(&Snapshot::of(schedule).encode()).unwrap();
    let changes = stored(old).changes_to(&stored(new));
    assert!(changes.count as usize >= changes.list.len());
    changes.list.iter().map(|c| format!("{}: {} -> {}", text(&c.cell), text(&c.before), text(&c.after))).collect()
}

fn small(edits: &[Line<'static>]) -> Schedule {
    small_with(edits).read().unwrap_or_else(|refusal| panic!("{}", shown(&refusal)))
}

#[test]
fn forty_five_percent_names_the_cell_and_the_three_people() {
    let (old, new) = (film("film.xlsx"), film("film-45-percent.xlsx"));
    assert_eq!(changes(&old, &new), ["B9: 0.4 -> 0.45"]);
    assert_eq!(touched(&old, &new), ["Maya Lind, producer", "Tom Okafor, director", "Ines Duarte, composer"]);
}

#[test]
fn the_same_file_changes_nothing() {
    let (old, new) = (film("film.xlsx"), film("film.xlsx"));
    assert!(changes(&old, &new).is_empty());
    assert!(touched(&old, &new).is_empty());
}

#[test]
fn typing_another_total_in_the_file_is_not_a_change() {
    let new = small(&[("B1", "2000", ""), ("B5", "=B1*B2", "200"), ("B7", "=B1-B5-B6", "1300")]);
    assert!(changes(&small(&[]), &new).is_empty());
    assert!(touched(&small(&[]), &new).is_empty());
}

/// The small schedule with one row more above the table.
fn with_a_row(content: &[Line<'static>]) -> Schedule {
    let mut lines: Vec<Line> = vec![SMALL[0], SMALL[1], SMALL[2], SMALL[3]];
    lines.extend(content);
    lines.extend([
        ("A5", "Payee", ""),
        ("B5", "Due to date", ""),
        ("C5", "Stellar address", ""),
        ("A6", "Alice", ""),
        ("B6", "=B1*B2", "100"),
        ("C6", ALICE, ""),
        ("A7", "Basil", ""),
        ("B7", "=MIN(500,B1-B6)", "500"),
        ("C7", BASIL, ""),
        ("A8", "Chloe", ""),
        ("B8", "=B1-B6-B7", "400"),
        ("C8", CHLOE, ""),
    ]);
    Book::new(&lines).read().unwrap()
}

#[test]
fn an_inserted_row_needs_no_signature_and_is_not_twenty_changes() {
    let old = small(&[]);
    assert!(changes(&old, &with_a_row(&[])).is_empty());
    assert!(touched(&old, &with_a_row(&[])).is_empty());
    let with_note = with_a_row(&[("A3", "A note", "")]);
    assert_eq!(changes(&old, &with_note), ["A3:  -> A note"]);
    assert!(touched(&old, &with_note).is_empty());
    // And back.
    assert_eq!(changes(&with_note, &old), ["A3: A note -> "]);
    assert!(touched(&with_note, &old).is_empty());
}

#[test]
fn only_the_person_concerned_is_asked() {
    let old = small(&[]);
    // Same results today, different ones tomorrow: Chloe is asked, not the others.
    let capped = small(&[("B7", "=MIN(400,B1-B5-B6)", "400")]);
    assert_eq!(touched(&old, &capped), ["Chloe"]);
    assert_eq!(changes(&old, &capped), ["B7: =B1-B5-B6 -> =MIN(400,B1-B5-B6)"]);
    // A label is only a label.
    let renamed = small(&[("A2", "Sales commission", "")]);
    assert!(touched(&old, &renamed).is_empty());
    assert_eq!(changes(&old, &renamed), ["A2: Commission -> Sales commission"]);
}

#[test]
fn a_new_address_concerns_the_one_who_leaves_and_the_one_who_comes() {
    const DANA: &str = "CDLZFC3SYJYDZT7K67VZ75HPJVIEUVNIXF47ZG2FB2RMQQVU2HHGCYSC";
    let new = small(&[("A7", "Dana", ""), ("C7", DANA, "")]);
    assert_eq!(touched(&small(&[]), &new), ["Chloe", "Dana"]);
    // Swapping two people concerns both.
    let swapped = small(&[("C5", BASIL, ""), ("C6", ALICE, "")]);
    assert_eq!(touched(&small(&[]), &swapped).len(), 2);
}

#[test]
fn a_change_far_up_the_chain_is_felt() {
    // Alice's rate also sets what is left for the others.
    let new = small(&[("B2", "0.2", ""), ("B5", "=B1*B2", "200"), ("B7", "=B1-B5-B6", "300")]);
    assert_eq!(touched(&small(&[]), &new), ["Alice", "Basil", "Chloe"]);
}

#[test]
fn moving_a_sum_or_its_labels_is_free_but_adding_a_number_is_not() {
    let summed = |lines: &[Line<'static>], formula: &'static str| {
        let mut all = lines.to_vec();
        all.push(("B5", formula, "30"));
        small(&[all.as_slice(), &[("B6", "=MIN(500,B1-B5)", "500"), ("B7", "=B1-B5-B6", "470")]].concat())
    };
    let old = summed(&[("E1", "10", ""), ("E2", "20", "")], "=MIN(B1,SUM(E1:E4))");
    let moved = summed(&[("E1", "10", ""), ("E2", "a label", ""), ("E4", "20", "")], "=MIN(B1,SUM(E1:E9))");
    assert!(touched(&old, &moved).is_empty());
    let added = summed(&[("E1", "10", ""), ("E2", "15", ""), ("E3", "5", "")], "=MIN(B1,SUM(E1:E4))");
    assert_eq!(touched(&old, &added), ["Alice", "Basil", "Chloe"]);
}

#[test]
fn the_list_stops_but_the_count_goes_on() {
    let lines = |value: &'static str| -> Vec<Line<'static>> {
        const CELLS: [&str; 30] = [
            "E10", "E11", "E12", "E13", "E14", "E15", "E16", "E17", "E18", "E19", "E20", "E21", "E22", "E23", "E24",
            "E25", "E26", "E27", "E28", "E29", "E30", "E31", "E32", "E33", "E34", "E35", "E36", "E37", "E38", "E39",
        ];
        CELLS.iter().map(|cell| (*cell, value, "")).collect()
    };
    let (old, new) = (Snapshot::of(&small(&lines("1"))), Snapshot::of(&small(&lines("2"))));
    let changes = old.changes_to(&new);
    assert_eq!((changes.count, changes.list.len()), (30, 20));
}

/// What does not depend on the total is replaced by its result before anything is compared.
#[test]
fn a_constant_written_in_another_way_changes_nobody() {
    let old = small_with(&[]).read().unwrap();
    let new = small_with(&[("B2", "=0.2/D2", "0.1"), ("D2", "2", "")]).read().unwrap();
    assert_eq!(old.plan.parties(&sha256), new.plan.parties(&sha256));
    assert_eq!(new.plan.program.order.len(), 3);
    let changes = Snapshot::of(&old).changes_to(&Snapshot::of(&new));
    assert_eq!(changes.count, 2);
}
