//! The rules for money, with no blockchain and no spreadsheet in them.
//!
//! A schedule is cumulative: for a total income since the beginning, it says how much
//! each person must have received *in total*. This crate turns that into payments.
//!
//! Three quantities describe a person:
//! - `due`: what the schedule grants them for the income received so far;
//! - `paid`: what has actually left the contract for them;
//! - `held`: what could not be delivered and waits in their name.
//!
//! What they are owed now is `due - paid - held`. Paying `due` each time instead would
//! pay the investors back again at every new income.

#![no_std]
extern crate alloc;

use alloc::vec::Vec;

/// Amounts above this are treated as this. A Stellar account cannot hold more than 2^63
/// units, and staying far below 2^127 means that no sum here can overflow.
const MOST: i128 = 1 << 100;

/// One person's position, in the smallest unit of the asset.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Position {
    pub due: i128,
    pub paid: i128,
    pub held: i128,
}

impl Position {
    /// What is still owed. Someone overpaid under an earlier version is owed nothing:
    /// nothing is taken back, they wait until the schedule catches up.
    pub fn owed(&self) -> i128 {
        let settled = self.paid.saturating_add(self.held);
        self.due.saturating_sub(settled).clamp(0, MOST)
    }
}

/// The payments to make now, in the order of `positions`.
///
/// `available` is the money present in the contract that is not held for someone.
/// If it covers everything owed, everyone is paid in full. Otherwise each person gets
/// the same fraction of what they are owed, rounded down, and the remainder follows
/// with the next income because the calculation is cumulative.
///
/// The sum of the payments never exceeds `available`.
pub fn payments(positions: &[Position], available: i128) -> Vec<i128> {
    let owed: Vec<i128> = positions.iter().map(Position::owed).collect();
    let total = owed.iter().sum();
    if total <= available {
        return owed;
    }
    let available = available.max(0);
    owed.iter().map(|x| fraction(*x, available, total)).collect()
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

    fn position(due: i128, paid: i128, held: i128) -> Position {
        Position { due, paid, held }
    }

    #[test]
    fn investors_are_not_paid_back_twice() {
        // 18,400 then 10,000 more, under the demonstration schedule.
        let first = [1_840, 14_400, 864, 864, 432];
        let second = [2_840, 14_400, 4_464, 4_464, 2_232];
        let start: Vec<_> = first.iter().map(|d| position(*d, 0, 0)).collect();
        assert_eq!(payments(&start, 18_400), first);
        let next: Vec<_> = first.iter().zip(second).map(|(p, d)| position(d, *p, 0)).collect();
        assert_eq!(payments(&next, 10_000), [1_000, 0, 3_600, 3_600, 1_800]);
    }

    #[test]
    fn held_money_counts_as_settled() {
        assert_eq!(payments(&[position(100, 0, 100)], 0), [0]);
        assert_eq!(payments(&[position(150, 20, 100)], 30), [30]);
    }

    #[test]
    fn an_overpaid_person_waits_and_the_others_share_what_is_there() {
        // A new version lowers the second person after everything was paid out.
        let after_change = [position(972, 864, 0), position(792, 864, 0), position(396, 432, 0)];
        assert_eq!(payments(&after_change, 0), [0, 0, 0]);
        assert_eq!(payments(&after_change, 54), [54, 0, 0]);
        // Two people are owed 108 and 36, only 72 is there: same fraction for both.
        let short = [position(108, 0, 0), position(36, 0, 0), position(0, 72, 0)];
        assert_eq!(payments(&short, 72), [54, 18, 0]);
    }

    #[test]
    fn huge_amounts_do_not_overflow() {
        let big = i64::MAX as i128 * 1_000_000_000;
        let paid = payments(&[position(big, 0, 0), position(big, 0, 0)], big);
        assert_eq!(paid, [big / 2, big / 2]);
        let max = payments(&[position(i128::MAX, 0, 0), position(i128::MAX, 0, 0)], 10);
        assert!(max.iter().sum::<i128>() <= 10);
    }

    #[test]
    fn nothing_available_pays_nothing() {
        assert_eq!(payments(&[position(5, 0, 0)], -3), vec![0]);
        assert_eq!(payments(&[], 100), Vec::<i128>::new());
    }
}
