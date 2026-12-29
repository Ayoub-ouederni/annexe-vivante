//! A contract that holds a revenue schedule: the .xlsx file itself, signed by everyone it pays.
//!
//! It opens the file, computes every formula again, and pays each person what their line
//! says for the money received since the beginning. See docs/INTERFACE.md.
//!
//! There is no administrator and no way to replace this code.

#![no_std]
extern crate alloc;

mod money;
mod review;
mod store;
mod types;

use soroban_sdk::{
    contract, contractimpl, token::StellarAssetClient, token::TokenClient, Address, Bytes, BytesN, Env, IntoVal,
    String, Vec,
};
use store::{Settings, Store, Totals, DIRECT_BYTES, PART_BYTES};
pub use types::*;

/// Decimals of a Stellar asset. The engine cuts amounts there.
const DECIMALS: u32 = engine::DECIMALS;
/// How long a proposal waits for its signatures, in seconds.
const PROPOSAL_LIFE: u64 = 30 * 24 * 60 * 60;

#[contract]
pub struct ScheduleContract;

#[contractimpl]
impl ScheduleContract {
    /// `owner` may propose versions, starting with the first one. They have no other power.
    pub fn __constructor(env: Env, owner: Address, token: Address, title: String) -> Result<(), Error> {
        if TokenClient::new(&env, &token).decimals() != DECIMALS {
            return Err(Error::TokenNotSupported);
        }
        if title.is_empty() || title.len() > 100 {
            return Err(Error::BadTitle);
        }
        let store = Store::new(&env);
        store.set_settings(&Settings { owner, token, title });
        store.set_totals(&Totals::default());
        store.renew_contract();
        Ok(())
    }

    // ---- Versions

    /// Reads a file and says whether it can become the next version. The signature of `from`
    /// covers the SHA-256 of the file, and counts if they are among those who must sign.
    ///
    /// A file that breaks a rule is refused with the name of the rule and of the cell. That
    /// is an answer, not an error, so that the refusal stays written on the ledger.
    pub fn propose(env: Env, from: Address, file: Bytes) -> Result<Verdict, Error> {
        if file.len() > DIRECT_BYTES {
            return Err(Error::SendInParts);
        }
        let file_hash = env.crypto().sha256(&file).to_bytes();
        from.require_auth_for_args((file_hash.clone(),).into_val(&env));
        propose_file(&env, from, file, file_hash)
    }

    /// Stores one part of a file too large for a single transaction, and returns its
    /// SHA-256. A part can be up to 60,000 bytes and can never change.
    pub fn put_part(env: Env, part: Bytes) -> Result<BytesN<32>, Error> {
        if part.is_empty() || part.len() > PART_BYTES {
            return Err(Error::BadPart);
        }
        Ok(Store::new(&env).add_part(&part))
    }

    /// The same as `propose`, for a file stored in parts.
    pub fn propose_parts(
        env: Env,
        from: Address,
        file_hash: BytesN<32>,
        parts: Vec<BytesN<32>>,
    ) -> Result<Verdict, Error> {
        from.require_auth_for_args((file_hash.clone(),).into_val(&env));
        let file = Store::new(&env).join_parts(&parts)?;
        if env.crypto().sha256(&file).to_bytes() != file_hash {
            return Err(Error::HashMismatch);
        }
        propose_file(&env, from, file, file_hash)
    }

    /// Signs a waiting version, by the SHA-256 of its file. Several people can sign in the
    /// same transaction. The last missing signature makes the version active.
    pub fn sign(env: Env, people: Vec<Address>, file_hash: BytesN<32>) -> Result<Verdict, Error> {
        let store = Store::new(&env);
        let mut proposal = store.proposal(&file_hash).ok_or(Error::NoSuchProposal)?;
        check_current(&env, &proposal)?;
        for person in people {
            if !proposal.review.must_sign.contains(&person) {
                return Err(Error::NothingToSign);
            }
            if proposal.signed.contains(&person) {
                return Err(Error::AlreadySigned);
            }
            person.require_auth_for_args((file_hash.clone(),).into_val(&env));
            Signed { by: person.clone(), file_hash: file_hash.clone() }.publish(&env);
            proposal.signed.push_back(person);
        }
        Ok(save(&env, proposal))
    }

    /// Withdraws a waiting version.
    pub fn cancel(env: Env, from: Address, file_hash: BytesN<32>) -> Result<(), Error> {
        from.require_auth();
        let store = Store::new(&env);
        let proposal = store.proposal(&file_hash).ok_or(Error::NoSuchProposal)?;
        if proposal.proposer != from {
            return Err(Error::NotTheProposer);
        }
        store.forget_proposals(|entry| entry.file_hash == file_hash);
        Cancelled { by: from, file_hash }.publish(&env);
        Ok(())
    }

    // ---- Money

    /// Pays everyone what the active version owes them now. Anyone can call it.
    pub fn distribute(env: Env) -> Result<Vec<Payment>, Error> {
        let done = money::distribute(&env)?;
        Store::new(&env).renew_contract();
        Ok(done)
    }

    /// Collects what could not be delivered to `person`, opening their trustline if needed.
    pub fn claim(env: Env, person: Address) -> Result<i128, Error> {
        person.require_auth();
        let store = Store::new(&env);
        let mut account = store.account(&person);
        let amount = account.held;
        if amount == 0 {
            return Err(Error::NothingHeld);
        }
        let token = store.settings().token;
        // Does nothing if the trustline exists. Tokens that are not Stellar assets have none.
        let _ = StellarAssetClient::new(&env, &token).try_trust(&person);
        match TokenClient::new(&env, &token).try_transfer(&env.current_contract_address(), &person, &amount) {
            Ok(Ok(())) => {}
            _ => return Err(Error::StillNotDeliverable),
        }
        account.held = 0;
        account.paid += amount;
        store.set_account(&person, &account);
        let mut totals = store.totals();
        totals.held -= amount;
        totals.paid += amount;
        store.set_totals(&totals);
        Claimed { to: person, amount }.publish(&env);
        Ok(amount)
    }

    /// Keeps the contract and its data alive for as long as the network allows.
    pub fn extend(env: Env) {
        Store::new(&env).renew_all();
    }

    // ---- Reading, free of charge

    /// Where the money is and what everyone is due.
    pub fn status(env: Env) -> Status {
        money::status(&env)
    }

    /// The verdict on a file, without keeping anything.
    pub fn check(env: Env, file: Bytes) -> Verdict {
        let file_hash = env.crypto().sha256(&file).to_bytes();
        match review::review(&env, &file, file_hash) {
            Err(refusal) => Verdict::Refused(refusal),
            Ok(reviewed) => {
                let owner = Store::new(&env).settings().owner;
                Verdict::Waiting(new_proposal(&env, owner, reviewed.review))
            }
        }
    }

    /// What each person must have received in total, for some total income.
    pub fn preview(env: Env, total: i128) -> Result<Vec<Share>, Error> {
        let plan = Store::new(&env).active_plan().ok_or(Error::NotActiveYet)?;
        money::shares(&env, &plan, total)
    }

    pub fn proposal(env: Env, file_hash: BytesN<32>) -> Option<Proposal> {
        Store::new(&env).proposal(&file_hash)
    }

    /// What a waiting version changes for everyone, for some total income.
    pub fn effects(env: Env, file_hash: BytesN<32>, total: i128) -> Result<Vec<Effect>, Error> {
        let store = Store::new(&env);
        let new = store.plan(&file_hash).ok_or(Error::NoSuchProposal)?;
        let new = money::shares(&env, &new, total)?;
        let old = match store.active_plan() {
            Some(plan) => money::shares(&env, &plan, total)?,
            None => Vec::new(&env),
        };
        let due = |shares: &Vec<Share>, person: &Address| {
            shares.iter().find(|share| share.address == *person).map_or(0, |share| share.due)
        };
        let mut effects = Vec::new(&env);
        for share in &new {
            let before = due(&old, &share.address);
            effects.push_back(Effect { name: share.name, address: share.address, before, after: share.due });
        }
        for share in old {
            if !new.iter().any(|other| other.address == share.address) {
                effects.push_back(Effect { name: share.name, address: share.address, before: share.due, after: 0 });
            }
        }
        Ok(effects)
    }

    /// A version that is or was active.
    pub fn version(env: Env, number: u32) -> Option<Version> {
        Store::new(&env).version(number)
    }

    /// A part of a stored file, by its SHA-256. `file_parts` lists them in order.
    pub fn part(env: Env, hash: BytesN<32>) -> Option<Bytes> {
        Store::new(&env).part(&hash)
    }

    /// What was paid to someone and what is held for them, even if they left the schedule.
    pub fn account(env: Env, person: Address) -> (i128, i128) {
        let account = Store::new(&env).account(&person);
        (account.paid, account.held)
    }
}

fn propose_file(env: &Env, from: Address, file: Bytes, file_hash: BytesN<32>) -> Result<Verdict, Error> {
    let store = Store::new(env);
    store.renew_contract();
    if from != store.settings().owner && !is_payee(env, &store, &from) {
        return Err(Error::NotAParty);
    }
    let active = store.version(store.totals().version);
    if active.is_some_and(|version| version.review.file_hash == file_hash) {
        return Err(Error::AlreadyActive);
    }
    if store.proposal(&file_hash).is_some_and(|proposal| check_current(env, &proposal).is_ok()) {
        return Err(Error::AlreadyProposed);
    }
    let reviewed = match review::review(env, &file, file_hash.clone()) {
        Ok(reviewed) => reviewed,
        Err(refusal) => {
            Refused { by: from, file_hash, refusal: refusal.clone() }.publish(env);
            return Ok(Verdict::Refused(refusal));
        }
    };
    let mut start = 0;
    while start < file.len() {
        let end = file.len().min(start + PART_BYTES);
        store.add_part(&file.slice(start..end));
        start = end;
    }
    store.set_schedule(&reviewed);
    let review = reviewed.review;
    Proposed { by: from.clone(), file_hash, change_count: review.change_count, must_sign: review.must_sign.clone() }
        .publish(env);
    let mut proposal = new_proposal(env, from.clone(), review);
    if proposal.review.must_sign.contains(&from) {
        proposal.signed.push_back(from);
    }
    Ok(save(env, proposal))
}

fn is_payee(env: &Env, store: &Store, person: &Address) -> bool {
    store.active_plan().is_some_and(|plan| plan.lines.iter().any(|line| store::address(env, &line.address) == *person))
}

fn new_proposal(env: &Env, proposer: Address, review: Review) -> Proposal {
    Proposal {
        proposer,
        replaces: Store::new(env).totals().version,
        expires_at: env.ledger().timestamp() + PROPOSAL_LIFE,
        review,
        signed: Vec::new(env),
    }
}

fn check_current(env: &Env, proposal: &Proposal) -> Result<(), Error> {
    if proposal.replaces != Store::new(env).totals().version {
        return Err(Error::ProposalStale);
    }
    if env.ledger().timestamp() > proposal.expires_at {
        return Err(Error::ProposalExpired);
    }
    Ok(())
}

/// Keeps a proposal waiting, or makes it the active version if nobody is left to sign.
fn save(env: &Env, proposal: Proposal) -> Verdict {
    let store = Store::new(env);
    if !review::is_complete(&proposal.review.must_sign, &proposal.signed) {
        store.set_proposal(&proposal);
        return Verdict::Waiting(proposal);
    }
    // The other proposals compared themselves with a version that is no longer active.
    store.forget_proposals(|_| true);
    let mut totals = store.totals();
    totals.version += 1;
    store.set_totals(&totals);
    let Proposal { proposer, review, signed, .. } = proposal;
    Activated { version: totals.version, file_hash: review.file_hash.clone() }.publish(env);
    store.set_version(totals.version, &Version { proposer, active_since: env.ledger().timestamp(), review, signed });
    Verdict::Active(totals.version)
}
