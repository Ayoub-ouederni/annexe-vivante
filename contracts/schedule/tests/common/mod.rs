//! A small world with real accounts, a real Stellar asset and the demonstration files.
#![allow(dead_code)]

pub mod sheets;

use engine::package::Archive;
use schedule::{Error, Payment, Proposal, Refusal, ScheduleContract, ScheduleContractClient, Status, Verdict};
use soroban_sdk::testutils::Ledger;
use soroban_sdk::token::{StellarAssetClient, TokenClient};
use soroban_sdk::{testutils::Address as _, vec, xdr, Address, Bytes, BytesN, Env, String, Vec};
use std::rc::Rc;

/// One unit of the token.
pub const ONE: i128 = 10_000_000;

pub const DISTRIBUTOR: usize = 0;
pub const INVESTORS: usize = 1;
pub const PRODUCER: usize = 2;
pub const DIRECTOR: usize = 3;
pub const COMPOSER: usize = 4;

/// The formula in C16 of the film.
pub const COMPOSER_FORMULA: &str = "B20-C14-C15";

pub struct World {
    pub env: Env,
    pub token: Address,
    pub owner: Address,
    pub contract: ScheduleContractClient<'static>,
    /// The five people of templates/film.xlsx, in the order of the sheet.
    pub people: [Address; 5],
}

pub fn template(name: &str) -> std::vec::Vec<u8> {
    let path = format!("{}/../../templates/{name}.xlsx", env!("CARGO_MANIFEST_DIR"));
    std::fs::read(&path).unwrap_or_else(|error| panic!("{path}: {error}"))
}

/// The film schedule with some text of its sheet replaced, as an editor of raw files would.
pub fn film_with(changes: &[(&str, &str)]) -> std::vec::Vec<u8> {
    template_with("film", changes)
}

pub fn template_with(name: &str, changes: &[(&str, &str)]) -> std::vec::Vec<u8> {
    let film = template(name);
    let mut archive = Archive::open(&film).unwrap();
    let mut texts = std::vec::Vec::new();
    for part in ["xl/worksheets/sheet1.xml", "xl/sharedStrings.xml"] {
        texts.push((part, std::string::String::from_utf8(archive.read(part.as_bytes()).unwrap().unwrap()).unwrap()));
    }
    for (old, new) in changes {
        let found: usize = texts.iter().map(|(_, text)| text.matches(old).count()).sum();
        assert_eq!(found, 1, "{old:?} must be there once");
        for (_, text) in &mut texts {
            *text = text.replace(old, new);
        }
    }
    let mut file = film.clone();
    for (part, text) in &texts {
        file = Archive::open(&file).unwrap().with_part(part.as_bytes(), text.as_bytes());
    }
    file
}

impl World {
    pub fn new() -> Self {
        Self::with(|env, arguments| env.register(ScheduleContract, arguments))
    }

    pub fn with(register: impl Fn(&Env, (Address, Address, String)) -> Address) -> Self {
        let env = Env::default();
        env.cost_estimate().disable_resource_limits();
        env.mock_all_auths();
        env.ledger().with_mut(|ledger| {
            ledger.timestamp = 1_800_000_000;
            ledger.max_entry_ttl = 3_110_400;
        });
        let token = env.register_stellar_asset_contract_v2(Address::generate(&env)).address();
        let owner = Address::generate(&env);
        let id = register(&env, (owner.clone(), token.clone(), String::from_str(&env, "The Long Shore")));
        let contract = ScheduleContractClient::new(&env, &id);
        let film = engine::Schedule::read(&template("film")).unwrap();
        let people = core::array::from_fn(|i| {
            let person = Address::from_str(&env, core::str::from_utf8(&film.plan.lines[i].address).unwrap());
            create_account(&env, &person);
            person
        });
        World { env, token, owner, contract, people }
    }

    /// The film schedule signed by everyone. Only the composer has no trustline.
    pub fn signed() -> Self {
        let world = World::new();
        for person in &world.people[..COMPOSER] {
            world.trust(person);
        }
        world.start();
        world
    }

    pub fn start(&self) {
        let Verdict::Waiting(proposal) = self.propose(&self.owner, &template("film")) else { panic!() };
        assert_eq!(self.contract.sign(&proposal.review.must_sign, &proposal.review.file_hash), Verdict::Active(1));
    }

    pub fn trust(&self, person: &Address) {
        StellarAssetClient::new(&self.env, &self.token).trust(person);
    }

    /// An income: a plain transfer, here straight from the issuer.
    pub fn income(&self, amount: i128) {
        StellarAssetClient::new(&self.env, &self.token).mint(&self.contract.address, &amount);
    }

    pub fn balance(&self, person: &Address) -> i128 {
        match TokenClient::new(&self.env, &self.token).try_balance(person) {
            Ok(Ok(balance)) => balance,
            _ => 0,
        }
    }

    pub fn balances(&self) -> [i128; 5] {
        core::array::from_fn(|i| self.balance(&self.people[i]))
    }

    pub fn bytes(&self, data: &[u8]) -> Bytes {
        Bytes::from_slice(&self.env, data)
    }

    pub fn propose(&self, from: &Address, file: &[u8]) -> Verdict {
        self.contract.propose(from, &self.bytes(file))
    }

    pub fn try_propose(&self, from: &Address, file: &[u8]) -> Error {
        self.contract.try_propose(from, &self.bytes(file)).unwrap_err().unwrap()
    }

    pub fn waiting(&self, from: &Address, file: &[u8]) -> Proposal {
        match self.propose(from, file) {
            Verdict::Waiting(proposal) => proposal,
            other => panic!("{other:?}"),
        }
    }

    pub fn refusal(&self, file: &[u8]) -> std::string::String {
        match self.propose(&self.owner, file) {
            Verdict::Refused(refusal) => shown(&refusal),
            other => panic!("{other:?}"),
        }
    }

    pub fn hash(&self, file: &[u8]) -> BytesN<32> {
        self.env.crypto().sha256(&self.bytes(file)).to_bytes()
    }

    pub fn one(&self, person: &Address) -> Vec<Address> {
        vec![&self.env, person.clone()]
    }

    pub fn wait(&self, days: u64) {
        self.env.ledger().with_mut(|ledger| ledger.timestamp += days * 86_400);
    }

    /// The promises that hold at any time, whatever happened.
    pub fn check_books(&self) -> Status {
        let status = self.contract.status();
        let present = self.balance(&self.contract.address);
        assert_eq!(status.received, present + status.paid);
        assert_eq!(status.available, present - status.held);
        assert!(status.available >= 0, "more is held or paid than was received");
        for payee in &status.payees {
            assert!(payee.paid >= 0 && payee.held >= 0);
        }
        status
    }
}

pub fn amounts(payments: &Vec<Payment>) -> std::vec::Vec<(i128, bool)> {
    payments.iter().map(|payment| (payment.amount, payment.delivered)).collect()
}

pub fn shown(refusal: &Refusal) -> std::string::String {
    let text = |text: &String| text.to_string();
    format!(
        "{:?} {}!{} {}|{}",
        refusal.reason,
        text(&refusal.sheet),
        text(&refusal.cell),
        text(&refusal.found),
        text(&refusal.expected)
    )
}

pub fn create_account(env: &Env, person: &Address) {
    let xdr::ScAddress::Account(account_id) = person.into() else { panic!("not an account") };
    let key = Rc::new(xdr::LedgerKey::Account(xdr::LedgerKeyAccount { account_id: account_id.clone() }));
    let account = xdr::AccountEntry {
        account_id,
        balance: 100 * 10_000_000,
        flags: 0,
        home_domain: Default::default(),
        inflation_dest: None,
        num_sub_entries: 0,
        seq_num: xdr::SequenceNumber(0),
        thresholds: xdr::Thresholds([1; 4]),
        signers: xdr::VecM::default(),
        ext: xdr::AccountEntryExt::V0,
    };
    let entry = xdr::LedgerEntry {
        data: xdr::LedgerEntryData::Account(account),
        last_modified_ledger_seq: 0,
        ext: xdr::LedgerEntryExt::V0,
    };
    env.host().add_ledger_entry(&key, &Rc::new(entry), None).unwrap();
}
