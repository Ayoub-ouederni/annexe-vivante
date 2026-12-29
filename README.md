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
- **One person never blocks the others.** A transfer that fails is held in the person's name, and `claim` opens their account in this currency and pays them in one step.
- **No administrator, no upgrade.** Once created, nobody can change the code of a contract, us included.
- **One engine.** The page runs the same Rust code as the contract, compiled for the browser. It shows the answer before you send anything, and the contract has the last word.

![A forged result is refused](docs/images/forged.png)

The details: [format of a schedule](docs/FORMAT.md), [functions of the contract](docs/INTERFACE.md), [reasons to refuse a file](docs/REFUSALS.md), [costs and limits](docs/COSTS.md), [attacks](docs/ATTACKS.md).

## On the Stellar test network

<!-- deployment: written by npm run deploy -->
| | |
|---|---|
| A schedule that has already lived | [`CCKQBZQ6XMWKZ4QHLEVMVMWJDAAFA2PPLUFOT2JSX7LPLYTVSII37BJF`](https://stellar.expert/explorer/testnet/contract/CCKQBZQ6XMWKZ4QHLEVMVMWJDAAFA2PPLUFOT2JSX7LPLYTVSII37BJF) |
| DEMOUSD, the test asset | [`CCSFUT7O26IX36CXHBR6GUVK36KVA76UQFW7HTXKW6H3B2QORAW6GWRG`](https://stellar.expert/explorer/testnet/contract/CCSFUT7O26IX36CXHBR6GUVK36KVA76UQFW7HTXKW6H3B2QORAW6GWRG) |
| The faucet of this asset | [`CD3OJXULHSGDSI5WGZRHBB3TH4YEEJRLLV745C3FA2DZSEAUV3YAVFON`](https://stellar.expert/explorer/testnet/contract/CD3OJXULHSGDSI5WGZRHBB3TH4YEEJRLLV745C3FA2DZSEAUV3YAVFON) |
| Hash of the code, [`prebuilt/schedule.wasm`](prebuilt/schedule.wasm) | `c6582cc364fbcc2d4414aa97792863df8386b5fb916b55ed1ef83c39849058d4` |

Its story, one transaction at a time. The page shows it too, at `http://localhost:4102/#/CCKQBZQ6XMWKZ4QHLEVMVMWJDAAFA2PPLUFOT2JSX7LPLYTVSII37BJF`.

1. [Test accounts created](https://stellar.expert/explorer/testnet/tx/cdc1a242a384d1c93f0623f9d13f5c89b5cfe6c3c08d3021c7fd2a9f4bdc18ff)
2. [Contract created](https://stellar.expert/explorer/testnet/tx/ac302c2fbfd49a52daadb20e294cb7903def25fe2b726e6479d2feefcc2dc48d)
3. [First version proposed](https://stellar.expert/explorer/testnet/tx/10c206bee8c12a56adfd8319a925439c6f71aa83087b0569b213b6be5922939c)
4. [First version signed by the four others](https://stellar.expert/explorer/testnet/tx/057067eaaeb45fc25b23eb4575fd45821377865c7fc72da782e3920b62349fb4)
5. [18,400 DEMOUSD arrive](https://stellar.expert/explorer/testnet/tx/66ec36d9c4515682cf6163c3e56cd6cb917ce63e0a4c4dc7d055f4b57dc4a045)
6. [18,400 DEMOUSD shared](https://stellar.expert/explorer/testnet/tx/44a1c65a56ca942405f09ea3823914f5de1ad854f30f6a7ff8d4568780dfde4a)
7. [10,000 DEMOUSD arrive](https://stellar.expert/explorer/testnet/tx/0c988126dacfdf955c7cfa7e1e9d435a72311141d429e1e8511e4a307ef7c39b)
8. [10,000 DEMOUSD shared](https://stellar.expert/explorer/testnet/tx/a263a127a7d332dcd2f4ed97205658aae0e321d10088d6b7e16dddf10c227123)
9. [A forged result, refused](https://stellar.expert/explorer/testnet/tx/8ce0d1fbf06046a50a2445d89ebf5469f7f813c74d66daa3abf547a74e825deb)
10. [A higher share for the producer, not signed](https://stellar.expert/explorer/testnet/tx/25b00882f13e3711c441cde3f5301e09c45cedbae89e4d6fd5e2cd37eab26ba4)
<!-- /deployment -->

- **[Attacks](docs/ATTACKS.md)**: twenty attempts to cheat or to block the others, made for real, with each answer. `npm run attack` does it again.
- **Circle's test USDC**: a [contract](https://stellar.expert/explorer/testnet/contract/CDASZP3SUP2A3ZUUGURCZ6KCLQNN42E7I4Q34D4VJVLNFB7H5J3R3L2B) that [received 18.40 USDC](https://stellar.expert/explorer/testnet/tx/cfd39550f454edca59cff760c2a00bf1821ca84d88e769aa46c1d0abc685038c) and [shared them](https://stellar.expert/explorer/testnet/tx/12ed655eabb161ee84bf2e476e4d4561d11a9777f17579aacb0645eaf9f2d172). `npm run play:usdc` does it again.

The test network is erased from time to time. `npm run deploy` puts everything back in two minutes, with new addresses.

## What is simulated

- The film, the record, the people and the amounts are invented.
- The money of the demonstration, DEMOUSD, is our own test asset. It has no value, and a [small contract](contracts/faucet/src/lib.rs) gives it to anybody. Circle's test USDC works the same way.
- In the demonstration you play all five people. Their keys are created in your browser and stay there. To sign with your own wallet, use "Your own file". The list of wallets was tested, a signature with a real wallet extension was not.

## Limits

- The contract cannot know whether a number typed by hand is true.
- It cannot stop a buyer from paying somewhere else.
- Somebody who loses their key can no longer accept a change of their own line, nor collect money that is held for them. Everybody else is still paid.
- When somebody replaces another person halfway, their "due to date" also counts from the beginning. The sheet has to say so.
- Hidden rows, columns and sheets are refused, but a cell can still be painted white, or covered by a picture. Read the sheet in the page, which shows what the contract reads, before you sign.
- One transaction limits the size of a sheet: about 1,000 filled cells or 240 formulas, and 40 people. [The measures](docs/COSTS.md).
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
