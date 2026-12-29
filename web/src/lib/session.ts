// A schedule of one's own on the test network: an account for each person, a contract, and
// somebody with money to share.
//
// The keys are made here, hold nothing of value and never leave this machine.

import { contract, Keypair, Operation } from '@stellar/stellar-sdk';
import { fromBase64, fromHex, toBase64 } from './bytes';
import { locate } from './cells';
import type { Deployment } from './deployment';
import type { Engine } from './engine';
import { PASSPHRASE, type Network, type Signer } from './network';
import { Schedule } from './schedule';
import { demonstration, type Currency } from './token';

/** What a session is made from. Lines are counted from 0 in the table of the file. */
export interface Plot {
  title: string;
  file: Uint8Array;
  /** Who keeps the spreadsheet, and can propose a new one. */
  keeper: number;
  /** Who has no account in this currency yet, as often happens. Their share must wait. */
  notReady?: number;
}

/** The people of templates/film.xlsx, in the order of its table. */
export const FILM = { distributor: 0, investors: 1, producer: 2, director: 3, composer: 4 };

export const filmPlot = (file: Uint8Array): Plot => ({
  title: 'The Long Shore',
  file,
  keeper: FILM.producer,
  notReady: FILM.composer,
});

export interface Transaction {
  what: string;
  hash: string;
}

export interface Session {
  title: string;
  /** Who pays the income into the contract. */
  buyer: Signer;
  /** One for each line of the table. A person with two lines is there twice. */
  people: Signer[];
  keeper: Signer;
  notReady?: Signer;
  schedule: Schedule;
  /** The file of the plot, with the addresses of this session. */
  file: Uint8Array;
  transactions: Transaction[];
}

/** A session as text, to come back to it later. */
export interface SavedSession {
  title: string;
  buyer: string;
  people: string[];
  keeper: number;
  notReady?: number;
  schedule: string;
  file: string;
  transactions: Transaction[];
}

export type Step = 'accounts' | 'contract' | 'file';

/** A transaction holds 20 signatures at most. */
const ACCOUNTS_AT_ONCE = 15;

const signer = (secret: string): Signer => new contract.KeypairSigner(Keypair.fromSecret(secret), PASSPHRASE);

/** Puts other addresses in the table of a schedule, one per line. `null` if the file is refused. */
export function withAddresses(engine: Engine, file: Uint8Array, addresses: string[]): Uint8Array | null {
  const { grid, schedule } = engine.read(file);
  if (!grid || !schedule) return null;
  const edits = schedule.payees.map(({ addressAt }, i) => ({
    ...locate(grid, addressAt)!,
    text: addresses[i],
  }));
  return engine.edit(file, edits);
}

/** Creates everything and proposes the first version. It then waits for the other signatures. */
export async function createSession(
  world: { network: Network; engine: Engine; deployment: Deployment; currency?: Currency },
  plot: Plot,
  report: (step: Step) => void = () => {},
): Promise<SavedSession> {
  const { network, engine, deployment, currency = demonstration(deployment) } = world;
  const lines = engine.read(plot.file).schedule?.payees;
  if (!lines) throw new Error('This file is not a schedule.');
  // The same address on two lines is the same person.
  const secrets = new Map(lines.map(({ address }) => [address, Keypair.random().secret()]));
  const people = lines.map(({ address }) => secrets.get(address)!);
  const buyerSecret = Keypair.random().secret();
  const keeper = signer(people[plot.keeper]);
  const buyer = signer(buyerSecret);
  const notReady = plot.notReady === undefined ? undefined : signer(people[plot.notReady]);
  const others = [buyer, ...[...secrets.values()].map(signer)].filter(
    ({ address }) => address !== keeper.address,
  );
  const file = withAddresses(
    engine,
    plot.file,
    people.map((secret) => signer(secret).address),
  );
  if (!file) throw new Error('This file cannot be edited here.');
  const { refused } = engine.read(file);
  if (refused) throw new Error(`This file cannot be used here: ${refused.reason}.`);
  const transactions: Transaction[] = [];

  report('accounts');
  await network.fund(keeper.address);
  const openTo = ({ address }: Signer) => Operation.changeTrust({ asset: currency.asset, source: address });
  for (let at = 0; at < others.length; at += ACCOUNTS_AT_ONCE) {
    const group = others.slice(at, at + ACCOUNTS_AT_ONCE);
    const ready = group.filter(({ address }) => address !== notReady?.address);
    const operations = [
      ...group.map(({ address }) => Operation.createAccount({ destination: address, startingBalance: '50' })),
      ...ready.map(openTo),
      ...(at === 0 ? [openTo(keeper)] : []),
    ];
    const { hash } = await network.send(operations, keeper, ready);
    transactions.push({ what: 'Test accounts created', hash });
  }

  report('contract');
  const [deployed] = await Promise.all([
    Schedule.deploy(network, keeper, {
      codeHash: fromHex(deployment.codeHash),
      owner: keeper.address,
      token: currency.address,
      title: plot.title,
    }),
    currency.fill(network, buyer),
  ]);
  transactions.push({ what: 'Contract created', hash: deployed.hash });

  report('file');
  const proposed = await deployed.value.propose(keeper, file);
  if (proposed.value.kind === 'refused') {
    throw new Error(`The contract refuses this file: ${proposed.value.refusal.reason}.`);
  }
  transactions.push({ what: 'First version proposed', hash: proposed.hash });

  return {
    title: plot.title,
    buyer: buyerSecret,
    people,
    keeper: plot.keeper,
    notReady: plot.notReady,
    schedule: deployed.value.address,
    file: toBase64(file),
    transactions,
  };
}

export function openSession(network: Network, saved: SavedSession): Session {
  const people = saved.people.map(signer);
  return {
    title: saved.title,
    buyer: signer(saved.buyer),
    people,
    keeper: people[saved.keeper],
    notReady: saved.notReady === undefined ? undefined : people[saved.notReady],
    schedule: new Schedule(network, saved.schedule),
    file: fromBase64(saved.file),
    transactions: saved.transactions,
  };
}
