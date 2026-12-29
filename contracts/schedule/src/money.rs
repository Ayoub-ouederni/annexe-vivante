//! Money comes in by plain transfers and goes out as the active version says.
//! The rules themselves are in crates/settlement.

use crate::review::text;
use crate::store::{address, Account, Store};
use crate::types::{Error, Held, Payee, Payment, Share, Status};
use alloc::vec::Vec as List;
use engine::{DueProblem, Dues, Plan};
use settlement::Position;
use soroban_sdk::{token::TokenClient, Address, Env, String, Vec};

/// A person of a plan, with all their lines added up.
struct Person {
    name: String,
    address: Address,
    lines: List<usize>,
}

impl Person {
    fn due(&self, dues: &[i128]) -> i128 {
        self.lines.iter().map(|line| dues[*line]).sum()
    }
}

fn people(env: &Env, plan: &Plan) -> List<Person> {
    let mut written: List<engine::address::Address> = List::new();
    let mut people: List<Person> = List::new();
    for (i, line) in plan.lines.iter().enumerate() {
        match written.iter().position(|other| *other == line.address) {
            Some(known) => people[known].lines.push(i),
            None => {
                written.push(line.address);
                people.push(Person {
                    name: text(env, &line.name),
                    address: address(env, &line.address),
                    lines: List::from([i]),
                });
            }
        }
    }
    people
}

fn name(problem: DueProblem) -> Error {
    match problem {
        DueProblem::NotANumber(..) => Error::DueNotANumber,
        DueProblem::Negative(..) => Error::DueNegative,
        DueProblem::TooMuch(_) => Error::PaysTooMuch,
        DueProblem::Stuck(_) => Error::CalculationStuck,
    }
}

/// What a plan gives to each person for some total.
pub fn shares(env: &Env, plan: &Plan, total: i128) -> Result<Vec<Share>, Error> {
    let Dues { amounts: dues, problem } = plan.dues(total);
    if let Some(problem) = problem {
        return Err(name(problem));
    }
    let mut shares = Vec::new(env);
    for person in people(env, plan) {
        shares.push_back(Share { due: person.due(&dues), name: person.name, address: person.address });
    }
    Ok(shares)
}

/// Everything received since the beginning. Nobody declares it: it is what is here, plus
/// what already left.
pub fn received(env: &Env) -> i128 {
    let store = Store::new(env);
    balance(env, &store.settings().token) + store.totals().paid
}

fn balance(env: &Env, token: &Address) -> i128 {
    TokenClient::new(env, token).balance(&env.current_contract_address())
}

/// Pays everyone what the active version owes them now. A line that gives no usable amount
/// does not stop the others, see [`Plan::dues`].
pub fn distribute(env: &Env) -> Result<Vec<Payment>, Error> {
    let store = Store::new(env);
    let plan = store.active_plan().ok_or(Error::NotActiveYet)?;
    let token = TokenClient::new(env, &store.settings().token);
    let myself = env.current_contract_address();
    let mut totals = store.totals();
    let present = token.balance(&myself);
    let received = present + totals.paid;
    let after = plan.dues(received).amounts;
    // Only sets the order of payment.
    let before = plan.dues(totals.distributed).amounts;
    let people = people(env, &plan);
    let mut accounts: List<Account> = people.iter().map(|person| store.account(&person.address)).collect();
    let positions: List<Position> = people
        .iter()
        .zip(&accounts)
        .map(|(person, account)| Position {
            due_before: person.due(&before),
            due: person.due(&after),
            paid: account.paid,
            held: account.held,
        })
        .collect();
    let mut done = Vec::new(env);
    let amounts = settlement::payments(&positions, present - totals.held);
    for ((person, account), amount) in people.iter().zip(&mut accounts).zip(amounts) {
        if amount == 0 {
            continue;
        }
        // One person who cannot receive must not block the others: no trustline, full or
        // frozen account. The amount then waits in their name.
        let delivered = matches!(token.try_transfer(&myself, &person.address, &amount), Ok(Ok(())));
        if delivered {
            account.paid += amount;
            totals.paid += amount;
        } else {
            account.held += amount;
            totals.held += amount;
            Held { to: person.address.clone(), amount }.publish(env);
        }
        store.set_account(&person.address, account);
        done.push_back(Payment { address: person.address.clone(), amount, delivered });
    }
    totals.distributed = received;
    store.set_totals(&totals);
    Ok(done)
}

pub fn status(env: &Env) -> Status {
    let store = Store::new(env);
    let (settings, totals) = (store.settings(), store.totals());
    let present = balance(env, &settings.token);
    let received = present + totals.paid;
    let mut payees = Vec::new(env);
    let mut problem = None;
    if let Some(plan) = store.active_plan() {
        let dues = plan.dues(received);
        problem = dues.problem.map(|problem| name(problem) as u32);
        for person in people(env, &plan) {
            let Account { paid, held } = store.account(&person.address);
            payees.push_back(Payee {
                due: person.due(&dues.amounts),
                name: person.name,
                address: person.address,
                paid,
                held,
            });
        }
    }
    let mut waiting = Vec::new(env);
    for entry in store.waiting() {
        waiting.push_back(entry.file_hash);
    }
    Status {
        title: settings.title,
        owner: settings.owner,
        token: settings.token,
        version: totals.version,
        received,
        paid: totals.paid,
        held: totals.held,
        available: present - totals.held,
        payees,
        problem,
        waiting,
    }
}
