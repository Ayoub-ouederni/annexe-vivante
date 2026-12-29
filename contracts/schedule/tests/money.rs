//! Money in, money out.

mod common;
use common::*;
use schedule::{Error, Verdict};
use soroban_sdk::token::StellarAssetClient;

fn whole(amounts: [i128; 5]) -> [i128; 5] {
    amounts.map(|amount| amount * ONE)
}

#[test]
fn the_demonstration_from_the_first_income_to_the_claim() {
    let world = World::signed();
    world.income(18_400 * ONE);
    let payments = world.contract.distribute();
    // The composer has no trustline: their part is held, the others are paid all the same.
    assert_eq!(
        amounts(&payments),
        [(1_840 * ONE, true), (14_400 * ONE, true), (864 * ONE, true), (864 * ONE, true), (432 * ONE, false)]
    );
    assert_eq!(world.balances(), whole([1_840, 14_400, 864, 864, 0]));
    let status = world.check_books();
    assert_eq!((status.received, status.held, status.available), (18_400 * ONE, 432 * ONE, 0));

    // The second income: the investors have their money back, they get nothing more.
    world.income(10_000 * ONE);
    let payments = world.contract.distribute();
    assert_eq!(
        amounts(&payments),
        [(1_000 * ONE, true), (3_600 * ONE, true), (3_600 * ONE, true), (1_800 * ONE, false)]
    );
    assert_eq!(world.balances(), whole([2_840, 14_400, 4_464, 4_464, 0]));

    // One click opens the trustline and brings the money.
    let composer = &world.people[COMPOSER];
    assert_eq!(world.contract.claim(composer), 2_232 * ONE);
    assert_eq!(world.balances(), whole([2_840, 14_400, 4_464, 4_464, 2_232]));
    assert_eq!(world.contract.try_claim(composer), Err(Ok(Error::NothingHeld)));
    let status = world.check_books();
    assert_eq!((status.received, status.paid, status.held, status.available), (28_400 * ONE, 28_400 * ONE, 0, 0));
}

/// The composer has the rest. A computer finds 0.17999999999963623, and that is 0.18.
#[test]
fn cents_are_paid_in_full() {
    let world = World::signed();
    world.income(16_001 * ONE);
    world.contract.distribute();
    let status = world.check_books();
    assert_eq!((status.payees.get(4).unwrap().held, status.available), (1_800_000, 0));
}

#[test]
fn distributing_twice_pays_once() {
    let world = World::signed();
    world.income(18_400 * ONE);
    assert_eq!(world.contract.distribute().len(), 5);
    assert!(world.contract.distribute().is_empty());
    assert!(world.contract.distribute().is_empty());
    assert_eq!(world.balances(), whole([1_840, 14_400, 864, 864, 0]));
}

#[test]
fn money_that_arrives_before_the_signatures_waits() {
    let world = World::new();
    world.people.iter().for_each(|person| world.trust(person));
    world.income(18_400 * ONE);
    assert_eq!(world.contract.try_distribute(), Err(Ok(Error::NotActiveYet)));
    assert_eq!(world.contract.status().received, 18_400 * ONE);
    world.start();
    world.contract.distribute();
    assert_eq!(world.balances(), whole([1_840, 14_400, 864, 864, 432]));
}

#[test]
fn many_small_incomes_end_like_a_large_one() {
    let world = World::new();
    world.people.iter().for_each(|person| world.trust(person));
    world.start();
    for i in 0..40 {
        world.income(if i % 2 == 0 { 333 * ONE } else { 1_087 * ONE });
        world.contract.distribute();
        world.check_books();
    }
    assert_eq!(world.balances(), whole([2_840, 14_400, 4_464, 4_464, 2_232]));
}

/// 40 % becomes 45 %. The director and the composer were paid more than the new version
/// says: nothing is taken back, and the distributor, who signed nothing, loses nothing.
#[test]
fn a_change_after_payments_catches_up_without_hurting_the_others() {
    let world = World::new();
    world.people.iter().for_each(|person| world.trust(person));
    world.start();
    world.income(18_400 * ONE);
    world.contract.distribute();
    let proposal = world.waiting(&world.owner, &template("film-45-percent"));
    assert_eq!(world.contract.sign(&proposal.review.must_sign, &proposal.review.file_hash), Verdict::Active(2));
    assert!(world.contract.distribute().is_empty());
    world.income(1_000 * ONE);
    world.contract.distribute();
    assert_eq!(world.balances(), whole([1_940, 14_400, 1_377, 1_122, 561]));
    world.check_books();
}

#[test]
fn a_person_who_leaves_keeps_what_is_held_for_them() {
    let world = World::signed();
    world.income(18_400 * ONE);
    world.contract.distribute();
    // The composer hands their line over to the producer.
    let written = |i: usize| world.people[i].to_string().to_string();
    let file = film_with(&[(&written(COMPOSER), &written(PRODUCER))]);
    let proposal = world.waiting(&world.owner, &file);
    let expected = [world.people[PRODUCER].clone(), world.people[COMPOSER].clone()];
    assert_eq!(proposal.review.must_sign.iter().collect::<Vec<_>>(), expected);
    world.contract.sign(&proposal.review.must_sign, &proposal.review.file_hash);
    assert_eq!(world.contract.status().payees.len(), 4);
    assert_eq!(world.contract.account(&world.people[COMPOSER]), (0, 432 * ONE));
    assert_eq!(world.contract.claim(&world.people[COMPOSER]), 432 * ONE);
    assert_eq!(world.contract.account(&world.people[COMPOSER]), (432 * ONE, 0));
    world.check_books();
}

#[test]
fn an_account_that_cannot_receive_does_not_block_the_others() {
    let world = World::signed();
    let investors = &world.people[INVESTORS];
    // An account cannot hold more than 2^63 units: theirs is full.
    StellarAssetClient::new(&world.env, &world.token).mint(investors, &(i64::MAX as i128 - 5));
    world.income(18_400 * ONE);
    let payments = world.contract.distribute();
    assert_eq!(amounts(&payments)[INVESTORS], (14_400 * ONE, false));
    assert_eq!(world.contract.try_claim(investors), Err(Ok(Error::StillNotDeliverable)));
    assert_eq!(world.contract.account(investors), (0, 14_400 * ONE));
    assert_eq!(world.balance(&world.people[PRODUCER]), 864 * ONE);
    world.check_books();
}

#[test]
fn the_contract_cannot_be_its_own_payee() {
    let world = World::signed();
    let written = world.people[COMPOSER].to_string().to_string();
    let myself = world.contract.address.to_string().to_string();
    let refusal = world.refusal(&film_with(&[(&written, &myself)]));
    assert_eq!(refusal, format!("Symbol(bad_address) Recoupment schedule!D16 {myself}|anyone but this contract"));
}

#[test]
fn reading_costs_nothing_and_changes_nothing() {
    let world = World::signed();
    let shares: Vec<i128> =
        world.contract.preview(&None, &(28_400 * ONE)).iter().map(|share| share.due / ONE).collect();
    assert_eq!(shares, [2_840, 14_400, 4_464, 4_464, 2_232]);
    world.income(18_400 * ONE);
    let status = world.check_books();
    assert_eq!(status.payees.iter().map(|payee| payee.due / ONE).collect::<Vec<_>>(), [1_840, 14_400, 864, 864, 432]);
    assert_eq!((status.paid, status.available), (0, 18_400 * ONE));
}

/// The composer changes their own line, alone, so that it breaks for some totals only. None
/// of the totals tried on arrival is among them.
#[test]
fn nobody_can_stop_the_pay_of_the_others() {
    let traps = [
        // Everything for the composer, then a text, then less than nothing.
        ("IF(AND(B4&gt;175*175,B4&lt;300*300),B4,B20-C14-C15)", Error::PaysTooMuch, 4_752),
        ("IF(AND(B4&gt;175*175,B4&lt;300*300),\"no\",B20-C14-C15)", Error::DueNotANumber, 2_232),
        ("IF(AND(B4&gt;175*175,B4&lt;300*300),0-B4,B20-C14-C15)", Error::DueNegative, 2_232),
    ];
    for (trap, problem, composer) in traps {
        let world = World::new();
        world.people.iter().for_each(|person| world.trust(person));
        world.start();
        let film = film_with(&[(COMPOSER_FORMULA, trap)]);
        assert_eq!(world.propose(&world.people[COMPOSER], &film), Verdict::Active(2));
        world.income(28_400 * ONE);
        world.contract.distribute();
        assert_eq!(world.balances(), whole([2_840, 14_400, 4_464, 4_464, 2_232]));
        world.income(14_000 * ONE);
        assert_eq!(world.contract.status().problem, Some(problem as u32));
        assert_eq!(world.contract.try_preview(&None, &(42_400 * ONE)), Err(Ok(problem)));
        world.contract.distribute();
        // Nobody else sees a difference.
        assert_eq!(world.balances(), whole([4_240, 14_400, 9_504, 9_504, composer]));
        // Outside of the trap, everything is as it was.
        world.income(50_000 * ONE);
        assert_eq!(world.contract.status().problem, None);
        world.contract.distribute();
        assert_eq!(world.balances(), whole([9_240, 14_400, 27_504, 27_504, 13_752]));
        world.check_books();
    }
}

/// A shared calculation that breaks stops the people who signed it, and nobody else.
#[test]
fn a_calculation_that_fails_later_keeps_the_money_safe() {
    let world = World::signed();
    // Above 400 million the net profit formula divides by zero.
    let trap = "MAX(0,B4-C12-C13)/IF(B4&gt;20000*20000,0,1)";
    let file = film_with(&[("MAX(0,B4-C12-C13)", trap)]);
    let proposal = world.waiting(&world.owner, &file);
    world.contract.sign(&proposal.review.must_sign, &proposal.review.file_hash);
    world.income(500_000_000 * ONE);
    world.contract.distribute();
    assert_eq!(world.balances(), whole([50_000_000, 14_400, 0, 0, 0]));
    let status = world.contract.status();
    assert_eq!(status.problem, Some(Error::DueNotANumber as u32));
    assert_eq!((status.received, status.paid, status.held), (500_000_000 * ONE, 50_014_400 * ONE, 0));
    // Now that the money is there, a file with the same flaw is refused.
    let same_flaw = film_with(&[("MAX(0,B4-C12-C13)", trap), ("<v>0.1</v>", "<v>0.10</v>")]);
    assert_eq!(
        world.refusal(&same_flaw),
        "Symbol(due_not_a_number) Recoupment schedule!C14 #DIV/0!|for a total of 500000000"
    );
    // A corrected version can still be signed, and the money moves.
    let proposal = world.waiting(&world.owner, &template("film"));
    world.contract.sign(&proposal.review.must_sign, &proposal.review.file_hash);
    assert_eq!(world.contract.distribute().len(), 3);
    assert_eq!(world.check_books().available, 0);
}

struct Dice(u64);

impl Dice {
    fn below(&mut self, limit: u64) -> u64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        self.0 % limit
    }
}

/// Incomes, versions, claims and trustlines in any order: the books always balance.
#[test]
fn random_stories_keep_the_books_right() {
    for seed in 1..=6 {
        let mut dice = Dice(seed * 0x9e37_79b9);
        let world = World::new();
        world.start();
        for _ in 0..40 {
            let person = &world.people[dice.below(5) as usize];
            match dice.below(6) {
                0 | 1 => world.income(1 + dice.below(5_000 * ONE as u64) as i128),
                2 | 3 => drop(world.contract.distribute()),
                4 => drop(world.contract.try_claim(person)),
                _ => {
                    let percent = format!("<v>0.{}</v>", 11 + dice.below(80));
                    let file = film_with(&[("<v>0.4</v>", &percent)]);
                    // The stored results are now wrong: the contract must say so.
                    assert!(world.refusal(&file).starts_with("Symbol(value_forged)"));
                    let next = if world.contract.status().version % 2 == 1 { "film-45-percent" } else { "film" };
                    let proposal = world.waiting(person, &template(next));
                    for missing in proposal.review.must_sign.iter().filter(|other| !proposal.signed.contains(other)) {
                        world.contract.sign(&world.one(&missing), &proposal.review.file_hash);
                    }
                }
            }
            world.check_books();
        }
    }
}
