//! A file as the contract reads it, and the verdict it would give.

use crate::json::Json;
use crate::sha256;
use alloc::vec::Vec;
use engine::refusal::{cell_name, Position};
use engine::value::Value;
use engine::workbook::Workbook;
use engine::{concerned, Refusal, Schedule, Snapshot};

fn units(amount: i128) -> Json {
    alloc::format!("{amount}").as_str().into()
}

pub fn refusal(refusal: &Refusal) -> Json {
    Json::Object(alloc::vec![
        ("reason", refusal.reason.name().into()),
        ("sheet", refusal.sheet.as_slice().into()),
        ("cell", refusal.cell.as_slice().into()),
        ("found", refusal.found.as_slice().into()),
        ("expected", refusal.expected.as_slice().into()),
    ])
}

pub fn place(workbook: &Workbook, at: Position) -> Vec<(&'static str, Json)> {
    alloc::vec![("sheet", workbook.sheet_name(at).into()), ("cell", cell_name(at.row, at.column).as_slice().into())]
}

fn grid(workbook: &Workbook) -> Json {
    let cells = workbook.cells.iter().map(|cell| {
        let kind = match &cell.stored {
            Value::Number(_) => "number",
            Value::Text(_) => "text",
            Value::Bool(_) => "bool",
            Value::Error(_) => "error",
            Value::Empty => "empty",
        };
        let mut fields = alloc::vec![
            ("sheet", Json::Number(cell.at.sheet as usize)),
            ("row", Json::Number(cell.at.row as usize)),
            ("column", Json::Number(cell.at.column as usize)),
            ("kind", kind.into()),
            ("value", cell.stored.display().as_slice().into()),
        ];
        if let Some(formula) = &cell.formula {
            fields.push(("formula", formula.as_slice().into()));
        }
        Json::Object(fields)
    });
    let sheets = workbook.names.sheets.iter().map(|name| name.as_slice().into());
    Json::Object(alloc::vec![("sheets", sheets.collect()), ("cells", cells.collect())])
}

/// The cells of a file, then its schedule or the reason it has none.
///
/// `received` is the money the contract has received, in units. A schedule that cannot share
/// it has both: the contract refuses it as a new version, but an old one may be active.
pub fn read(file: &[u8], received: i128) -> Json {
    let workbook = match Workbook::read(file) {
        Ok(workbook) => workbook,
        Err(problem) => return Json::Object(alloc::vec![("refused", refusal(&problem))]),
    };
    let mut fields = alloc::vec![("grid", grid(&workbook))];
    let checked = Schedule::check(workbook);
    if let Ok(schedule) = &checked {
        fields.push(("schedule", describe(schedule)));
    }
    if let Err(problem) = checked.and_then(|schedule| schedule.try_total(received)) {
        fields.push(("refused", refusal(&problem)));
    }
    Json::Object(fields)
}

fn describe(schedule: &Schedule) -> Json {
    let lines = schedule.plan.lines.iter().zip(&schedule.due_at).zip(&schedule.address_at);
    let payees = lines.map(|((line, due_at), address_at)| {
        Json::Object(alloc::vec![
            ("name", line.name.as_slice().into()),
            ("address", line.address.as_slice().into()),
            ("due", Json::Object(place(&schedule.workbook, *due_at))),
            ("addressAt", Json::Object(place(&schedule.workbook, *address_at))),
        ])
    });
    Json::Object(alloc::vec![
        ("totalAt", Json::Object(place(&schedule.workbook, schedule.total_at))),
        ("totalInFile", Value::Number(schedule.total_in_file).display().as_slice().into()),
        ("formulas", Json::Number(schedule.formulas as usize)),
        ("payees", payees.collect()),
    ])
}

/// What one person must have received for some total, in units.
struct Share<'a> {
    name: &'a [u8],
    address: &'a [u8],
    due: i128,
}

/// The share of each person, as the contract would pay it: a line that breaks gives nothing.
/// Several lines for the same address are added up.
fn shares(schedule: &Schedule, total: i128) -> Vec<Share<'_>> {
    let mut shares: Vec<Share> = Vec::new();
    for (line, due) in schedule.plan.lines.iter().zip(schedule.plan.dues(total).amounts) {
        match shares.iter_mut().find(|share| share.address == line.address) {
            Some(share) => share.due += due,
            None => shares.push(Share { name: &line.name, address: &line.address, due }),
        }
    }
    shares
}

/// What each person must have received for some total.
pub fn dues(file: &[u8], total: i128) -> Option<Json> {
    let schedule = Schedule::read(file).ok()?;
    let shares = shares(&schedule, total).into_iter().map(|share| {
        Json::Object(alloc::vec![
            ("name", share.name.into()),
            ("address", share.address.into()),
            ("due", units(share.due)),
        ])
    });
    Some(shares.collect())
}

/// What a new version changes: cells, people who must sign, and amounts for some total.
pub fn compare(old: &[u8], new: &[u8], total: i128) -> Option<Json> {
    let (old, new) = (Schedule::read(old).ok()?, Schedule::read(new).ok()?);
    let [before, after] = [&old, &new].map(|one| Snapshot::new(one, one.plan.parties(&sha256)));
    let found = before.changes_to(&after);
    let changes = found.list.iter().map(|change| {
        Json::Object(alloc::vec![
            ("sheet", change.sheet.as_slice().into()),
            ("cell", change.cell.as_slice().into()),
            ("before", change.before.as_slice().into()),
            ("after", change.after.as_slice().into()),
        ])
    });
    let (old_shares, new_shares) = (shares(&old, total), shares(&new, total));
    let due = |shares: &[Share], address: &[u8]| {
        shares.iter().find(|share| share.address == address).map_or(0, |share| share.due)
    };
    let gone = old_shares.iter().filter(|share| !new_shares.iter().any(|other| other.address == share.address));
    let effects = new_shares.iter().chain(gone).map(|share| {
        Json::Object(alloc::vec![
            ("name", share.name.into()),
            ("address", share.address.into()),
            ("before", units(due(&old_shares, share.address))),
            ("after", units(due(&new_shares, share.address))),
        ])
    });
    Some(Json::Object(alloc::vec![
        ("changeCount", Json::Number(found.count as usize)),
        ("changes", changes.collect()),
        ("mustSign", concerned(&before.people, &after.people).iter().map(|person| person.as_slice().into()).collect()),
        ("effects", effects.collect()),
    ]))
}
