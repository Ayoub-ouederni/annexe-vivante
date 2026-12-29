//! What the compiled contract costs, against the limits of the network.
//!
//! `cargo test -p schedule --test costs -- --nocapture` prints the tables of docs/COSTS.md.
//! `WORKBOOKS=<folder> cargo test -p schedule --test costs -- --ignored --nocapture` tries every
//! `.xlsx` file of a folder.
//! `SAVE_SHEETS=<folder>` keeps the largest sheets, for scripts/measure.ts.

mod common;
use common::sheets::{everything, somebody, two_people, Shape, SHAPES};
use common::*;
use engine::package::Archive;
use schedule::Verdict;
use soroban_sdk::{vec, xdr::ToXdr, Address, Env, IntoVal, Val};
use std::fmt::Write;

const INSTRUCTIONS: i64 = 400_000_000;
const MEMORY: i64 = 40 * 1024 * 1024;
const WRITES: u32 = 200;
const WRITTEN: u32 = 132_096;
const EVENTS: u32 = 16_384;

fn compiled() -> std::vec::Vec<u8> {
    let default = concat!(env!("CARGO_MANIFEST_DIR"), "/../../prebuilt/schedule.wasm");
    let path = std::env::var("SCHEDULE_WASM").unwrap_or(default.into());
    std::fs::read(&path).unwrap_or_else(|error| panic!("{path}: {error}"))
}

fn world() -> World {
    let wasm = compiled();
    let world = World::with(|env, arguments| env.register(wasm.as_slice(), arguments));
    world.people.iter().for_each(|person| world.trust(person));
    world
}

/// Adds a line to a table and checks the last call, and its answer, against every limit.
fn measure(world: &World, table: &mut std::string::String, what: &str, answer: impl IntoVal<Env, Val>) {
    let spent = world.env.cost_estimate().resources();
    // The network counts events and the answer together.
    let events = spent.contract_events_size_bytes + answer.to_xdr(&world.env).len();
    writeln!(
        table,
        "{what:52} {:>6.1} M {:>5.1} MB {:>4} entries {:>7} bytes {:>6} said",
        spent.instructions as f64 / 1e6,
        spent.mem_bytes as f64 / 1e6,
        spent.write_entries,
        spent.write_bytes,
        events,
    )
    .unwrap();
    let fits = spent.instructions < INSTRUCTIONS
        && spent.mem_bytes < MEMORY
        && spent.write_entries <= WRITES
        && spent.write_bytes <= WRITTEN
        && events <= EVENTS;
    if !fits {
        writeln!(table, "    ^^^^ OVER A LIMIT").unwrap();
    }
}

fn conclude(table: std::string::String) {
    println!("{table}");
    assert!(!table.contains("OVER A LIMIT"), "{table}");
}

#[test]
fn the_demonstration_is_far_from_the_limits() {
    let (world, mut table) = (world(), std::string::String::new());
    let mut propose = |what: &str, name: &str| {
        let verdict = world.propose(&world.owner, &template(name));
        measure(&world, &mut table, what, verdict.clone());
        verdict
    };
    let Verdict::Waiting(proposal) = propose("propose, first version", "film") else { panic!() };
    propose("propose, forged", "film-forged");
    let signed = world.contract.sign(&proposal.review.must_sign, &proposal.review.file_hash);
    measure(&world, &mut table, "sign, five people", signed);
    world.income(18_400 * ONE);
    let paid = world.contract.distribute();
    measure(&world, &mut table, "distribute, five people", paid);
    let status = world.contract.status();
    measure(&world, &mut table, "status", status);
    let verdict = world.propose(&world.owner, &template("film-45-percent"));
    measure(&world, &mut table, "propose, 45 %", verdict);
    conclude(table);
}

/// The largest size the engine accepts, and what it says one step further.
fn largest(shape: &Shape) -> (usize, std::string::String) {
    let refusal = |size: usize| engine::Schedule::read(&(shape.1)(size, 6).file(6)).err();
    let (mut fits, mut fails) = (40, 100_000);
    assert_eq!(refusal(fits), None, "{}", shape.0);
    while fails - fits > 1 + fits / 100 {
        let middle = (((fits * fails) as f64).sqrt() as usize).clamp(fits + 1, fails - 1);
        match refusal(middle) {
            None => fits = middle,
            Some(_) => fails = middle,
        }
    }
    (fits, refusal(fails).unwrap().reason.name().into())
}

fn propose_in_parts(world: &World, table: &mut std::string::String, what: &str, file: &[u8]) -> Verdict {
    let mut parts = vec![&world.env];
    for part in file.chunks(60_000) {
        parts.push_back(world.contract.put_part(&world.bytes(part)));
    }
    let verdict = world.contract.propose_parts(&world.owner, &world.hash(file), &parts);
    measure(world, table, what, verdict.clone());
    verdict
}

#[test]
fn the_longest_answers_fit() {
    let (world, mut table) = (world(), std::string::String::new());
    let first = propose_in_parts(&world, &mut table, "forty people, first version", &everything(100));
    let Verdict::Waiting(first) = first else { panic!("{first:?}") };
    let signed = world.contract.sign(&first.review.must_sign, &first.review.file_hash);
    measure(&world, &mut table, "sign, forty people", signed);
    let next = propose_in_parts(&world, &mut table, "every cell and every share changes", &everything(200));
    let Verdict::Waiting(next) = next else { panic!("{next:?}") };
    assert_eq!((next.review.must_sign.len(), next.review.change_count, next.review.changes.len()), (40, 65, 20));
    world.income(18_400 * ONE);
    // Nobody can receive: every amount is held.
    let held = world.contract.distribute();
    assert!(held.iter().all(|payment| !payment.delivered));
    measure(&world, &mut table, "distribute, forty people without a trustline", held);
    let status = world.contract.status();
    measure(&world, &mut table, "status", status);
    let signed = world.contract.sign(&next.review.must_sign, &next.review.file_hash);
    measure(&world, &mut table, "sign the change, forty people", signed);
    conclude(table);
}

/// One of two people hides a huge calculation that wakes up for some totals only. The
/// contract stops it, and the other person is paid within the limits of the network.
#[test]
fn a_calculation_cannot_eat_the_time_of_the_others() {
    let (world, mut table) = (world(), std::string::String::new());
    let trap = "+MEDIAN(IF(AND(B$1>175*175,B$1<300*300),E10:E309,0))*0".repeat(15);
    let file = |formula: &str| two_people(&["B$1*0.25", formula], 300);
    let Verdict::Waiting(first) = world.propose(&world.owner, &file("B$1*0.75")) else { panic!() };
    world.contract.sign(&first.review.must_sign, &first.review.file_hash);
    for person in &first.review.must_sign {
        create_account(&world.env, &person);
        world.trust(&person);
    }
    let [honest, cheat] = [0, 1].map(|i| first.review.must_sign.get(i).unwrap());
    let trapped = world.propose(&cheat, &file(&format!("B$1*0.75{trap}")));
    measure(&world, &mut table, "propose the trap", trapped.clone());
    assert_eq!(trapped, Verdict::Active(2));
    world.income(20_000 * ONE);
    let paid = world.contract.distribute();
    measure(&world, &mut table, "distribute, trap asleep", paid);
    assert_eq!((world.balance(&honest), world.balance(&cheat)), (5_000 * ONE, 15_000 * ONE));
    world.income(20_000 * ONE);
    let paid = world.contract.distribute();
    measure(&world, &mut table, "distribute, trap awake", paid);
    let status = world.contract.status();
    assert_eq!(status.problem, Some(schedule::Error::CalculationStuck as u32));
    assert_eq!((world.balance(&honest), world.balance(&cheat)), (10_000 * ONE, 15_000 * ONE));
    // Both totals are in the trap now: the heaviest payment there can be.
    world.income(20_000 * ONE);
    let paid = world.contract.distribute();
    measure(&world, &mut table, "distribute, trap awake twice", paid);
    assert_eq!((world.balance(&honest), world.balance(&cheat)), (15_000 * ONE, 15_000 * ONE));
    conclude(table);
}

fn push_to_the_limit(shape: &Shape) {
    let (size, refusal) = largest(shape);
    let (world, mut table) = (world(), std::string::String::new());
    let name = shape.0;
    let file = |size: usize, first: usize| (shape.1)(size, first).file(first);
    writeln!(table, "\n{name}: {size} at most, then {refusal}").unwrap();
    if let Ok(folder) = std::env::var("SAVE_SHEETS") {
        // A little room, because real addresses will replace the ones of nobody.
        for (version, first) in [("first", 5), ("next", 6)] {
            std::fs::write(format!("{folder}/{name}.{version}.xlsx"), file(size - size / 50, first)).unwrap();
        }
    }
    let first = propose_in_parts(&world, &mut table, "  first version", &file(size, 5));
    let Verdict::Waiting(proposal) = first else { panic!("{name}: {first:?}") };
    for i in 0..40 {
        let person = Address::from_str(&world.env, &somebody(i));
        create_account(&world.env, &person);
        world.trust(&person);
    }
    let signed = world.contract.sign(&proposal.review.must_sign, &proposal.review.file_hash);
    measure(&world, &mut table, "  sign, everyone", signed);
    let moved = propose_in_parts(&world, &mut table, "  next version, one row lower", &file(size, 6));
    assert!(matches!(moved, Verdict::Active(2) | Verdict::Waiting(_)), "{moved:?}");
    world.income(18_400 * ONE);
    let paid = world.contract.distribute();
    measure(&world, &mut table, "  distribute", paid);
    let status = world.contract.status();
    measure(&world, &mut table, "  status", status);
    for larger in [size + size / 50 + 1, size * 2, size * 10] {
        let verdict = propose_in_parts(&world, &mut table, &format!("  refused at {larger}"), &file(larger, 5));
        assert!(matches!(verdict, Verdict::Refused(_)), "{verdict:?}");
    }
    conclude(table);
}

/// Asks the compiled contract about a file, and gives the cost of its answer. It must have one.
fn answered(world: &World, what: &str, file: &[u8]) -> (i64, Verdict) {
    let verdict = match world.contract.try_check(&world.bytes(file)) {
        Ok(Ok(verdict)) => verdict,
        other => panic!("{what}: no answer, {other:?}"),
    };
    let spent = world.env.cost_estimate().resources();
    assert!(spent.instructions < INSTRUCTIONS && spent.mem_bytes < MEMORY, "{what}: {spent:?}");
    (spent.instructions, verdict)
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

    /// Changes, removes or repeats a piece of a text.
    fn damage(&mut self, text: &mut std::vec::Vec<u8>) {
        let at = self.below(text.len());
        match self.below(3) {
            0 => text[at] = b"<>/\"'=&;0123456789ABf \0\xff"[self.below(24)],
            1 => drop(text.drain(at..(at + 1 + self.below(12)).min(text.len()))),
            _ => {
                let copy = text[at..(at + 1 + self.below(40)).min(text.len())].to_vec();
                text.splice(at..at, copy);
            }
        }
    }
}

/// The budget of the engine must hold for files nobody meant to write, close to every limit.
#[test]
fn damaged_files_always_get_an_answer() {
    const SHEET: &[u8] = b"xl/worksheets/sheet1.xml";
    let (world, mut dice) = (world(), Dice(0xa11_600d));
    let mut files = std::vec![(template("film"), 60)];
    files.extend(SHAPES.iter().map(|shape| ((shape.1)(largest(shape).0, 5).file(5), 6)));
    let (mut accepted, mut refused, mut most) = (0, 0, 0);
    for (which, (file, times)) in files.iter().enumerate() {
        let sheet = Archive::open(file).unwrap().read(SHEET).unwrap().unwrap();
        for _ in 0..*times {
            let mut sheet = sheet.clone();
            dice.damage(&mut sheet);
            let file = Archive::open(file).unwrap().with_part(SHEET, &sheet);
            let (cost, verdict) = answered(&world, &format!("file {which}"), &file);
            most = most.max(cost);
            *if matches!(verdict, Verdict::Refused(_)) { &mut refused } else { &mut accepted } += 1;
        }
    }
    println!("{accepted} accepted, {refused} refused, {:.0} M at most", most as f64 / 1e6);
    assert!(accepted > 0 && refused > 0);
}

#[test]
#[ignore = "needs a folder of workbooks"]
fn workbooks_of_other_people_always_get_an_answer() {
    let folder = std::env::var("WORKBOOKS").expect("WORKBOOKS=<folder>");
    let world = world();
    let mut costs = std::vec::Vec::new();
    let mut folders = std::vec![std::path::PathBuf::from(folder)];
    while let Some(folder) = folders.pop() {
        for entry in std::fs::read_dir(folder).unwrap() {
            let path = entry.unwrap().path();
            if path.is_dir() {
                folders.push(path);
            } else if path.extension().is_some_and(|kind| kind == "xlsx") {
                let file = std::fs::read(&path).unwrap();
                // Larger files cannot reach the contract.
                if file.len() > 480_000 {
                    continue;
                }
                let (cost, verdict) = answered(&world, &path.display().to_string(), &file);
                let reason = match verdict {
                    Verdict::Refused(refusal) => shown(&refusal),
                    _ => "accepted".into(),
                };
                costs.push((cost, path, reason));
            }
        }
    }
    costs.sort();
    for (cost, path, reason) in costs.iter().rev().take(12) {
        println!("{:>6.1} M  {}  {reason}", *cost as f64 / 1e6, path.file_name().unwrap().display());
    }
    println!("{} files, all answered", costs.len());
}

macro_rules! limits {
    ($($test:ident $index:literal)*) => { $(#[test] fn $test() { push_to_the_limit(&SHAPES[$index]) })* };
}

// One test each, so that they run side by side.
limits! {
    shape_00 0 shape_01 1 shape_02 2 shape_03 3 shape_04 4 shape_05 5 shape_06 6 shape_07 7
    shape_08 8 shape_09 9 shape_10 10 shape_11 11 shape_12 12 shape_13 13 shape_14 14 shape_15 15
    shape_16 16
}
