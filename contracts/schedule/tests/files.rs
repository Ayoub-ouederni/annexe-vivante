//! Files: refused, stored, sent in parts.

mod common;
use common::*;
use schedule::{Error, ScheduleContract, Verdict};
use soroban_sdk::{testutils::Address as _, token, vec, Address, Env, String};

#[test]
fn a_forged_result_is_refused_with_its_cell() {
    let world = World::signed();
    let refusal = world.refusal(&template("film-forged"));
    assert_eq!(refusal, "Symbol(value_forged) Recoupment schedule!C14 1864|864");
    assert_eq!(world.refusal(b"hello"), "Symbol(not_a_workbook) ! |");
    assert_eq!(world.contract.status().version, 1);
}

#[test]
fn check_answers_without_keeping_anything() {
    let world = World::signed();
    let check = |name: &str| world.contract.check(&world.bytes(&template(name)));
    assert!(matches!(check("film-forged"), Verdict::Refused(_)));
    let Verdict::Waiting(proposal) = check("film-45-percent") else { panic!() };
    assert_eq!((proposal.review.must_sign.len(), proposal.signed.len()), (3, 0));
    assert!(world.contract.status().waiting.is_empty());
    assert_eq!(world.contract.proposal(&proposal.review.file_hash), None);
}

/// The film schedule with a picture-sized part that nobody reads.
fn heavy(size: usize) -> std::vec::Vec<u8> {
    let film = template("film");
    let archive = engine::package::Archive::open(&film).unwrap();
    archive.with_part(b"xl/theme/theme1.xml", &std::vec![7; size])
}

#[test]
fn the_signed_file_can_be_downloaded_again() {
    let world = World::new();
    for file in [template("film"), heavy(40_000)] {
        let review = world.waiting(&world.owner, &file).review;
        let mut again = world.bytes(b"");
        for part in &review.file_parts {
            assert!(part.len() == 32);
            again.append(&world.contract.part(&part).unwrap());
        }
        assert_eq!((again.len(), review.file_size), (file.len() as u32, file.len() as u32));
        assert_eq!(again, world.bytes(&file));
    }
    assert_eq!(world.contract.part(&world.hash(b"never seen")), None);
}

#[test]
fn a_large_file_arrives_in_parts() {
    let world = World::new();
    let file = heavy(200_000);
    let hash = world.hash(&file);
    assert_eq!(world.try_propose(&world.owner, &file), Error::SendInParts);
    let mut parts = vec![&world.env];
    for part in file.chunks(60_000) {
        parts.push_back(world.contract.put_part(&world.bytes(part)));
    }
    assert_eq!(parts.len(), 4);
    let mut missing = parts.clone();
    missing.set(1, world.hash(b"never sent"));
    let propose = |parts: &soroban_sdk::Vec<_>| world.contract.try_propose_parts(&world.owner, &hash, parts);
    assert_eq!(propose(&missing), Err(Ok(Error::PartMissing)));
    assert_eq!(propose(&parts.slice(0..3)), Err(Ok(Error::HashMismatch)));
    let Ok(Ok(Verdict::Waiting(proposal))) = propose(&parts) else { panic!() };
    assert_eq!((proposal.review.file_hash, proposal.review.file_parts), (hash, parts));
    assert_eq!(world.contract.try_put_part(&world.bytes(&[0; 60_001])), Err(Ok(Error::BadPart)));
    assert_eq!(world.contract.try_put_part(&world.bytes(b"")), Err(Ok(Error::BadPart)));
}

#[test]
fn the_constructor_checks_its_arguments() {
    let env = Env::default();
    let token = env.register_stellar_asset_contract_v2(Address::generate(&env)).address();
    let owner = Address::generate(&env);
    let register = |title: &str| {
        let arguments = (owner.clone(), token.clone(), String::from_str(&env, title));
        std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| env.register(ScheduleContract, arguments))).is_ok()
    };
    assert!(!register(""));
    assert!(!register(&"x".repeat(101)));
    assert!(register("The Long Shore"));
    assert_eq!(token::TokenClient::new(&env, &token).decimals(), 7);
}

#[test]
fn everything_can_be_kept_alive() {
    use soroban_sdk::testutils::{storage::Instance as _, Ledger as _};
    let world = World::signed();
    world.waiting(&world.owner, &template("film-45-percent"));
    let life =
        |world: &World| world.env.as_contract(&world.contract.address, || world.env.storage().instance().get_ttl());
    let before = life(&world);
    world.env.ledger().with_mut(|ledger| ledger.sequence_number += before - 100_000);
    assert_eq!(life(&world), 100_000);
    world.contract.extend();
    assert_eq!(life(&world), before);
    // The files, the plan and the accounts live as long.
    world.env.ledger().with_mut(|ledger| ledger.sequence_number += before - 1);
    assert_eq!(world.contract.status().payees.len(), 5);
    assert_eq!(world.contract.status().waiting.len(), 1);
}
