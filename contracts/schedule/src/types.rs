//! What goes in and out of the contract.
//!
//! A comment with three slashes is stored in the contract, where the tools of its users read
//! it. There is little room left, so the obvious ones have two.

use soroban_sdk::{contracterror, contractevent, contracttype, Address, BytesN, String, Symbol, Vec};

/// Mistakes in the way the contract is called. A bad file is not one of them: it gets a
/// [`Refusal`], which names the cell.
#[contracterror]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(u32)]
pub enum Error {
    /// The token does not have 7 decimals, as Stellar assets do.
    TokenNotSupported = 1,
    /// The title is empty or longer than 100 characters.
    BadTitle = 2,
    /// Only the owner and the payees of the active version may propose.
    NotAParty = 3,
    /// This file is already the active version.
    AlreadyActive = 4,
    /// This file is already waiting for signatures. Sign it instead.
    AlreadyProposed = 5,
    /// This file is not waiting for signatures: it was withdrawn, replaced, or another version won.
    NoSuchProposal = 6,
    /// The proposal waited more than 30 days.
    ProposalExpired = 7,
    /// This person's calculation does not change: they have nothing to sign.
    NothingToSign = 8,
    AlreadySigned = 9,
    /// Only the person who proposed a version may cancel it.
    NotTheProposer = 10,
    /// No version has all its signatures yet.
    NotActiveYet = 11,
    /// Nothing is held for this person.
    NothingHeld = 12,
    /// The money still cannot reach this person. It stays in their name.
    StillNotDeliverable = 13,
    /// A part of a file must hold between 1 and 60,000 bytes.
    BadPart = 14,
    /// This part was never sent to the contract.
    PartMissing = 15,
    /// The parts do not add up to the announced file.
    HashMismatch = 16,
    /// For the money received so far, a due amount is not a number.
    DueNotANumber = 17,
    /// For the money received so far, a due amount is negative.
    DueNegative = 18,
    /// For the money received so far, the lines add up to more than the total.
    PaysTooMuch = 19,
    /// For the money received so far, the calculation cannot be done.
    CalculationStuck = 20,
    /// Above 50,000 bytes, a file is stored with `put_part`, then proposed with `propose_parts`.
    SendInParts = 21,
}

// The name of a broken rule and the cell where it is broken.
#[contracttype]
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Refusal {
    /// Such as `value_forged`. The full list is in docs/REFUSALS.md.
    pub reason: Symbol,
    pub sheet: String,
    pub cell: String,
    pub found: String,
    pub expected: String,
}

// A cell that differs from the active version.
#[contracttype]
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Change {
    pub sheet: String,
    pub cell: String,
    // Empty if the cell is new.
    pub before: String,
    // Empty if the cell is gone.
    pub after: String,
}

// What the contract understood of a file it accepts.
#[contracttype]
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Review {
    pub file_hash: BytesN<32>,
    // Size of the file, and its parts in order. See `part`.
    pub file_size: u32,
    pub file_parts: Vec<BytesN<32>>,
    /// How many formulas were computed again and found equal to the results in the file.
    pub formulas: u32,
    /// The first 20 changed cells, and how many there are.
    pub changes: Vec<Change>,
    pub change_count: u32,
    /// The people whose calculation changes, appears or disappears.
    pub must_sign: Vec<Address>,
}

// A version waiting for signatures.
#[contracttype]
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Proposal {
    pub proposer: Address,
    // The active version when it was proposed, 0 for the first one. Another one may have come
    // since, if it changed nobody's calculation.
    pub replaces: u32,
    pub expires_at: u64,
    pub review: Review,
    pub signed: Vec<Address>,
}

#[contracttype]
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Verdict {
    // The file breaks a rule. Nothing changes.
    Refused(Refusal),
    // The file is fine and some people have to sign it.
    Waiting(Proposal),
    // The file is now this version.
    Active(u32),
}

// A version that was active at some point.
#[contracttype]
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Version {
    pub proposer: Address,
    pub active_since: u64,
    pub review: Review,
    pub signed: Vec<Address>,
}

// Someone of the active version.
#[contracttype]
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Payee {
    pub name: String,
    pub address: Address,
    // The total due for the money received so far.
    pub due: i128,
    pub paid: i128,
    // What could not be delivered and waits for `claim`.
    pub held: i128,
}

#[contracttype]
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Status {
    pub title: String,
    pub owner: Address,
    pub token: Address,
    // 0 until a first version has all its signatures.
    pub version: u32,
    pub received: i128,
    pub paid: i128,
    pub held: i128,
    /// Present, held for nobody and not yet distributed or not given to anyone.
    pub available: i128,
    pub payees: Vec<Payee>,
    /// What is wrong with the active version for the money received, if anything: the number
    /// of an [`Error`]. The line concerned may get nothing. The others are paid.
    pub problem: Option<u32>,
    // The files waiting for signatures.
    pub waiting: Vec<BytesN<32>>,
}

// What a version gives to someone for some total.
#[contracttype]
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Share {
    pub name: String,
    pub address: Address,
    pub due: i128,
}

// One movement made by `distribute`.
#[contracttype]
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Payment {
    pub address: Address,
    pub amount: i128,
    /// `false`: the transfer failed and the amount is held.
    pub delivered: bool,
}

#[contractevent(topics = ["refused"])]
pub struct Refused {
    #[topic]
    pub by: Address,
    pub file_hash: BytesN<32>,
    pub refusal: Refusal,
}

#[contractevent(topics = ["proposed"])]
pub struct Proposed {
    #[topic]
    pub by: Address,
    pub file_hash: BytesN<32>,
    pub change_count: u32,
    pub must_sign: Vec<Address>,
}

#[contractevent(topics = ["signed"])]
pub struct Signed {
    #[topic]
    pub by: Address,
    pub file_hash: BytesN<32>,
}

#[contractevent(topics = ["cancelled"])]
pub struct Cancelled {
    #[topic]
    pub by: Address,
    pub file_hash: BytesN<32>,
}

#[contractevent(topics = ["activated"])]
pub struct Activated {
    #[topic]
    pub version: u32,
    pub file_hash: BytesN<32>,
}

// What is delivered has no event here: the token already writes one for each transfer.
#[contractevent(topics = ["held"])]
pub struct Held {
    #[topic]
    pub to: Address,
    pub amount: i128,
}

#[contractevent(topics = ["claimed"])]
pub struct Claimed {
    #[topic]
    pub to: Address,
    pub amount: i128,
}
