# For agents, and people in a hurry

Live Schedule: a Soroban contract that opens a signed `.xlsx` file, computes its formulas again and pays each person. Start with [README.md](README.md).

## Run

```
npm start
```

Serves the built page on http://localhost:4102 (`PORT=4103 npm start` for another port). Needs Node 20 or later and nothing else: no `npm install`, no Rust. The page talks to the Stellar test network.

These need no installation either. They use the test network, with keys made on the spot:

| Command | What it does | Time |
|---|---|---|
| `npm run check -- FILE.xlsx` | Everything the contract would refuse in a file, and what to do about it. No network | 1 s |
| `npm run play` | The whole story in the terminal. Stops if one amount is wrong | 1 min 30 |
| `npm run play:usdc` | The same contract with Circle's test USDC | 40 s |
| `npm run attack` | 22 attempts to cheat or to block the others. Stops if one works. `-- --save` writes [docs/ATTACKS.md](docs/ATTACKS.md) | 3 min |
| `npm run deploy` | Puts everything on the test network from nothing, and writes the new addresses in `prebuilt/deployment.json` and the README | 2 min |
| `npm run extend` | Keeps what is deployed alive for about six more months | 30 s |

## Turn someone's spreadsheet into a schedule

Follow [skills/live-schedule/SKILL.md](skills/live-schedule/SKILL.md). Its command, `node skills/live-schedule/schedule.mjs`, is one file that needs nothing but Node.

## Test

```
cargo test --workspace      # contract, engine, money rules, faucet: 2 to 3 minutes the first time
cargo test -p engine-web --features old   # old workbooks, read and prepared
npm ci && npm run test:page # the library of the page, and the command of the skill
npx playwright install chromium webkit && npx playwright test   # the page, in real browsers, on the test network
```

The tests of the contract that matter most:

- `contracts/schedule/tests/money.rs`: incomes, held shares, people who leave, lines that break on purpose, and random stories of 40 events where the books must balance after each one.
- `contracts/schedule/tests/versions.rs`: who must sign, and what a proposal can and cannot do.
- `contracts/schedule/tests/files.rs`: what is written when a file is refused.
- `contracts/schedule/tests/costs.rs`: the compiled contract against the limits of the network, with the largest sheets and with damaged files.
- `crates/engine/tests/attacks.rs`: hostile files, each with the name of its refusal, and 16,000 random damages.
- `crates/engine-web/tests/old.rs`: an old sheet and the schedule made from it give the same amounts.
- `web/e2e/bring.spec.ts`: from an old sheet to the first payment, alone, then with three people on three devices.
- `crates/engine/tests/libreoffice.rs`: 40 random workbooks with 7,920 formulas, calculated by LibreOffice: the engine must find the same results.

GitHub runs all of them after each push, except those of the page in real browsers ([test.yml](.github/workflows/test.yml)).

## Build

Rust, in the version of [rust-toolchain.toml](rust-toolchain.toml), and [stellar-cli](https://developers.stellar.org/docs/tools/cli) 30.1. Then `npm ci && npm run build`. The results go to `prebuilt/`, which is committed so that nobody has to build. After a change in the contract, its code has a new hash: run `npm run deploy`.

## Where things are

```
contracts/schedule/   the contract: versions and signatures (lib.rs, review.rs), payments (money.rs), storage (store.rs)
contracts/faucet/     gives the test asset
crates/engine/        reads the .xlsx and computes, without any dependency: package/ (ZIP, XML), formula/, number.rs,
                      schedule.rs (the format), fingerprint.rs (who must sign), limits.rs (the budget)
crates/settlement/    the rules of money, without anything of Stellar
crates/engine-web/    the same engine for the browser: view, edit, explain. With the feature `old`, src/old/ reads any workbook
                      and prepares it: read.rs (whatever the contract refuses), graph.rs (what follows the money),
                      adopt.rs and write.rs (the new file), problems.rs (every refusal at once)
crates/lab/           larger comparisons, by hand: 3 million sums against the processor, folders of workbooks
web/src/lib/          the contract, the network and the engine in TypeScript, used by the page and by the scripts
web/src/page/         the page (Preact). Adopt.tsx: an old sheet. Person.tsx: the link of one person
web/e2e/              the page played by a robot
scripts/              what the commands above run
skills/live-schedule/ the guide for agents, and its command built from scripts/schedule.ts
templates/            the film, two templates, and files made to cheat
docs/                 format, functions, refusals, costs, attacks
prebuilt/             compiled contracts, engine, page and scripts, and what is deployed
```

## Rules of the code

- The contract is at 130,260 bytes of 131,072. Each new line has a price: check with `sh scripts/build-contract.sh`.
- A Wasm block is paid in full, even the branches that do not run. In the engine, one small function per case costs ten times less than a large `match` in a loop.
- Running out of instructions cannot be caught. Anything that grows with the file must be counted in `limits.rs`.
- A line of a schedule must never stop the others: `Plan::dues` always gives an answer.
- When Excel and LibreOffice disagree, refuse. Never choose.
- `prebuilt/old.wasm` reads more than the contract does. It never decides: `prebuilt/engine.wasm` says whether a file is accepted.
- Every refusal has a name, listed in `docs/REFUSALS.md`.
- No keys in the repository. Scripts and page make their own, and forget them.
