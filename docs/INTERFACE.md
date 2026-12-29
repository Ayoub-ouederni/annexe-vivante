# Contract interface, version 1

One contract holds one schedule. Its address works like a bank account for the project: anyone pays it with a normal transfer. There is no administrator and no upgrade function.

## Lifecycle

```
propose ──► Refused          the file breaks a rule: the reason and the cell are written on the ledger
        ──► Waiting ──sign──► Active      everyone whose calculation changes has signed
        ──► Active           nobody's calculation changes
```

The first version needs the signature of every payee. While a version waits, the active one keeps paying.

## Functions that write

| Function | Who signs | What it does |
|---|---|---|
| `__constructor(owner, token, title)` | the deployer | Fixes the owner, the token and the title for good |
| `propose(from, file)` | the owner or a payee | Reads a whole `.xlsx` file, up to 50,000 bytes. The signature covers the SHA-256 of the file. Returns a `Verdict` |
| `put_part(part)` | nobody | Stores up to 60,000 bytes of a larger file, and returns their SHA-256. A part never changes |
| `propose_parts(from, file_hash, parts)` | the owner or a payee | The same as `propose`, for a file stored in parts |
| `sign(people, file_hash)` | each person listed | Signs a waiting version. The last missing signature makes it active |
| `cancel(from, file_hash)` | the proposer | Withdraws a waiting version |
| `distribute()` | nobody | Pays everyone what the active version owes them now |
| `claim(person)` | the person | Collects money that could not be delivered, and opens the trustline if needed |
| `extend()` | nobody | Keeps the contract and its data alive for as long as the network allows. Its code is shared by all the schedules and has [its own rent](COSTS.md#in-lumens) |

The owner can propose versions, starting with the first one. They have no other power: they cannot take money, and their proposals need the same signatures as any other.

## Functions that read

| Function | Returns |
|---|---|
| `status()` | Active version, money received, paid, held and available, what is wrong with a line if anything, and for each payee their name, address, due, paid and held |
| `check(file)` | The verdict on a file, without keeping anything |
| `preview(file_hash, total)` | What a waiting version gives to each person for some total income. Without a hash, the active one. An error if a line breaks for this total |
| `proposal(file_hash)` | A waiting version: changed cells, who must sign, who has signed, when it expires |
| `version(number)` | A version that is or was active: its file, its signatures, its date |
| `part(hash)` | A part of a stored file. `file_parts` lists the parts of a version in order: put together, they are the exact signed file |
| `account(person)` | What was paid to someone and what is held for them, even if they left the schedule |

## Rules for money

1. `received = balance + paid`. Nobody declares the income.
2. For each person, `owed = due(received) - paid - held`, never below zero.
3. Each line stands alone. If one gives no usable amount for this total (a text, less than zero, a calculation that takes too long), its `due` is zero until it is corrected, and the others are paid.
4. If the lines promise more than what was received, they are served in turn until nothing is left. Those whose calculation did not change in the last version come first, so whoever changed theirs last is the one who waits.
5. If the money present covers every `owed`, everyone is paid in full. That is the normal case.
6. If it does not, someone was paid more under an earlier version than the new one gives them. Nothing is taken back. The money goes first to what each person earned on the new income, then to what they were already owed, each time in proportion. The rest follows with the next incomes.
7. A transfer that fails never blocks the others. The amount is held in the person's name until they call `claim`.
8. `paid + held` never exceeds `received`.

Rules 3 and 4 are for what the checks of a file cannot see: they try some totals, not all of them. Without these rules, one person could write a line that breaks at some total, with no signature but their own, and stop everybody's pay.

## Rules for changes

1. Each payee has a fingerprint of the whole calculation behind their amount, down to the total cell. Same fingerprint, same pay for every possible total, wherever the cells were moved. A calculation that does not use the total counts by its result: writing `=4*3600` instead of `14400` changes nobody's fingerprint.
2. A person must sign if their fingerprint changes, appears or disappears. This may ask for one signature too many, never for one too few.
3. The list of changed cells is there for people to read. It follows the rows that were added or removed. It does not decide who signs.
4. A version is proposed against the active one. When another one becomes active and changes somebody's calculation, those that still wait are dropped: people had signed a comparison that is no longer true. A change that concerns nobody, such as a note, drops nothing. A proposal also expires after 30 days. Each person has one waiting proposal at most.
5. A file that could not share the money already received is refused.

## What is written on the ledger

Events: `refused` (reason, sheet, cell, what was found, what was expected), `proposed`, `signed`, `cancelled`, `activated`, `held`, `claimed`. A payment that arrives has no event of its own: the token already writes one.

A refused file is an answer, not a failed transaction, so the reason stays public. Mistakes in the way the contract is called are errors with a number, listed in [`types.rs`](../contracts/schedule/src/types.rs). The reasons for refusing a file are in [REFUSALS.md](REFUSALS.md).
