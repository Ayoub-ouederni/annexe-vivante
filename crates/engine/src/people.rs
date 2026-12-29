//! The people a schedule pays, and what a new version means for them.

use crate::address::Address;
use crate::fingerprint::Hash;
use alloc::vec::Vec;

/// Someone who gets paid, whatever the number of lines in their name.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Party {
    pub address: Address,
    /// Of the whole calculation behind their amount.
    pub fingerprint: Hash,
}

/// Everyone whose calculation is not the same in both versions: they must sign the new one.
/// Without an old version, that is everyone.
pub fn concerned(old: &[Party], new: &[Party]) -> Vec<Address> {
    let gone_or_changed = old.iter().filter(|party| !new.contains(party));
    let arrived = new.iter().filter(|party| !old.iter().any(|other| other.address == party.address));
    gone_or_changed.chain(arrived).map(|party| party.address).collect()
}

/// The people of the new version, in the order in which they are served when their lines
/// promise more than there is.
///
/// Those whose calculation changes go last. The others signed nothing, so they keep their
/// place and have nothing to lose.
pub fn in_turn(old: &[Party], new: &[Party]) -> Vec<Party> {
    let kept = old.iter().filter(|party| new.contains(party));
    kept.chain(new.iter().filter(|party| !old.contains(party))).cloned().collect()
}
