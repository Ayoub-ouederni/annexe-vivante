//! What the contract remembers, and for how long.

use crate::review::Reviewed;
use crate::types::{Error, Proposal, Version};
use engine::{Plan, Snapshot};
use soroban_sdk::{contracttype, crypto::Hash, Address, Bytes, BytesN, Env, IntoVal, String, Val, Vec};

/// A storage entry holds 64 KiB. The rest is margin for its key.
pub const PART_BYTES: u32 = 60_000;
/// A transaction carries and writes 132,096 bytes at most: the file, what is kept of it, and
/// the proposal. A larger file has to be stored in parts first.
pub const DIRECT_BYTES: u32 = 50_000;
/// The plan and the snapshot of a version, together.
pub const KEPT_BYTES: u32 = 70_000;

/// About 60 days, with a ledger every 5 seconds. Under this, data gets its longest life back.
const RENEW_BELOW: u32 = 60 * 24 * 60 * 12;

#[contracttype]
#[derive(Clone)]
enum Key {
    // Loaded at every call.
    Settings,
    Totals,
    // Loaded when needed.
    /// A piece of data, by its SHA-256. It can never change.
    Part(BytesN<32>),
    /// What is needed to pay, for a file.
    Plan(BytesN<32>),
    /// What the cells say, to compare with the next version.
    Snapshot(BytesN<32>),
    Proposal(BytesN<32>),
    /// The files waiting for signatures, by proposer.
    Waiting,
    Version(u32),
    Account(Address),
}

/// Fixed when the contract is created.
#[contracttype]
#[derive(Clone)]
pub struct Settings {
    pub owner: Address,
    pub token: Address,
    pub title: String,
}

#[contracttype]
#[derive(Clone, Default)]
pub struct Totals {
    /// The active version, 0 if there is none.
    pub version: u32,
    pub paid: i128,
    pub held: i128,
    /// The income already distributed.
    pub distributed: i128,
}

/// What was done for one person, whatever the versions.
#[contracttype]
#[derive(Clone, Default)]
pub struct Account {
    pub paid: i128,
    pub held: i128,
}

/// A proposal and its author.
#[contracttype]
#[derive(Clone)]
pub struct Entry {
    pub proposer: Address,
    pub file_hash: BytesN<32>,
}

pub struct Store<'a> {
    env: &'a Env,
}

impl<'a> Store<'a> {
    pub fn new(env: &'a Env) -> Self {
        Store { env }
    }

    fn get<T: soroban_sdk::TryFromVal<Env, Val>>(&self, key: &Key) -> Option<T> {
        self.env.storage().persistent().get(key)
    }

    fn set(&self, key: &Key, value: &impl IntoVal<Env, Val>) {
        self.env.storage().persistent().set(key, value);
        self.renew(key);
    }

    fn renew(&self, key: &Key) {
        let storage = self.env.storage().persistent();
        if storage.has(key) {
            let (below, to) = self.lifetime();
            storage.extend_ttl(key, below, to);
        }
    }

    fn lifetime(&self) -> (u32, u32) {
        let longest = self.env.storage().max_ttl();
        (RENEW_BELOW.min(longest), longest)
    }

    /// The contract itself, without its code: all schedules share it, and its rent for six
    /// months does not even fit in the fee of one transaction. See docs/COSTS.md.
    pub fn renew_contract(&self) {
        let (below, to) = self.lifetime();
        let contract = self.env.current_contract_address();
        self.env.deployer().extend_ttl_for_contract_instance(contract, below, to);
    }

    /// Everything the active version and the waiting ones need.
    pub fn renew_all(&self) {
        self.renew_contract();
        self.renew(&Key::Waiting);
        let version = self.totals().version;
        self.renew(&Key::Version(version));
        let active = self.version(version).map(|version| version.review);
        let waiting = self.waiting().into_iter().filter_map(|entry| self.proposal(&entry.file_hash)).map(|p| p.review);
        for review in waiting.chain(active) {
            for part in &review.file_parts {
                self.renew(&Key::Part(part));
            }
            for person in &review.must_sign {
                self.renew(&Key::Account(person));
            }
            for key in [Key::Plan, Key::Snapshot, Key::Proposal] {
                self.renew(&key(review.file_hash.clone()));
            }
        }
        if let Some(plan) = self.active_plan() {
            for line in &plan.lines {
                self.renew(&Key::Account(address(self.env, &line.address)));
            }
        }
    }

    pub fn settings(&self) -> Settings {
        // Written by the constructor: a contract without them cannot exist.
        self.env.storage().instance().get(&Key::Settings).unwrap()
    }

    pub fn set_settings(&self, settings: &Settings) {
        self.env.storage().instance().set(&Key::Settings, settings);
    }

    pub fn totals(&self) -> Totals {
        self.env.storage().instance().get(&Key::Totals).unwrap_or_default()
    }

    pub fn set_totals(&self, totals: &Totals) {
        self.env.storage().instance().set(&Key::Totals, totals);
    }

    pub fn account(&self, person: &Address) -> Account {
        self.get(&Key::Account(person.clone())).unwrap_or_default()
    }

    pub fn set_account(&self, person: &Address, account: &Account) {
        self.set(&Key::Account(person.clone()), account);
    }

    /// Stores a piece of a file under its own hash, once.
    pub fn add_part(&self, part: &Bytes) -> BytesN<32> {
        let hash = self.env.crypto().sha256(part).to_bytes();
        let key = Key::Part(hash.clone());
        if self.env.storage().persistent().has(&key) {
            self.renew(&key);
        } else {
            self.set(&key, part);
        }
        hash
    }

    pub fn part(&self, hash: &BytesN<32>) -> Option<Bytes> {
        self.get(&Key::Part(hash.clone()))
    }

    /// Puts a file back together.
    pub fn join_parts(&self, parts: &Vec<BytesN<32>>) -> Result<Bytes, Error> {
        let mut file = Bytes::new(self.env);
        for hash in parts {
            file.append(&self.part(&hash).ok_or(Error::PartMissing)?);
        }
        Ok(file)
    }

    pub fn plan(&self, file_hash: &BytesN<32>) -> Option<Plan> {
        Plan::decode(&self.get::<Bytes>(&Key::Plan(file_hash.clone()))?.to_alloc_vec())
    }

    pub fn snapshot(&self, file_hash: &BytesN<32>) -> Option<Snapshot> {
        Snapshot::decode(&self.get::<Bytes>(&Key::Snapshot(file_hash.clone()))?.to_alloc_vec())
    }

    pub fn set_schedule(&self, reviewed: &Reviewed) {
        let file_hash = &reviewed.review.file_hash;
        self.set(&Key::Plan(file_hash.clone()), &reviewed.plan);
        self.set(&Key::Snapshot(file_hash.clone()), &reviewed.snapshot);
    }

    pub fn active_plan(&self) -> Option<Plan> {
        self.plan(&self.version(self.totals().version)?.review.file_hash)
    }

    pub fn version(&self, number: u32) -> Option<Version> {
        self.get(&Key::Version(number))
    }

    pub fn set_version(&self, number: u32, version: &Version) {
        self.set(&Key::Version(number), version);
    }

    pub fn proposal(&self, file_hash: &BytesN<32>) -> Option<Proposal> {
        self.get(&Key::Proposal(file_hash.clone()))
    }

    /// Adds or updates a proposal. Each person has one: a new one replaces the previous.
    pub fn set_proposal(&self, proposal: &Proposal) {
        let (proposer, file_hash) = (&proposal.proposer, &proposal.review.file_hash);
        self.forget_proposals(|entry| entry.proposer == *proposer || entry.file_hash == *file_hash);
        let mut waiting = self.waiting();
        waiting.push_back(Entry { proposer: proposer.clone(), file_hash: file_hash.clone() });
        self.set(&Key::Waiting, &waiting);
        self.set(&Key::Proposal(file_hash.clone()), proposal);
    }

    pub fn forget_proposals(&self, forget: impl Fn(&Entry) -> bool) {
        let mut kept = Vec::new(self.env);
        for entry in self.waiting() {
            if forget(&entry) {
                self.env.storage().persistent().remove(&Key::Proposal(entry.file_hash));
            } else {
                kept.push_back(entry);
            }
        }
        self.set(&Key::Waiting, &kept);
    }

    pub fn waiting(&self) -> Vec<Entry> {
        self.get(&Key::Waiting).unwrap_or_else(|| Vec::new(self.env))
    }
}

/// The checksum of an address was verified when the file was read.
pub fn address(env: &Env, text: &engine::address::Address) -> Address {
    Address::from_string_bytes(&Bytes::from_slice(env, text))
}

pub fn sha256(env: &Env, data: &[u8]) -> [u8; 32] {
    let hash: Hash<32> = env.crypto().sha256(&Bytes::from_slice(env, data));
    hash.to_array()
}
