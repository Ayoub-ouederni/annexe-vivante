//! The rules for money, with no blockchain and no spreadsheet in them.
//!
//! A schedule is cumulative: for a total income since the beginning, it says how much
//! each person must have received *in total*. This crate turns that into payments.
//!
//! What a person is owed now is `due - paid - held`. Paying `due` each time instead would
//! pay the investors back again at every new income.
//!
//! Money can be short for a while, when a signed change lowers someone who was already paid
//! more: nothing is taken back, so the others wait. The wait must not fall on people the
//! change does not concern. That is why payments are made in two rounds: first everyone's
//! part of the new income, then what is late.

#![no_std]
extern crate alloc;

use alloc::vec::Vec;

/// Amounts above this are treated as this. A Stellar account cannot hold more than 2^63
/// units, and staying far below 2^127 means that no sum here can overflow.
const MOST: i128 = 1 << 100;

/// One person's position, in the smallest unit of the asset.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Position {
    /// What the active version grants for the income up to the last distribution.
    pub due_before: i128,
    /// What it grants for the income received so far.
    pub due: i128,
    /// What has actually left the contract for them.
    pub paid: i128,
    /// What could not be delivered and waits in their name.
    pub held: i128,
}

impl Position {
    /// What is still owed. Someone overpaid under an earlier version is owed nothing:
    /// nothing is taken back, they wait until the schedule catches up.
    pub fn owed(&self) -> i128 {
        let settled = self.paid.saturating_add(self.held);
        self.due.saturating_sub(settled).clamp(0, MOST)
    }

    /// The part of `owed` that comes from the new income. The rest is late.
    fn fresh(&self) -> i128 {
        self.due.saturating_sub(self.due_before).clamp(0, self.owed())
    }
}

/// The payments to make now, in the order of `people`.
///
/// `available` is the money present in the contract that is not held for someone.
/// The sum of the payments never exceeds it.
pub fn payments(people: &[Position], available: i128) -> Vec<i128> {
    let fresh: Vec<i128> = people.iter().map(Position::fresh).collect();
    let mut result = share(&fresh, available);
    let left = available - result.iter().sum::<i128>();
    let late: Vec<i128> = people.iter().zip(&fresh).map(|(person, fresh)| person.owed() - fresh).collect();
    for (payment, late) in result.iter_mut().zip(share(&late, left)) {
        *payment += late;
    }
    result
}

/// Everything asked if there is enough, otherwise the same fraction for everyone, rounded
/// down. The remainder follows with the next income, because the calculation is cumulative.
fn share(asked: &[i128], available: i128) -> Vec<i128> {
    let available = available.max(0);
    let total: i128 = asked.iter().sum();
    if total <= available {
        return asked.to_vec();
    }
    asked.iter().map(|amount| fraction(*amount, available, total)).collect()
}

/// `amount * numerator / denominator`, rounded down.
/// Requires `0 <= numerator < denominator < 2^125` and `amount >= 0`.
fn fraction(amount: i128, numerator: i128, denominator: i128) -> i128 {
    if let Some(product) = amount.checked_mul(numerator) {
        return product / denominator;
    }
    // Long multiplication by doubling, keeping the running remainder below the denominator.
    let (mut quotient, mut remainder) = (0i128, 0i128);
    for bit in (0..127).rev() {
        quotient *= 2;
        remainder *= 2;
        if amount >> bit & 1 == 1 {
            remainder += numerator;
        }
        while remainder >= denominator {
            remainder -= denominator;
            quotient += 1;
        }
    }
    quotient
}

#[cfg(test)]
mod tests {
    use super::*;
    extern crate std;
    use std::vec;

    fn person(due_before: i128, due: i128, paid: i128, held: i128) -> Position {
        Position { due_before, due, paid, held }
    }

    #[test]
    fn investors_are_not_paid_back_twice() {
        // 18,400 then 10,000 more, under the demonstration schedule.
        let first = [1_840, 14_400, 864, 864, 432];
        let second = [2_840, 14_400, 4_464, 4_464, 2_232];
        let start: Vec<_> = first.iter().map(|due| person(0, *due, 0, 0)).collect();
        assert_eq!(payments(&start, 18_400), first);
        let next: Vec<_> = first.iter().zip(second).map(|(paid, due)| person(*paid, due, *paid, 0)).collect();
        assert_eq!(payments(&next, 10_000), [1_000, 0, 3_600, 3_600, 1_800]);
    }

    #[test]
    fn held_money_counts_as_settled() {
        assert_eq!(payments(&[person(100, 100, 0, 100)], 0), [0]);
        assert_eq!(payments(&[person(120, 150, 20, 100)], 30), [30]);
    }

    /// 40 % to 45 % after 18,400, then 1,000 more. The distributor did not sign anything.
    #[test]
    fn a_change_does_not_delay_the_people_it_does_not_concern() {
        let old = [1_840, 14_400, 864, 864, 432];
        let before = [1_840, 14_400, 972, 792, 396];
        let after = [1_940, 14_400, 1_377, 1_122, 561];
        // Nothing is available until money comes in.
        let waiting: Vec<_> = (0..5).map(|i| person(before[i], before[i], old[i], 0)).collect();
        assert_eq!(payments(&waiting, 0), [0; 5]);
        let next: Vec<_> = (0..5).map(|i| person(before[i], after[i], old[i], 0)).collect();
        let paid = payments(&next, 1_000);
        assert_eq!(paid, [100, 0, 513, 258, 129]);
        assert_eq!(paid.iter().sum::<i128>(), 1_000);
    }

    #[test]
    fn late_money_is_shared_in_proportion() {
        // Two people are owed 108 and 36 from before, only 72 is there: same fraction for both.
        let short = [person(108, 108, 0, 0), person(36, 36, 0, 0), person(0, 0, 72, 0)];
        assert_eq!(payments(&short, 72), [54, 18, 0]);
        // The new income comes first.
        let mixed = [person(108, 108, 0, 0), person(0, 60, 0, 0)];
        assert_eq!(payments(&mixed, 72), [12, 60]);
    }

    #[test]
    fn huge_amounts_do_not_overflow() {
        let big = i64::MAX as i128 * 1_000_000_000;
        assert_eq!(payments(&[person(0, big, 0, 0), person(0, big, 0, 0)], big), [big / 2, big / 2]);
        let most = person(i128::MIN, i128::MAX, 0, 0);
        assert!(payments(&[most, most], 10).iter().sum::<i128>() <= 10);
    }

    #[test]
    fn nothing_available_pays_nothing() {
        assert_eq!(payments(&[person(0, 5, 0, 0)], -3), vec![0]);
        assert_eq!(payments(&[], 100), Vec::<i128>::new());
    }
}
