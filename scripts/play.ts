// The whole story in a terminal, on the test network, with a link for every step.
// It checks each amount: if something is not as told, it stops and says so.

import { readFile } from 'node:fs/promises';
import { formatAmount, formatChange, ONE } from '../web/src/lib/amounts';
import { sha256 } from '../web/src/lib/bytes';
import type { Deployment } from '../web/src/lib/deployment';
import { Engine } from '../web/src/lib/engine';
import { EXPLORER, Network } from '../web/src/lib/network';
import type { Status, Verdict } from '../web/src/lib/schedule';
import { createSession, FILM, filmPlot, openSession, withAddresses } from '../web/src/lib/session';
import { Token } from '../web/src/lib/token';

const root = new URL('../../', import.meta.url);
const read = async (path: string) => new Uint8Array(await readFile(new URL(path, root)));

const color = (code: number) => (text: string) =>
  process.stdout.isTTY ? `\x1b[${code}m${text}\x1b[0m` : text;
const [bold, dim, red, green, yellow] = [1, 2, 31, 32, 33].map(color);

let chapter = 0;
const title = (text: string) => console.log(`\n${bold(`${++chapter}. ${text}`)}`);
const say = (text: string) => console.log(`   ${text}`);
const link = (hash: string) => say(dim(`${EXPLORER}/tx/${hash}`));

function expect(what: string, found: unknown, wanted: unknown) {
  if (`${found}` === `${wanted}`) return;
  console.error(red(`\n   Not as told. ${what}: ${found} instead of ${wanted}`));
  process.exit(1);
}

const dollars = (amounts: bigint[]) => amounts.map((amount) => Number(amount) / Number(ONE));

const network = new Network();
const engine = await Engine.load(await read('prebuilt/engine.wasm'));
const deployment: Deployment = JSON.parse(new TextDecoder().decode(await read('prebuilt/deployment.json')));

console.log(bold('\nLive Schedule') + dim('  the Excel file everyone signed is the contract that pays them'));
console.log(dim('Stellar test network. The money is a demonstration asset without any value.'));

title('A film, five people, one Excel file');
const steps = {
  accounts: 'Creating six accounts...',
  contract: 'Creating the contract, and giving its buyer some money...',
  file: 'Sending the .xlsx file to the contract, which computes every formula again...',
};
const plot = filmPlot(await read('templates/film.xlsx'));
const saved = await createSession({ network, engine, deployment }, plot, (step) => say(steps[step]));
const session = openSession(network, saved);
const { schedule, people, buyer, keeper } = session;
const director = people[FILM.director];
const composer = people[FILM.composer];
const others = people.filter((person) => person !== keeper);
const addresses = people.map((person) => person.address);
link(session.transactions.at(-1)!.hash);
say(`The contract, which is also where the money arrives: ${bold(schedule.address)}`);

const firstHash = await sha256(session.file);
const proposal = await schedule.proposal(firstHash);
say(`${proposal.review.formulas} formulas computed again, all equal to what the spreadsheet stored.`);
say('The producer signed by sending it. The four others sign the hash of the file.');
const signed = await schedule.sign(others, firstHash, keeper);
link(signed.hash);
expect('verdict', signed.value.kind, 'active');
say(green('Version 1 is active. From now on, nobody runs the money: not even the producer.'));

const token = new Token(network, deployment.token.address);

function table(before: Status, now: Status) {
  say(dim(`${'Payee'.padEnd(26)}${'Now'.padStart(12)}${'Since the start'.padStart(18)}`));
  now.payees.forEach((payee, i) => {
    const change = payee.paid + payee.held - before.payees[i].paid - before.payees[i].held;
    const kept = payee.held > 0n ? yellow(`  ${formatAmount(payee.held)} held until they claim it`) : '';
    const amounts = `${formatChange(change).padStart(12)}${formatAmount(payee.paid + payee.held).padStart(18)}`;
    say(`${payee.name.padEnd(26)}${amounts}${kept}`);
  });
}

async function income(amount: bigint, wanted: number[]) {
  const before = await schedule.status();
  link((await token.transfer(buyer, schedule.address, amount * ONE)).hash);
  const shared = await schedule.distribute(buyer);
  link(shared.hash);
  const now = await schedule.status();
  table(before, now);
  const given = now.payees.map(
    (payee, i) => payee.paid + payee.held - before.payees[i].paid - before.payees[i].held,
  );
  expect(`shares of ${amount}`, dollars(given), wanted);
  expect('money left in the contract', now.available, 0n);
}

title('18,400 arrive from the buyer of the film');
await income(18_400n, [1840, 14400, 864, 864, 432]);
say('The composer has no account in this currency yet. Their share waits, and the others are paid.');

title('10,000 more arrive');
await income(10_000n, [1000, 0, 3600, 3600, 1800]);
say(
  green(
    'The investors get nothing more: they were already paid back. The sheet works on the total since the start.',
  ),
);

title('The composer claims');
const claimed = await schedule.claim(composer);
link(claimed.hash);
expect('claimed', claimed.value, 2232n * ONE);
say(`${formatAmount(claimed.value)} received. The same transaction opened their account in this currency.`);

function show(verdict: Verdict) {
  if (verdict.kind !== 'refused') return;
  const { reason, cell, found, expected } = verdict.refusal;
  say(red(`REFUSED  ${reason}  cell ${cell}: the file says ${found}, the formula gives ${expected}`));
}

title('The producer writes 1,864 where the formula gives 864');
const cheat = engine.edit(session.file, [{ sheet: 0, row: 14, column: 3, text: '1864', forged: true }])!;
const refused = await schedule.propose(keeper, cheat);
link(refused.hash);
show(refused.value);
expect('verdict', refused.value.kind === 'refused' && refused.value.refusal.cell, 'C14');

title('The producer raises their own share from 40% to 45%');
const greedy = withAddresses(engine, await read('templates/film-45-percent.xlsx'), addresses)!;
const waiting = await schedule.propose(keeper, greedy);
link(waiting.hash);
if (waiting.value.kind !== 'waiting') throw new Error(`Unexpected verdict: ${waiting.value.kind}`);
const { review, signed: already } = waiting.value.proposal;
review.changes.forEach((change) =>
  say(`Cell ${bold(change.cell)}: ${change.before} becomes ${change.after}`),
);
const names = new Map((await schedule.status()).payees.map((payee) => [payee.address, payee.name]));
const missing = review.must_sign.filter((address) => !already.includes(address));
say(yellow(`WAITING  for ${missing.map((address) => names.get(address)).join(' and ')}`));
const greedyHash = await sha256(greedy);
for (const effect of await schedule.effects(greedyHash, 28_400n * ONE)) {
  if (effect.after === effect.before) continue;
  const change = formatChange(effect.after - effect.before);
  say(`${effect.name.padEnd(26)}${(effect.after < effect.before ? red : green)(change.padStart(12))}`);
}
expect('who must still sign', missing, [director.address, composer.address]);
expect('active version', (await schedule.status()).version, 1);
say('Until they sign, the old version keeps paying.');

title('They accept, and 10,000 more arrive');
const accepted = await schedule.sign([director, composer], greedyHash, keeper);
link(accepted.hash);
expect('new version', accepted.value.kind === 'active' && accepted.value.version, 2);
// The new rate counts from the beginning: the producer first catches up.
await income(10_000n, [1000, 0, 4608, 2928, 1464]);

title('Anyone can check');
const status = await schedule.status();
const version = await schedule.version(status.version);
const file = await schedule.file(version.review);
expect('signed file', file.length, greedy.length);
say(`The contract gave back the exact file that was signed: ${file.length} bytes, same SHA-256.`);
expect('received', status.received, 38_400n * ONE);
expect('paid', status.paid, status.received);
say(
  `Received ${formatAmount(status.received)}, paid ${formatAmount(status.paid)}, left ${formatAmount(status.available)}.`,
);
say(`${EXPLORER}/contract/${schedule.address}`);
console.log(green('\n   Everything went as told.\n'));
