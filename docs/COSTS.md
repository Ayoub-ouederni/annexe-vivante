# What the contract can take

A Soroban transaction has 400 million instructions, and running out of them cannot be caught: the whole transaction fails without an explanation. So the engine counts its own work and refuses a file that is too heavy, by name, before the network does.

The work is counted in thousands of instructions, with prices measured on the compiled contract ([`limits.rs`](../crates/engine/src/limits.rs)). A file has 290,000 of them, shared between:

| What | Price |
|---|---|
| 4 bytes of XML to unpack, check and read | 3 |
| An XML element | 35 |
| A cell that holds something | 45 |
| A formula | 80, and 21 for each of its bytes |
| One operation, or one cell read by a formula, for each total tried | 13 |

There are also plain limits: 1,500 cells, 40 lines of payees, 144 KB of XML, 16 sheets, 480 KB for the file.

## The demonstration

43 cells, 8 formulas, 5 people.

| Call | Instructions | Entries written |
|---|---|---|
| `propose`, first version | 43.9 M | 6 |
| `propose`, a forged value: refused | 28.8 M | 1 |
| `propose`, 45 % instead of 40 % | 47.2 M | 6 |
| `sign`, five people at once | 5.1 M | 9 |
| `distribute`, five people | 4.3 M | 12 |

## The largest sheets it accepts

The test looks for the largest sheet of each kind that the engine accepts, then measures it. "Next version" is the heaviest call: the same sheet with every row moved down by one, compared with the first version.

| Sheet | Largest size | First version | Next version | `distribute` |
|---|---|---|---|---|
| Rows with a number, written by Excel | 1,480 rows | 300 M | 332 M | 2 M |
| Rows with a number, written by LibreOffice | 913 rows | 278 M | 298 M | 2 M |
| Rows with a short text | 1,123 rows | 310 M | 338 M | 2 M |
| Empty cells with a border | 5,608 cells | 307 M | 308 M | 2 M |
| A chain of cells, each needing the one above | 244 formulas | 276 M | 341 M | 40 M |
| One formula copied down | 238 formulas | 211 M | 268 M | 2 M |
| Very long formulas | 790 additions | 260 M | 333 M | 57 M |
| A table searched by 8 people for every total | 99 rows | 333 M | 370 M | 36 M |
| 40 people, and amounts to read | 802 rows | 324 M | 372 M | 36 M |

Paying always costs much less than proposing: only the cells that lead to a payment are kept, and what does not depend on the total was calculated once and for all. So a sheet that was accepted can be paid.

One step above these sizes, and at 2 and 10 times these sizes, the contract refuses by name. The most expensive refusal costs 288 M.

## Measuring again

```
cargo test -p schedule --test costs -- --nocapture
```

The test runs the compiled contract, `prebuilt/schedule.wasm`, and fails if any call goes over a limit of the network: instructions, memory, entries, bytes written, size of the answer.

The contract is 130,007 bytes, for a limit of 131,072. It is compiled for size. Compiled for speed it would use a quarter less instructions, but it would not fit.
