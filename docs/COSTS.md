# What the contract can take

A Soroban transaction has 400 million instructions, and running out of them cannot be caught: the whole transaction fails without an explanation. So the engine counts its own work and refuses a file that is too heavy, by name, before the network does.

The work is counted in thousands of instructions, with prices measured on the compiled contract ([`limits.rs`](../crates/engine/src/limits.rs)). A file has 290,000 of them, shared between:

| What | Price |
|---|---|
| 4 bytes of XML to unpack, check and read | 3 |
| An XML element | 35 |
| A cell that holds something | 45 |
| A formula | 80, and 21 for each of its bytes |
| A cell named by a formula, even if a condition keeps it from being read | 30, and 15 more if it is a formula too |
| One operation, or one cell read by a formula, for each total tried | 13 |

There are also plain limits: 1,500 cells, 40 lines of payees, 144 KB of XML, 16 sheets, 480 KB for the file.

## The demonstration

43 cells, 8 formulas, 5 people.

| Call | Instructions | Entries written |
|---|---|---|
| `propose`, first version | 45.5 M | 6 |
| `propose`, a forged value: refused | 28.9 M | 1 |
| `propose`, 45 % instead of 40 % | 47.3 M | 6 |
| `sign`, five people at once | 5.1 M | 9 |
| `distribute`, five people | 4.3 M | 12 |

## The largest sheets it accepts

The test looks for the largest sheet of each kind that the engine accepts, then measures it. "Next version" is the heaviest call: the same sheet with every row moved down by one, compared with the first version.

| Sheet | Largest size | First version | Next version | Next version, on the test network | `distribute` |
|---|---|---|---|---|---|
| Rows with a number, written by Excel | 1,480 rows | 307 M | 339 M | 320 M | 2 M |
| Rows with a number, written by LibreOffice | 913 rows | 283 M | 303 M | 309 M | 2 M |
| Rows with a short text | 1,123 rows | 338 M | 367 M | 359 M | 2 M |
| Empty cells with a border | 5,608 cells | 308 M | 309 M | 288 M | 2 M |
| A chain of cells, each needing the one above | 229 formulas | 270 M | 301 M | 294 M | 39 M |
| One formula copied down | 226 formulas | 203 M | 257 M | 214 M | 2 M |
| Very long formulas | 731 additions | 245 M | 274 M | 268 M | 54 M |
| A table searched by 8 people for every total | 83 rows | 297 M | 305 M | 300 M | 32 M |
| Areas that a condition leaves out | 598 cells | 197 M | 213 M | 212 M | 20 M |
| 40 people, and amounts to read | 790 rows | 333 M | 367 M | 359 M | 36 M |

The numbers come from the tests, except for the test network. There, each file was made 2 % smaller, to leave room for the addresses of real accounts, then signed, replaced and paid with real transactions. [The heaviest of these transactions](https://stellar.expert/explorer/testnet/tx/7234644501e6ebbf5191614fddaf17f197006fae6cd6962dee8a5c8ff9cd4cc3).

Paying always costs much less than proposing: only the cells that lead to a payment are kept, and what does not depend on the total was calculated once and for all. So a sheet that was accepted can be paid.

A formula can still be written to become heavy at one total only, where nobody looked. When a payment has used its share of the work, the contract gives up on the lines that are left, and pays the others. In the test, one person makes their own line sort 4,500 cells when the total is between two amounts. Proposing it costs 221 M, and the two paydays inside the trap 34 M and 52 M.

One step above these sizes, and at 2 and 10 times these sizes, the contract refuses by name. The most expensive refusal costs 270 M.

## In lumens

What the test network charged for the demonstration on 29 December 2026. Most of it is rent: everything a schedule writes is paid for six months in advance.

| Call | Fee |
|---|---|
| Create a contract | 0.20 XLM |
| `propose`: the whole file and its calculation, kept for six months | 6.76 XLM |
| `sign`, four people | 0.40 XLM |
| `distribute`, five people: the first one opens an account in the contract for each | 0.43 XLM |
| `distribute`, the next ones | 0.0025 XLM |
| `propose`, refused | 0.004 XLM |

The code is another matter. The network charges rent on the size of a program in memory, and for this one, six months cost **446 XLM**. That is paid once for all the schedules, which share the same code. It is more than the largest fee a transaction can have, so no function of the contract tries to pay it: a payday must not become impossible because the rent of the code is due. `npm run extend` pays it in two steps, with an ordinary operation that anybody can send. Code that nobody extends is archived, never lost: the next call restores it, and pays for it. This rule of the network was not tried here.

The prices of the main network were not measured.

## Measuring again

```
cargo test -p schedule --test costs -- --nocapture
```

The test runs the compiled contract, `prebuilt/schedule.wasm`, and fails if any call goes over a limit of the network: instructions, memory, entries, bytes written, size of the answer.

It also damages real files at random and checks that the compiled contract always answers, within the limits. Another test does the same with every workbook of a folder:

```
WORKBOOKS=<folder> cargo test -p schedule --test costs -- --ignored --nocapture
```

It was run on 976 workbooks, most of them from the test suites of LibreOffice, Apache POI and IronCalc: an answer for each, and 299 M at most.

To measure on the test network:

```
SAVE_SHEETS=<folder> cargo test -p schedule --test costs shape
npm run measure -- <folder>
```

The contract is 130,260 bytes, for a limit of 131,072. It is compiled for size. Compiled for speed it would use a quarter less instructions, but it would not fit.
