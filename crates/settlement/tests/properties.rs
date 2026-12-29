//! Thousands of random stories, always the same promises.

use settlement::{payments, Position};

/// A small deterministic generator, so that a failure can be replayed.
struct Dice(u64);

impl Dice {
    fn next(&mut self) -> u64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        self.0
    }
    fn below(&mut self, limit: u64) -> u64 {
        self.next() % limit
    }
}

/// A waterfall: a commission, a sum to pay back, then shares of the rest.
#[derive(Clone, Copy)]
struct Schedule {
    commission: i128,
    to_recoup: i128,
    share: i128,
}

impl Schedule {
    fn roll(dice: &mut Dice) -> Self {
        Schedule {
            commission: dice.below(40) as i128,
            to_recoup: dice.below(1_000_000) as i128,
            share: dice.below(101) as i128,
        }
    }
    fn dues(&self, total: i128) -> [i128; 4] {
        let first = total * self.commission / 100;
        let second = (total - first).min(self.to_recoup);
        let rest = total - first - second;
        let third = rest * self.share / 100;
        [first, second, third, rest - third]
    }
}

struct Account {
    received: i128,
    people: [Position; 4],
}

impl Account {
    fn new() -> Self {
        Account { received: 0, people: [Position::default(); 4] }
    }
    fn available(&self) -> i128 {
        self.received - self.people.iter().map(|p| p.paid + p.held).sum::<i128>()
    }
    /// `refuses` marks people whose transfer fails, as if they had no trustline.
    fn receive(&mut self, amount: i128, schedule: &Schedule, refuses: u64) {
        let before = schedule.dues(self.received);
        self.received += amount;
        for ((person, before), due) in self.people.iter_mut().zip(before).zip(schedule.dues(self.received)) {
            person.due_before = before;
            person.due = due;
        }
        let now = payments(&self.people, self.available());
        for (i, amount) in now.iter().enumerate() {
            assert!(*amount >= 0);
            if refuses >> i & 1 == 1 {
                self.people[i].held += amount;
            } else {
                self.people[i].paid += amount;
            }
        }
        assert!(self.available() >= 0, "paid out more than was received");
    }
}

#[test]
fn many_small_incomes_equal_one_large_income() {
    let mut dice = Dice(0x5eed_0001);
    for _ in 0..20_000 {
        let schedule = Schedule::roll(&mut dice);
        let (mut parts, mut whole) = (Account::new(), Account::new());
        for _ in 0..1 + dice.below(20) {
            parts.receive(dice.below(200_000) as i128, &schedule, 0);
        }
        whole.receive(parts.received, &schedule, 0);
        // Rounding down can make a later due one unit smaller than an earlier one,
        // so the paths may differ by the number of people, never more.
        for (a, b) in parts.people.iter().zip(&whole.people) {
            assert!((a.paid - b.paid).abs() <= 4, "{a:?} {b:?}");
        }
    }
}

#[test]
fn never_more_than_received_whatever_the_versions_and_the_failures() {
    let mut dice = Dice(0x5eed_0002);
    for _ in 0..20_000 {
        let mut account = Account::new();
        let mut schedule = Schedule::roll(&mut dice);
        for _ in 0..20 {
            if dice.below(4) == 0 {
                schedule = Schedule::roll(&mut dice);
            }
            account.receive(dice.below(200_000) as i128, &schedule, dice.below(16));
        }
    }
}

#[test]
fn after_a_change_everyone_ends_up_where_the_new_version_says() {
    let mut dice = Dice(0x5eed_0003);
    for _ in 0..5_000 {
        let mut account = Account::new();
        let old = Schedule::roll(&mut dice);
        for _ in 0..5 {
            account.receive(dice.below(200_000) as i128, &old, 0);
        }
        // Same terms except the last split, then enough income to catch up.
        let new = Schedule { share: 20 + dice.below(60) as i128, ..old };
        for _ in 0..40 {
            account.receive(1_000_000, &new, 0);
        }
        for (person, due) in account.people.iter().zip(new.dues(account.received)) {
            assert!((person.paid - due).abs() <= 4, "{person:?} should have {due}");
        }
    }
}

/// The first two people keep their terms, the last two agree on another split. Whatever they
/// agree on and whenever, the first two are paid the same amounts on the same days.
#[test]
fn people_who_did_not_sign_are_paid_as_if_nothing_had_changed() {
    let mut dice = Dice(0x5eed_0004);
    for _ in 0..20_000 {
        let mut current = Schedule::roll(&mut dice);
        let same = current;
        let (mut changed, mut unchanged) = (Account::new(), Account::new());
        for _ in 0..12 {
            if dice.below(3) == 0 {
                current.share = dice.below(101) as i128;
            }
            let amount = dice.below(200_000) as i128;
            changed.receive(amount, &current, 0);
            unchanged.receive(amount, &same, 0);
            for i in 0..2 {
                assert_eq!(changed.people[i].paid, unchanged.people[i].paid, "person {i}");
            }
        }
    }
}
