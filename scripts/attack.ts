// Every way to cheat that we thought of, tried for real on the test network. Each one must be
// stopped for the right reason, and at the end the money must be shared as if nothing happened.
//
// `npm run attack -- --save` writes the results in docs/ATTACKS.md.

import { writeFile } from 'node:fs/promises';
import { Address, Asset, nativeToScVal, Operation } from '@stellar/stellar-sdk';
import { ONE } from '../web/src/lib/amounts';
import { sha256 } from '../web/src/lib/bytes';
import { CHEATS, commit } from '../web/src/lib/cheats';
import type { Edit } from '../web/src/lib/engine';
import { EXPLORER, Network, newSigner, Rejected, type Signer } from '../web/src/lib/network';
import { reasonText } from '../web/src/lib/reasons';
import { errorName, explainCode, type Verdict } from '../web/src/lib/schedule';
import { createSession, FILM, filmPlot, openSession } from '../web/src/lib/session';
import { Token } from '../web/src/lib/token';
import * as terminal from './terminal';

const { bold, dim, dollars, expect, green, link, read, say, title } = terminal;
const loadCheat = (name: string) => read(`templates/cheats/${name}`);

interface Attempt {
  what: string;
  about: string;
  answer: string;
  /** Where to check it. Nothing when the network refused to run the call at all. */
  hash?: string;
}
const chapters: { name: string; attempts: Attempt[] }[] = [];

function chapter(name: string) {
  title(name);
  chapters.push({ name, attempts: [] });
}

function report(attempt: Attempt) {
  say(bold(attempt.what) + dim(`  ${attempt.about}`));
  say(green(attempt.answer));
  if (attempt.hash) link(attempt.hash);
  chapters.at(-1)!.attempts.push(attempt);
}

/** A call that must fail, with an error of the contract or of the network itself. */
async function blocked(what: string, about: string, wanted: string, call: () => Promise<unknown>) {
  const error = await call().then(
    () => new Error('it was accepted'),
    (reason) => reason,
  );
  if (!(error instanceof Rejected)) throw new Error(`${what}: ${error.message}`);
  const found = error.code ? errorName(error.code) : error.message;
  expect(`${what}, ${found}`, found.includes(wanted), true);
  const answer = error.code ? explainCode(error.code) : `The network itself refuses: \`${wanted}\`.`;
  report({ what, about, answer });
}

const network = new Network();
const engine = await terminal.loadEngine();
const deployment = await terminal.loadDeployment();

console.log(bold('\nAttacks on a schedule') + dim('  Stellar test network'));
const plot = filmPlot(await read('templates/film.xlsx'));
const saved = await createSession({ network, engine, deployment }, plot);
const { schedule, people, buyer, keeper, file } = openSession(network, saved);
const token = new Token(network, deployment.token.address);
const director = people[FILM.director];
const composer = people[FILM.composer];
await schedule.sign(
  people.filter((person) => person !== keeper),
  await sha256(file),
  keeper,
);

/** What each person has earned so far, in the order of the sheet. */
async function earned(): Promise<bigint[]> {
  const accounts = new Map((await schedule.status()).payees.map((payee) => [payee.address, payee]));
  return people.map(({ address }) => accounts.get(address)!.paid + accounts.get(address)!.held);
}

/** Has the money shared, checks what each person earns, and returns the transaction. */
async function share(what: string, wanted: number[]): Promise<string> {
  const before = await earned();
  const { hash } = await schedule.distribute(buyer);
  const gains = (await earned()).map((now, i) => dollars(now - before[i]));
  expect(what, gains, wanted);
  return hash;
}

async function income(amount: bigint, wanted: number[]): Promise<string> {
  await token.transfer(buyer, schedule.address, amount * ONE);
  return share(`${dollars(amount * ONE).toLocaleString('en-US')} arrive`, wanted);
}
await income(18_400n, [1840, 14400, 864, 864, 432]);
say(`A film, five people, a signed file, 18,400 already shared: ${schedule.address}`);

// The files.

const names = new Map((await schedule.status()).payees.map((payee) => [payee.address, payee.name]));

function describe(verdict: Verdict): string {
  if (verdict.kind === 'active') {
    return `Accepted as version ${verdict.version}, without any other signature.`;
  }
  if (verdict.kind === 'waiting') {
    const { review, signed } = verdict.proposal;
    const missing = review.must_sign.filter((address) => !signed.includes(address));
    const cells = review.changes.map(({ cell }) => cell).join(', ');
    return `Not applied. Changed: ${cells}. Waits for ${missing.map((who) => names.get(who)).join(' and ')}.`;
  }
  const { refusal } = verdict;
  const where = refusal.cell ? ` in ${refusal.cell}` : '';
  return `Refused, \`${refusal.reason}\`${where}. ${reasonText(refusal)}`;
}

async function propose(what: string, about: string, wanted: string, dishonest: Uint8Array | null) {
  if (!dishonest) throw new Error(`${what}: no file`);
  const { value, hash } = await schedule.propose(keeper, dishonest);
  expect(what, value.kind === 'refused' ? value.refusal.reason : value.kind, wanted);
  report({ what, about, answer: describe(value), hash });
}

/** What must happen to each ready-made trick of the page. */
const WANTED: Record<string, string> = {
  'Raise one share': 'waiting',
  'Forge a result': 'value_forged',
  'Set a trap for later': 'waiting',
  'Swap an address': 'waiting',
  'Hide a line': 'hidden_row',
  'Two sheets in one file': 'duplicate_part',
  'A result that moves': 'changes_by_itself',
  'Promise too much': 'pays_too_much',
  'A file that swells': 'file_too_large',
};

chapter('The producer proposes a dishonest file');
for (const cheat of CHEATS.filter(({ name }) => name in WANTED)) {
  await propose(cheat.name, cheat.about, WANTED[cheat.name], await commit(engine, cheat, file, loadCheat));
}
await propose(
  'Read another workbook',
  'The file comes with a link to a second one, which nobody signed.',
  'linked_workbook',
  await loadCheat('another-workbook.xlsx'),
);

// The calls.

const named = (name: string) => CHEATS.find((cheat) => cheat.name === name)!;
const greedy = (await commit(engine, named('Raise one share'), file, loadCheat))!;
const greedyHash = await sha256(greedy);
await schedule.propose(keeper, greedy);
const stranger = newSigner();
await network.fund(stranger.address);

/** Someone who says they are another person, with their own key. */
const impostor = (as: Signer, really: Signer): Signer => ({
  address: as.address,
  signTransaction: really.signTransaction,
  signAuthEntry: really.signAuthEntry,
});

chapter('Somebody calls the contract the wrong way');
await blocked('A stranger proposes a file', 'They are not in the schedule.', 'NotAParty', () =>
  schedule.propose(stranger, greedy),
);
await blocked(
  'The producer signs for the director',
  'The raise to 45% needs the director. The producer signs with their own key.',
  'Error(Auth, InvalidAction)',
  () => schedule.sign([impostor(director, keeper)], greedyHash, keeper),
);
await blocked("A stranger claims the composer's money", '432 are held for the composer.', 'txBadAuth', () =>
  schedule.claim(impostor(composer, stranger)),
);
await blocked(
  "The director withdraws the producer's proposal",
  'Only its author can.',
  'NotTheProposer',
  () => schedule.cancel(director, greedyHash),
);
await blocked(
  'The producer makes the contract start again',
  'With themselves as the owner of everything.',
  'Error(Context, InvalidAction)',
  () =>
    network.invoke(
      Operation.invokeContractFunction({
        contract: schedule.address,
        function: '__constructor',
        args: [
          Address.fromString(keeper.address).toScVal(),
          Address.fromString(deployment.token.address).toScVal(),
          nativeToScVal('Mine'),
        ],
      }),
      keeper,
    ),
);

chapter('Somebody tries to be paid twice, or to block the others');
const again = await schedule.distribute(buyer);
expect('shared again', again.value.length, 0);
report({
  what: 'Share the same money twice',
  about: '`distribute` is called again, without a new income.',
  answer: 'Nobody receives anything.',
  hash: again.hash,
});
const claimed = await schedule.claim(composer);
expect('claimed', dollars(claimed.value), 432);
await blocked('The composer claims twice', 'They have just received their 432.', 'NothingHeld', () =>
  schedule.claim(composer),
);

const theirs = engine.edit(file, [{ sheet: 0, row: 14, column: 3, text: '=ROUND(B20*0.3,2)' }])!;
const theirsHash = await sha256(theirs);
await schedule.propose(director, theirs);
const typo = named('Fix a typo');
const corrected = (await commit(engine, typo, file, loadCheat))!;
await propose(typo.name, typo.about, 'active', corrected);
expect('files still waiting', (await schedule.status()).waiting.length, 2);

/** Only the calculation of the composer changes, so nobody else has a say. */
async function composerWrites(due: string, others: Edit[] = []) {
  const changed = engine.edit(corrected, [...others, { sheet: 0, row: 16, column: 3, text: due }])!;
  const { value } = await schedule.propose(composer, changed);
  expect('the line of the composer changed', value.kind, 'active');
}

// Squares, because the contract tries round amounts, those written in the sheet and their double.
await composerWrites('=IF(AND(B4>168*168,B4<169*169),"nothing",B20-C14-C15)');
await blocked(
  'Bring back an old proposal',
  'The director made it before the composer changed their own line.',
  'NoSuchProposal',
  () => schedule.sign([keeper], theirsHash, keeper),
);
const asset = new Asset(deployment.token.code, deployment.token.issuer);
await token.transfer(director, buyer.address, 864n * ONE);
await network.send([Operation.changeTrust({ asset, limit: '0' })], director);
const second = await income(10_000n, [1000, 0, 3600, 3600, 0]);
const status = await schedule.status();
const held = status.payees.find(({ address }) => address === director.address)!.held;
expect('held for the director', dollars(held), 3600);
expect('paid', dollars(status.paid), 28_400 - 3600 - 1800);
report({
  what: 'Close an account just before a payday',
  about: 'The director refuses the currency, so that the transfer to them fails and stops the others.',
  answer: 'The others are paid. The 3,600 of the director are held in their name.',
  hash: second,
});
report({
  what: 'Break the sheet for everyone',
  about:
    'The composer rewrites their own line, which needs no other signature. It gives a text between 28,224 and 28,561, where the contract had tried no amount.',
  answer: 'The same payday: the composer gets nothing until they correct their line. The others are paid.',
  hash: second,
});

const numbers = Array.from({ length: 300 }, (_, i) => ({ sheet: 0, row: 30 + i, column: 6, text: `${i}` }));
const endless = '+MEDIAN(IF(AND(B4>190*190,B4<200*200),F30:F329,0))*0'.repeat(12);
await composerWrites(`=B20-C14-C15${endless}`, numbers);
report({
  what: 'A calculation that takes too long',
  about:
    'The same, with a line so long to calculate between 36,100 and 40,000 that nobody else would get a turn.',
  answer: 'The contract gives up on this line. The others are paid.',
  hash: await income(10_000n, [1000, 0, 3600, 3600, 0]),
});
await composerWrites('=B20-C14-C15');
await share('the composer, once their line is correct', [0, 0, 0, 0, 3600]);

title('After all this');
expect('earned since the beginning', (await earned()).map(dollars), [3840, 14400, 8064, 8064, 4032]);
const total =
  'Once the composer has corrected their line, each person has earned exactly what the first signed file gives for 38,400.';
say(green(total));
say(dim(`${EXPLORER}/contract/${schedule.address}`));

if (process.argv.includes('--save')) {
  const table = ({ name, attempts }: (typeof chapters)[number]) => [
    `## ${name}`,
    '',
    '| Attempt | What it is | Answer | |',
    '|---|---|---|---|',
    ...attempts.map(({ what, about, answer, hash }) => {
      const proof = hash ? `[transaction](${EXPLORER}/tx/${hash})` : 'not run';
      return `| **${what}** | ${about} | ${answer} | ${proof} |`;
    }),
    '',
  ];
  const text = [
    '# Attacks',
    '',
    'Written by `npm run attack -- --save`, which tries all this on the test network and stops if one of them works.',
    '',
    `The contract: [\`${schedule.address}\`](${EXPLORER}/contract/${schedule.address}). A film, five people, a signed file, 18,400 already shared.`,
    '',
    'A refused file is written on the ledger with its reason, so there is a transaction to open. "Not run" means that the network turned the call down before any ledger, so there is nothing to open.',
    '',
    ...chapters.flatMap(table),
    `In the last three attempts, 20,000 more arrive. ${total}`,
    '',
    'A raise, a trap or another address is not forbidden: it waits, and the signed version keeps paying until the people concerned accept. The change of a note concerns nobody, so it needs no signature.',
    '',
    'Files damaged at random and real workbooks found on the internet are tried in the tests: see [AGENTS.md](../AGENTS.md).',
    '',
  ];
  await writeFile(new URL('docs/ATTACKS.md', terminal.root), text.join('\n'));
  say('Written in docs/ATTACKS.md');
}
