//! What the compiled contract costs, against the limits of the network.
//!
//! `cargo test -p schedule --test costs -- --nocapture` prints the tables of docs/COSTS.md.

mod common;
use common::sheets::{everything, somebody, Shape, SHAPES};
use common::*;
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
    let refusal = |size: usize| engine::Schedule::read(&(shape.1)(size, 5).file(5)).err();
    let (mut fits, mut fails) = (40, 100_000);
    assert_eq!(refusal(fits), None, "{}", shape.0);
    while fails - fits > 1 + fits / 100 {
        let middle = ((fits * fails) as f64).sqrt() as usize;
        match refusal(middle.clamp(fits + 1, fails - 1)) {
            None => fits = middle.max(fits + 1),
            Some(_) => fails = middle.min(fails - 1),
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

fn push_to_the_limit(shape: &Shape) {
    let (size, refusal) = largest(shape);
    let (world, mut table) = (world(), std::string::String::new());
    let name = shape.0;
    let file = |size: usize, first: usize| (shape.1)(size, first).file(first);
    writeln!(table, "\n{name}: {size} at most, then {refusal}").unwrap();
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

macro_rules! limits {
    ($($test:ident $index:literal)*) => { $(#[test] fn $test() { push_to_the_limit(&SHAPES[$index]) })* };
}

// One test each, so that they run side by side.
limits! {
    shape_00 0 shape_01 1 shape_02 2 shape_03 3 shape_04 4 shape_05 5 shape_06 6 shape_07 7
    shape_08 8 shape_09 9 shape_10 10 shape_11 11 shape_12 12 shape_13 13 shape_14 14 shape_15 15
}
