// A film of one's own on the test network: six accounts, a contract, and money to share.
//
// The keys are made here, hold nothing of value and never leave this machine.

import { Asset, contract, Keypair, Operation } from '@stellar/stellar-sdk';
import { fromHex } from './bytes';
import { locate } from './cells';
import type { Deployment } from './deployment';
import type { Engine } from './engine';
import { PASSPHRASE, type Network, type Signer } from './network';
import { ONE } from './amounts';
import { Schedule } from './schedule';
import { drip } from './token';

/** The people of templates/film.xlsx, in the order of its table. */
export const ROLES = ['distributor', 'investors', 'producer', 'director', 'composer'] as const;
export type Role = (typeof ROLES)[number];

/** Who keeps the spreadsheet, and can propose a new one. */
export const KEEPER: Role = 'producer';
/** Has no account in this currency yet, as often happens. Their share must wait for them. */
export const NOT_READY: Role = 'composer';

/** What the buyer of the film has to spend. */
const POCKET = 200_000n * ONE;

export type Step = 'accounts' | 'contract' | 'file';

export interface Session {
  title: string;
  /** Who buys the film and pays its income into the contract. */
  buyer: Signer;
  people: Record<Role, Signer>;
  schedule: Schedule;
  /** The film schedule, with the addresses of this session. */
  file: Uint8Array;
  transactions: { what: string; hash: string }[];
}

interface Saved {
  title: string;
  buyer: string;
  people: string[];
  schedule: string;
  transactions: Session['transactions'];
}

const signer = (key: Keypair): Signer => new contract.KeypairSigner(key, PASSPHRASE);

/** Puts other addresses in the table of a schedule, one per line. */
export function withAddresses(engine: Engine, file: Uint8Array, addresses: string[]): Uint8Array {
  const { grid, schedule } = engine.read(file);
  if (!grid || !schedule) throw new Error('This file is not a schedule.');
  const edits = schedule.payees.map(({ addressAt }, i) => ({
    ...locate(grid, addressAt)!,
    text: addresses[i],
  }));
  return engine.edit(file, edits)!;
}

/**
 * Creates everything and proposes the first version. It then waits for the other signatures.
 * `keep` receives what is needed to come back to this session later.
 */
export async function createSession(
  world: { network: Network; engine: Engine; deployment: Deployment; template: Uint8Array },
  title: string,
  report: (step: Step) => void = () => {},
): Promise<{ session: Session; saved: Saved }> {
  const { network, engine, deployment, template } = world;
  const keys = ROLES.map(() => Keypair.random());
  const buyerKey = Keypair.random();
  const people = Object.fromEntries(ROLES.map((role, i) => [role, signer(keys[i])])) as Record<Role, Signer>;
  const buyer = signer(buyerKey);
  const keeper = people[KEEPER];
  const others = [buyer, ...ROLES.filter((role) => role !== KEEPER).map((role) => people[role])];
  const transactions: Session['transactions'] = [];

  report('accounts');
  await network.fund(keeper.address);
  const asset = new Asset(deployment.token.code, deployment.token.issuer);
  const create = others.map(({ address }) =>
    Operation.createAccount({ destination: address, startingBalance: '50' }),
  );
  const ready = [keeper, ...others].filter((person) => person !== people[NOT_READY]);
  const open = ready.map(({ address }) => Operation.changeTrust({ asset, source: address }));
  const accounts = await network.send([...create, ...open], keeper, ready.slice(1));
  transactions.push({ what: 'Accounts created', hash: accounts.hash });

  report('contract');
  const [deployed] = await Promise.all([
    Schedule.deploy(network, keeper, {
      codeHash: fromHex(deployment.codeHash),
      owner: keeper.address,
      token: deployment.token.address,
      title,
    }),
    drip(network, deployment.faucet, buyer, POCKET),
  ]);
  const schedule = deployed.value;
  transactions.push({ what: 'Contract created', hash: deployed.hash });

  report('file');
  const file = withAddresses(
    engine,
    template,
    ROLES.map((role) => people[role].address),
  );
  const proposed = await schedule.propose(keeper, file);
  transactions.push({ what: 'First version proposed by the producer', hash: proposed.hash });

  const saved = {
    title,
    buyer: buyerKey.secret(),
    people: keys.map((key) => key.secret()),
    schedule: schedule.address,
    transactions,
  };
  return { session: { title, buyer, people, schedule, file, transactions }, saved };
}

/** Comes back to a session kept with {@link createSession}. */
export function restoreSession(
  world: { network: Network; engine: Engine; template: Uint8Array },
  saved: Saved,
): Session {
  const people = Object.fromEntries(
    ROLES.map((role, i) => [role, signer(Keypair.fromSecret(saved.people[i]))]),
  ) as Record<Role, Signer>;
  return {
    title: saved.title,
    buyer: signer(Keypair.fromSecret(saved.buyer)),
    people,
    schedule: new Schedule(world.network, saved.schedule),
    file: withAddresses(
      world.engine,
      world.template,
      ROLES.map((role) => people[role].address),
    ),
    transactions: saved.transactions,
  };
}
