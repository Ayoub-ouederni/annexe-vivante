//! Who can change what, and with whose signature.

mod common;
use common::*;
use schedule::{Error, Verdict};
use soroban_sdk::testutils::{Address as _, AuthorizedFunction, Events as _, MockAuth, MockAuthInvoke};
use soroban_sdk::{Address, IntoVal, Symbol};

#[test]
fn the_first_version_needs_everyone() {
    let world = World::new();
    let proposal = world.waiting(&world.owner, &template("film"));
    assert_eq!(proposal.review.must_sign.iter().collect::<Vec<_>>(), world.people);
    assert_eq!((proposal.replaces, proposal.review.formulas, proposal.signed.len()), (0, 8, 0));
    let hash = &proposal.review.file_hash;
    for person in &world.people[..4] {
        assert!(matches!(world.contract.sign(&world.one(person), hash), Verdict::Waiting(_)));
        assert_eq!(world.contract.status().version, 0);
    }
    assert_eq!(world.contract.sign(&world.one(&world.people[4]), hash), Verdict::Active(1));
    let version = world.contract.version(&1).unwrap();
    assert_eq!(version.signed.iter().collect::<Vec<_>>(), world.people);
    assert_eq!(world.contract.proposal(hash), None);
    assert!(world.contract.status().waiting.is_empty());
}

#[test]
fn forty_five_percent_needs_the_three_people_it_touches() {
    let world = World::signed();
    world.income(18_400 * ONE);
    let file = template("film-45-percent");
    let proposal = world.waiting(&world.owner, &file);
    let change = proposal.review.changes.get(0).unwrap();
    assert_eq!(proposal.review.change_count, 1);
    assert_eq!(
        [change.sheet, change.cell, change.before, change.after].map(|text| text.to_string()),
        ["Recoupment schedule", "B9", "0.4", "0.45"]
    );
    assert_eq!(proposal.review.must_sign.iter().collect::<Vec<_>>(), world.people[PRODUCER..]);
    let hash = proposal.review.file_hash;
    let total = 18_400 * ONE;
    let due = |file: Option<_>| world.contract.preview(&file, &total).iter().map(|s| s.due / ONE).collect::<Vec<_>>();
    assert_eq!(due(None), [1_840, 14_400, 864, 864, 432]);
    assert_eq!(due(Some(hash.clone())), [1_840, 14_400, 972, 792, 396]);

    // Until the last signature, the old version pays.
    world.contract.sign(&world.one(&world.people[PRODUCER]), &hash);
    world.contract.sign(&world.one(&world.people[DIRECTOR]), &hash);
    world.contract.distribute();
    assert_eq!(world.balance(&world.people[DIRECTOR]), 864 * ONE);
    assert_eq!(world.contract.status().version, 1);
    assert_eq!(world.contract.sign(&world.one(&world.people[COMPOSER]), &hash), Verdict::Active(2));
    assert_eq!(due(None), [1_840, 14_400, 972, 792, 396]);
}

#[test]
fn a_signature_covers_the_hash_of_the_file_and_nothing_else() {
    let world = World::signed();
    let file = template("film-45-percent");
    let hash = world.hash(&file);
    world.propose(&world.people[PRODUCER], &file);
    let signed = |name: &str| {
        let auths = world.env.auths();
        let (person, invocation) = auths.first().unwrap().clone();
        let expected = AuthorizedFunction::Contract((
            world.contract.address.clone(),
            Symbol::new(&world.env, name),
            (hash.clone(),).into_val(&world.env),
        ));
        assert_eq!(invocation.function, expected);
        (auths.len(), person)
    };
    // Proposing counts as signing for someone who must sign.
    assert_eq!(signed("propose"), (1, world.people[PRODUCER].clone()));
    assert_eq!(world.contract.proposal(&hash).unwrap().signed, world.one(&world.people[PRODUCER]));
    world
        .contract
        .sign(&soroban_sdk::vec![&world.env, world.people[DIRECTOR].clone(), world.people[COMPOSER].clone()], &hash);
    assert_eq!(signed("sign").0, 2);
}

/// Without `mock_all_auths`, a signature must really be there. The test environment can
/// only simulate one signature at a time for contract accounts, so two people have one.
#[test]
fn nobody_can_sign_for_someone_else() {
    let world = World::new();
    let [producer, director] = [Address::generate(&world.env), Address::generate(&world.env)];
    let accounts = [PRODUCER, DIRECTOR].map(|i| world.people[i].to_string().to_string());
    let contracts = [&producer, &director].map(|person| person.to_string().to_string());
    let with_contracts = |name| template_with(name, &[(&accounts[0], &contracts[0]), (&accounts[1], &contracts[1])]);
    let first = world.waiting(&world.owner, &with_contracts("film")).review;
    world.contract.sign(&first.must_sign, &first.file_hash);
    let file = with_contracts("film-45-percent");
    let hash = world.waiting(&world.owner, &file).review.file_hash;

    let sign_as = |who: &Address, what: &soroban_sdk::BytesN<32>| {
        world.env.mock_auths(&[MockAuth {
            address: who,
            invoke: &MockAuthInvoke {
                contract: &world.contract.address,
                fn_name: "sign",
                args: (what.clone(),).into_val(&world.env),
                sub_invokes: &[],
            },
        }]);
        world.contract.try_sign(&world.one(&director), &hash).is_ok()
    };
    assert!(!sign_as(&producer, &hash), "signed by another person");
    assert!(!sign_as(&director, &world.hash(b"another file")), "signed for another file");
    assert_eq!(world.contract.proposal(&hash).unwrap().signed.len(), 0);
    assert!(sign_as(&director, &hash));
    assert_eq!(world.contract.proposal(&hash).unwrap().signed, world.one(&director));
    world.env.set_auths(&[]);
    assert!(world.contract.try_propose(&world.owner, &world.bytes(&template("film"))).is_err());
    assert!(world.contract.try_claim(&director).is_err());
    assert!(world.contract.try_cancel(&world.owner, &hash).is_err());
}

#[test]
fn an_added_row_is_active_at_once() {
    let world = World::signed();
    let file = template("film-with-note");
    assert_eq!(world.propose(&world.owner, &file), Verdict::Active(2));
    let review = world.contract.version(&2).unwrap().review;
    assert_eq!((review.change_count, review.must_sign.len()), (1, 0));
    let change = review.changes.get(0).unwrap();
    assert_eq!((change.cell.to_string().as_str(), change.before.is_empty()), ("A5", true));
}

#[test]
fn every_wrong_way_has_a_name() {
    let world = World::signed();
    let stranger = Address::generate(&world.env);
    let (film, other) = (template("film"), template("film-45-percent"));
    assert_eq!(world.try_propose(&stranger, &other), Error::NotAParty);
    assert_eq!(world.try_propose(&world.owner, &film), Error::AlreadyActive);
    let hash = world.waiting(&world.owner, &other).review.file_hash;
    assert_eq!(world.try_propose(&world.people[PRODUCER], &other), Error::AlreadyProposed);
    let sign = |person: &Address| world.contract.try_sign(&world.one(person), &hash).unwrap_err().unwrap();
    assert_eq!(sign(&stranger), Error::NothingToSign);
    assert_eq!(sign(&world.people[DISTRIBUTOR]), Error::NothingToSign);
    world.contract.sign(&world.one(&world.people[PRODUCER]), &hash);
    assert_eq!(sign(&world.people[PRODUCER]), Error::AlreadySigned);
    assert_eq!(world.contract.try_cancel(&stranger, &hash), Err(Ok(Error::NotTheProposer)));
    let unknown = world.hash(b"unknown");
    assert_eq!(world.contract.try_sign(&world.one(&stranger), &unknown), Err(Ok(Error::NoSuchProposal)));
    assert_eq!(world.contract.try_cancel(&stranger, &unknown), Err(Ok(Error::NoSuchProposal)));
    assert_eq!(world.contract.try_preview(&Some(unknown), &0), Err(Ok(Error::NoSuchProposal)));
    world.contract.cancel(&world.owner, &hash);
    assert_eq!(sign(&world.people[DIRECTOR]), Error::NoSuchProposal);
}

#[test]
fn a_proposal_dies_of_age_or_when_another_wins() {
    let world = World::signed();
    let other = template("film-45-percent");
    let hash = world.waiting(&world.owner, &other).review.file_hash;
    let producer = world.one(&world.people[PRODUCER]);
    world.wait(30);
    world.contract.sign(&producer, &hash);
    world.wait(1);
    let director = world.one(&world.people[DIRECTOR]);
    assert_eq!(world.contract.try_sign(&director, &hash), Err(Ok(Error::ProposalExpired)));
    // Proposed again, by someone else: it starts from zero, except for the proposer.
    let again = world.waiting(&world.people[DIRECTOR], &other);
    assert_eq!(again.signed, director);
    assert_eq!(world.contract.status().waiting.len(), 1);
    // A note is added, which concerns nobody: the question stays the same.
    assert_eq!(world.propose(&world.owner, &template("film-with-note")), Verdict::Active(2));
    assert_eq!(world.contract.proposal(&hash), Some(again));
    assert_eq!(world.contract.status().waiting.len(), 1);
    // The composer changes their own line: the question makes no sense any more.
    let own = film_with(&[(COMPOSER_FORMULA, "MAX(0,B20-C14-C15)")]);
    assert_eq!(world.propose(&world.people[COMPOSER], &own), Verdict::Active(3));
    assert!(world.contract.status().waiting.is_empty());
    assert_eq!(world.contract.try_sign(&producer, &hash), Err(Ok(Error::NoSuchProposal)));
}

#[test]
fn each_person_has_one_proposal_at_a_time() {
    let world = World::signed();
    let first = world.waiting(&world.owner, &template("film-45-percent")).review.file_hash;
    let second = film_with(&[("Tom Okafor, director", "T. Okafor"), ("MIN(B4-C12,B8)", "MIN(B4-C12,B8,B4)")]);
    let second = world.waiting(&world.owner, &second).review.file_hash;
    assert_eq!(world.contract.status().waiting, soroban_sdk::vec![&world.env, second.clone()]);
    assert_eq!(world.contract.proposal(&first), None);
    // Someone else's proposal does not replace it.
    world.waiting(&world.people[DIRECTOR], &template("film-45-percent"));
    assert_eq!(world.contract.status().waiting.len(), 2);
}

#[test]
fn an_earlier_version_can_come_back() {
    let world = World::signed();
    let everyone = |file: &str| {
        let proposal = world.waiting(&world.owner, &template(file));
        world.contract.sign(&proposal.review.must_sign, &proposal.review.file_hash)
    };
    assert_eq!(everyone("film-45-percent"), Verdict::Active(2));
    assert_eq!(everyone("film"), Verdict::Active(3));
    assert_eq!(
        world.contract.version(&1).unwrap().review.file_hash,
        world.contract.version(&3).unwrap().review.file_hash
    );
    assert_eq!(world.contract.version(&1).unwrap().signed.len(), 5);
}

#[test]
fn refusals_and_activations_are_written_on_the_ledger() {
    let world = World::signed();
    world.propose(&world.owner, &template("film-forged"));
    let events = world.env.events().all().filter_by_contract(&world.contract.address);
    let written = format!("{:?}", events.events());
    for piece in ["refused", "value_forged", "Recoupment schedule", "C14", "1864", "864"] {
        assert!(written.contains(piece), "{piece} in {written}");
    }
    assert!(world.contract.status().waiting.is_empty());
}
