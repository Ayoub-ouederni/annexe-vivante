# Contract interface, version 1

One contract holds one schedule. Its address works like a bank account for the project: anyone pays it with a normal transfer. There is no administrator and no upgrade function.

## Lifecycle

```
propose ──► refused          the file breaks a rule; the reason and the cell are published
        ──► waiting ──sign──► active      everyone whose pay formula changes has signed
        ──► active           nobody's pay formula changes
```

The first version needs the signature of every payee. While a proposal waits, the current version keeps paying.

## Writing functions

| Function | Who signs | What it does |
|---|---|---|
| `__constructor(owner, token, title)` | deployer | Fixes the owner, the token and the title for good |
| `propose(from, file)` | owner or a payee | Reads a whole `.xlsx` file. The signature covers the SHA-256 of the file |
| `put_chunk(from, file_hash, index, chunk)` | owner or a payee | Stores one part of a file too large for a single transaction |
| `propose_uploaded(from, file_hash, chunks)` | owner or a payee | Same as `propose`, for a file stored in parts |
| `sign(parties, file_hash)` | each party listed | Signs a waiting version. The last missing signature activates it |
| `cancel(from, file_hash)` | the proposer | Drops a waiting version |
| `distribute()` | nobody | Pays everyone what the active version owes them now |
| `claim(party)` | the party | Collects money that could not be delivered, and opens the trustline if needed |
| `extend()` | nobody | Keeps the contract and its data alive |

## Reading functions

| Function | Returns |
|---|---|
| `status()` | Active version, totals, and for each payee: name, address, due, paid, held |
| `proposal(file_hash)` | Changed cells, who must sign, who has signed, and the effect on each person |
| `check(file)` | The verdict on a file, without storing anything |
| `preview(total)` | What each payee would be due for a given total |
| `file(version, part)` | The exact signed file, in parts |

## Rules for money

1. `received = balance + paid`. Nobody declares the income.
2. For each person, `owed = due(received) - paid - held`, never below zero.
3. If the money present covers every `owed`, everyone is paid in full. If not (someone was overpaid under an earlier version), each person gets the same fraction of what they are owed, and the rest follows with the next income.
4. A transfer that fails never blocks the others. The amount is held in the person's name until they call `claim`.
5. `paid + held` never exceeds `received`.

## Rules for changes

1. Each payee has a fingerprint of the whole calculation behind their amount, down to the total cell. Same fingerprint, same pay for every possible total, wherever the cells were moved.
2. A person must sign if their fingerprint changes, appears or disappears. This may ask for one signature too many, never for one too few.
3. A proposal targets one version. If another version becomes active first, it is stale. It also expires after 30 days.
