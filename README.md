# Live Schedule

*Annexe vivante, for [Stellar Hacks: Full Orbit](https://dorahacks.io/hackathon/stellar-hacks-full-orbit/detail)*

**The Excel file everyone signed is the contract that pays them.**

Small films, records and books share their income with a spreadsheet. Whoever keeps the spreadsheet also keeps the money: the others wait, and trust.

Here, everyone signs one `.xlsx` file. A Stellar contract opens that file **inside the transaction**, runs its formulas again, and pays each person what the sheet says. If somebody changes a cell, the contract names the cell and waits for the signature of each person whose calculation changes. If somebody forges a result, it refuses, and writes why on the ledger.

![A change waits for two signatures](docs/images/waiting.png)

## How to run

You need [Node](https://nodejs.org) 20 or later. Nothing to install, no Rust, no wallet.

```
git clone https://github.com/Ayoub-ouederni/annexe-vivante.git && cd annexe-vivante && npm start
```

Then open **http://localhost:4102**. The page creates its own test accounts and its own contract on the Stellar test network, so it needs an internet connection. Three minutes are enough:

1. Five people sign the sheet. The contract has computed every formula again.
2. 18,400 arrive. Everyone is paid. The composer has no account in this currency yet: their share is held in their name, and nobody waits for them.
3. 10,000 more arrive. The investors get nothing more, because the sheet works on the total since the start.
4. Cheat. Ten tricks are ready, or change any cell yourself, or drop your own file.

The same story in a terminal, with a link for every transaction and every amount checked: `npm run play`.

## Who it is for

Producers of small films, labels, publishers and collectives who already write their split in Excel, LibreOffice or Google Sheets, and are too small for a collection agent.

They keep their spreadsheet program, not their old file: a schedule needs one cell with the total received, and a table with names, amounts and addresses. Two templates are ready, [one for a film](templates/template-film.xlsx) and [one for a record](templates/template-label.xlsx). Everything else in the sheet is free. The film follows the order of payments of the [recoupment schedule](https://web.archive.org/web/20210225133511/https://www.nzfilm.co.nz/sites/default/files/2018-06/Template%20Recoupment%20Schedule.xlsx) published by the New Zealand Film Commission.

## How it works

```
 schedule.xlsx ──► propose ──► unpack the ZIP, read the XML, run the formulas,
                               compare each result with the one stored in the file
                                 │
                 refused ◄───────┼───────► waiting ──► everyone concerned signs ──► active
         reason and cell         │         who must sign: whose calculation changes
         on the ledger           ▼
                     nobody's calculation changes: active at once

 a transfer to the contract ──► distribute ──► due for the total so far − already paid
```

- **One contract per schedule.** Its address is where the money arrives, with ordinary transfers. Nobody declares the income: it is the balance plus what was paid.
- **Cumulative.** The sheet says what each person must have received for some total. The contract pays the difference. Without this, investors would be paid back twice.
- **Signatures follow the calculation.** Each person has a fingerprint of the whole calculation behind their amount. A raise, a trap that opens above 100,000 or another address changes it. Moving rows, or fixing a typo, does not.
- **One person never blocks the others.** A transfer that fails is held in the person's name, and `claim` opens their account in this currency and pays them in one step. A line that breaks for some total, by mistake or on purpose, gives nothing until it is corrected, and the others are paid.
- **No administrator, no upgrade.** Once created, nobody can change the code of a contract, us included.
- **One engine.** The page runs the same Rust code as the contract, compiled for the browser. It shows the answer before you send anything, and the contract has the last word.

![A forged result is refused](docs/images/forged.png)

The details: [format of a schedule](docs/FORMAT.md), [functions of the contract](docs/INTERFACE.md), [reasons to refuse a file](docs/REFUSALS.md), [costs and limits](docs/COSTS.md), [attacks](docs/ATTACKS.md).

## On the Stellar test network

<!-- deployment: written by npm run deploy -->
| | |
|---|---|
| A schedule that has already lived | [`CA23R6KWJF3NFLF6JTOTXRUVYOGNE3DEEDGUSJWY2ABYBIXHFFISIWOP`](https://stellar.expert/explorer/testnet/contract/CA23R6KWJF3NFLF6JTOTXRUVYOGNE3DEEDGUSJWY2ABYBIXHFFISIWOP) |
| DEMOUSD, the test asset | [`CDFDOADAKDUSCWZOUVKJ5THRYJC3GIAYE54VCPARN7HUOFGDGB26CJQQ`](https://stellar.expert/explorer/testnet/contract/CDFDOADAKDUSCWZOUVKJ5THRYJC3GIAYE54VCPARN7HUOFGDGB26CJQQ) |
| The faucet of this asset | [`CDFUD3NBCOLJR5ONO2DVRZXCVLQPEDDITL2MWHOOOMMNJ5QE2QUPFJKW`](https://stellar.expert/explorer/testnet/contract/CDFUD3NBCOLJR5ONO2DVRZXCVLQPEDDITL2MWHOOOMMNJ5QE2QUPFJKW) |
| Hash of the code, [`prebuilt/schedule.wasm`](prebuilt/schedule.wasm) | `4b1455ec971c68972aeb9672992a8b9eeeea5df68e0064980c96bf4e2b90015f` |

Its story, one transaction at a time. The page shows it too, at `http://localhost:4102/#/CA23R6KWJF3NFLF6JTOTXRUVYOGNE3DEEDGUSJWY2ABYBIXHFFISIWOP`.

1. [Test accounts created](https://stellar.expert/explorer/testnet/tx/9747531c21ef6a76defded4cf1183db69003ac6bcbc19226590af2a405a0e8f2)
2. [Contract created](https://stellar.expert/explorer/testnet/tx/f64617ca9cfb29708425222cf1dcbe114146d0bd9eacbdfd6bf535a8fa897373)
3. [First version proposed](https://stellar.expert/explorer/testnet/tx/e69dc1b3d8448cd5e4806a750cffd7a322361314a02fcb322712c0361a755278)
4. [First version signed by the four others](https://stellar.expert/explorer/testnet/tx/e52c2d9351ccfa9d841dff503cf408763aa5e27e329ab75e776f68334a1d38ff)
5. [18,400 DEMOUSD arrive](https://stellar.expert/explorer/testnet/tx/813c350ffbc5ffa47b0af63815de0b6a41f1d4b55570debd12245b9f18f4b918)
6. [18,400 DEMOUSD shared](https://stellar.expert/explorer/testnet/tx/4f6b7dc547a6096b70e945ddb7003970850839c3321c9e88286b553f59162d21)
7. [10,000 DEMOUSD arrive](https://stellar.expert/explorer/testnet/tx/1ec6b272089e83c191bce2d23155695cdf8c5b6e80db0c00a48e687dd62cdf5f)
8. [10,000 DEMOUSD shared](https://stellar.expert/explorer/testnet/tx/e7d957e92a1b5166b8132c5b0e64a75fbf100ee1c655196e7cf601e63f709b48)
9. [A forged result, refused](https://stellar.expert/explorer/testnet/tx/0300e56577dedffd8e7f9bf52c0591510352b48addac4c7ddb4043edba8efb3f)
10. [A higher share for the producer, not signed](https://stellar.expert/explorer/testnet/tx/1eec011ee12f48f93ca05d4be30f14b69399f543ad61de7b9522c7b75e5b46a1)
<!-- /deployment -->

- **[Attacks](docs/ATTACKS.md)**: 22 attempts to cheat or to block the others, on this network. Each has its answer: a transaction to open, or the error that stopped the call before the ledger. `npm run attack` does it again.
- **Circle's test USDC**: a [contract](https://stellar.expert/explorer/testnet/contract/CASPB6H5JQ4PYZ36PITQ3Y2O5YPZXGCWLBLLWCYSM4AJ6DSAO3PFACBR) that [received 18.40 USDC](https://stellar.expert/explorer/testnet/tx/57603a0b8d144efd90ad7b9f93a034f3a8c0c42862eb9926c3b19fd30cea4f79) and [shared them](https://stellar.expert/explorer/testnet/tx/35b44c6b9b4fbca4d93e1c2ff77f01b85d82b920f31971f77fad4824182f4b9d). `npm run play:usdc` does it again.

The test network is erased from time to time. `npm run deploy` puts everything back in two minutes, with new addresses.

## What is simulated

- The film, the record, the people and the amounts are invented.
- The money of the demonstration, DEMOUSD, is our own test asset. It has no value, and a [small contract](contracts/faucet/src/lib.rs) gives it to anybody. Circle's test USDC works the same way.
- In the demonstration you play all five people. Their keys are created in your browser and stay there. To sign with your own wallet, use "Your own file". The list of wallets was tested, a signature with a real wallet extension was not.
- The schedules of this repository were saved by LibreOffice. The engine also reads real workbooks saved by Microsoft Excel (834 of the 976 it was tried on) and by Google Sheets (7), but nobody has written a schedule with those two yet.

## Limits

- The contract cannot know whether a number typed by hand is true.
- It cannot stop a buyer from paying somewhere else.
- Somebody who loses their key can no longer accept a change of their own line, nor collect money that is held for them. Everybody else is still paid.
- When somebody replaces another person halfway, their "due to date" also counts from the beginning. The sheet has to say so.
- Hidden rows, columns and sheets are refused. But a cell can still be painted white, written in tiny letters, covered by a picture, or have a format that shows another number. Before you sign, read the sheet in the page: it shows what the contract reads, without colours or formats.
- Signatures follow the calculations and the addresses. A name or a note can change without any signature, and the change is listed with the version.
- Money that the sheet gives to nobody stays in the contract, and one person can give it to themselves: nobody else's calculation changes. So give every amount to somebody.
- When a signed change becomes active, the other files that wait for signatures are dropped, and have to be proposed again.
- One transaction limits the size of a sheet: about 900 filled cells or 220 formulas, and 40 people. [The measures](docs/COSTS.md).
- 40 functions of Excel are known. [Any other one](docs/FORMAT.md#functions) is refused, never guessed.
- Everything is public: names, amounts, and the file itself.
- Test network only. Not audited. Not a legal document.

## Neighbours

- [Cellar](https://github.com/ChrisTu117/cellar) computes the formulas of a shared sheet on Gno.land and pays from it. The sheet lives on the chain, where this project starts from the Excel file itself.
- [Cellproof](https://github.com/PhiBao/cellproof) computes an Excel workbook again and compares it with the stored results, as we do. It runs off chain and does not pay.
- [split-contracts](https://github.com/Stellar-split/split-contracts) shares money on Stellar with priorities. Its rules are in the code.
- [Starksheet](https://braavos.app/starksheet-web3-spreadsheet-starknet-insights) and [dSheets](https://ethereum.org/apps/fileverse-dsheets/) are spreadsheets that talk to a chain. [FilmChain](https://filmchain.co/faq/) collects and shares the income of films as a company.

## The code

Rust for the contract and its engine, TypeScript for the page. [AGENTS.md](AGENTS.md) says where things are, how to test them and how to build them.

[Apache-2.0](LICENSE). Fonts and libraries: [NOTICE](NOTICE).
