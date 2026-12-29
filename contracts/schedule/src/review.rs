//! From a file to a verdict: is it sound, what changed, and who has to sign.

// A refusal is made of handles to the host. It happens once per call.
#![allow(clippy::result_large_err)]

use crate::money;
use crate::store::{address, sha256, Store, KEPT_BYTES, PART_BYTES};
use crate::types::{Change, Refusal, Review};
use alloc::vec::Vec as List;
use engine::address::Address as Written;
use engine::{Party, Reason, Schedule, Snapshot};
use soroban_sdk::{Address, Bytes, BytesN, Env, String, Symbol, Vec};

/// A file that passed every check, compared with the active version.
pub struct Reviewed {
    /// The plan and the snapshot, as they are stored.
    pub plan: Bytes,
    pub snapshot: Bytes,
    pub review: Review,
}

pub fn read(env: &Env, file: &Bytes) -> Result<Schedule, Refusal> {
    let schedule = Schedule::read(&file.to_alloc_vec()).map_err(|refusal| to_refusal(env, &refusal))?;
    // Money sent to itself would count as paid and as a new income at the same time.
    let myself = env.current_contract_address();
    for (line, at) in schedule.plan.lines.iter().zip(&schedule.address_at) {
        if address(env, &line.address) == myself {
            let refusal = schedule.workbook.refuse(Reason::BadAddress, *at);
            return Err(to_refusal(env, &refusal.found(&line.address).expected(b"anyone but this contract")));
        }
    }
    // A version that cannot share the money already here would block it.
    schedule.try_total(money::received(env)).map_err(|refusal| to_refusal(env, &refusal))?;
    Ok(schedule)
}

pub fn review(env: &Env, file: &Bytes, file_hash: BytesN<32>) -> Result<Reviewed, Refusal> {
    let schedule = read(env, file)?;
    let store = Store::new(env);
    let hasher = |data: &[u8]| sha256(env, data);
    let parties = schedule.plan.parties(&hasher);
    let snapshot = Snapshot::of(&schedule);
    let kept = [schedule.plan.encode(), snapshot.encode()].map(|data| Bytes::from_slice(env, &data));
    let [plan, snapshot_bytes] = kept;
    if plan.len().max(snapshot_bytes.len()) > PART_BYTES || plan.len() + snapshot_bytes.len() > KEPT_BYTES {
        return Err(to_refusal(env, &Reason::FileTooLarge.into()));
    }
    let active = store.version(store.totals().version).map(|version| version.review.file_hash);
    let old_parties = active.as_ref().and_then(|hash| store.plan(hash)).map(|plan| plan.parties(&hasher));
    let old_snapshot = active.as_ref().and_then(|hash| store.snapshot(hash));
    let mut must_sign = Vec::new(env);
    for person in concerned(&old_parties.unwrap_or_default(), &parties) {
        must_sign.push_back(address(env, &person));
    }
    let mut changes = Vec::new(env);
    let mut change_count = 0;
    if let Some(old) = old_snapshot {
        let found = old.changes_to(&snapshot);
        change_count = found.count;
        for change in &found.list {
            changes.push_back(Change {
                sheet: text(env, &change.sheet),
                cell: text(env, &change.cell),
                before: text(env, &change.before),
                after: text(env, &change.after),
            });
        }
    }
    let mut file_parts = Vec::new(env);
    let mut start = 0;
    while start < file.len() {
        let end = file.len().min(start + PART_BYTES);
        file_parts.push_back(env.crypto().sha256(&file.slice(start..end)).to_bytes());
        start = end;
    }
    let formulas = schedule.formulas;
    let review = Review { file_hash, file_size: file.len(), file_parts, formulas, changes, change_count, must_sign };
    Ok(Reviewed { plan, snapshot: snapshot_bytes, review })
}

/// Everyone whose calculation is not the same in both versions. Without an old version,
/// that is everyone.
fn concerned(old: &[Party], new: &[Party]) -> List<Written> {
    let gone_or_changed = old.iter().filter(|party| !new.contains(party));
    let arrived = new.iter().filter(|party| !old.iter().any(|other| other.address == party.address));
    gone_or_changed.chain(arrived).map(|party| party.address).collect()
}

fn to_refusal(env: &Env, refusal: &engine::Refusal) -> Refusal {
    Refusal {
        reason: Symbol::new(env, refusal.reason.name()),
        sheet: text(env, &refusal.sheet),
        cell: text(env, &refusal.cell),
        found: text(env, &refusal.found),
        expected: text(env, &refusal.expected),
    }
}

pub fn text(env: &Env, bytes: &[u8]) -> String {
    String::from_bytes(env, bytes)
}

/// Whether nobody is left to sign.
pub fn is_complete(must_sign: &Vec<Address>, signed: &Vec<Address>) -> bool {
    must_sign.iter().all(|person| signed.contains(&person))
}
