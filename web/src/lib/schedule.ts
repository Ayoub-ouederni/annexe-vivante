// The schedule contract, as described in docs/INTERFACE.md.

import { Address, contract, Operation, type rpc, xdr } from '@stellar/stellar-sdk';
import { join, sha256, toHex } from './bytes';
import type { Change, Refusal, Share } from './engine';
import { Rejected, type Network, type Receipt, type Signer } from './network';
import entries from './schedule.spec.json';

const spec = new contract.Spec(entries as string[]);

/** Above, a file travels in several transactions. */
const DIRECT_BYTES = 50_000;
const PART_BYTES = 60_000;

export interface Payee {
  name: string;
  address: string;
  due: bigint;
  paid: bigint;
  held: bigint;
}

export interface Status {
  title: string;
  owner: string;
  token: string;
  /** 0 until a first version has all its signatures. */
  version: number;
  received: bigint;
  paid: bigint;
  held: bigint;
  available: bigint;
  payees: Payee[];
  /** The number of an error, when a line of the active version breaks for the money received. */
  problem: number | null;
  /** The files waiting for signatures. */
  waiting: Uint8Array[];
}

export interface Review {
  file_hash: Uint8Array;
  file_size: number;
  file_parts: Uint8Array[];
  formulas: number;
  changes: Change[];
  change_count: number;
  must_sign: string[];
}

export interface Proposal {
  proposer: string;
  /** The active version when it was proposed. */
  replaces: number;
  expires_at: bigint;
  review: Review;
  signed: string[];
}

export interface Version {
  proposer: string;
  active_since: bigint;
  review: Review;
  signed: string[];
}

export type Verdict =
  | { kind: 'refused'; refusal: Refusal }
  | { kind: 'waiting'; proposal: Proposal }
  | { kind: 'active'; version: number };

export interface Payment {
  address: string;
  amount: bigint;
  /** `false`: the transfer failed, and the amount is held in the person's name. */
  delivered: boolean;
}

/** An answer of the contract, and the transaction where anyone can check it. */
export interface Written<T> {
  value: T;
  hash: string;
}

const mistake = (code: number) => spec.errorCases().find((one) => one.value === code);

/** The name of an error in contracts/schedule/src/types.rs. */
export const errorName = (code: number) => `${mistake(code)?.name ?? `Error ${code}`}`;

/** What the contract says when it is called the wrong way, in plain words. */
export function explainCode(code: number): string {
  const words = errorName(code).replace(/\B[A-Z]/g, (letter) => ` ${letter.toLowerCase()}`);
  return `${mistake(code)?.doc ?? ''}`.replace(/\s+/g, ' ').trim() || words;
}

/** Something the contract wrote on the ledger for everyone to see. */
export type Said =
  | { name: 'refused'; by: string; refusal: Refusal }
  | { name: 'proposed'; by: string }
  | { name: 'signed'; by: string }
  | { name: 'cancelled'; by: string }
  | { name: 'activated'; version: number }
  | { name: 'held'; to: string; amount: bigint }
  | { name: 'claimed'; to: string; amount: bigint };

export function readEvent({ topic, value }: rpc.Api.EventResponse): Said | undefined {
  const event = spec.parseEvent(topic, value);
  return event && ({ name: event.name.toLowerCase(), ...event.data } as Said);
}

function toVerdict(raw: { tag: string; values: unknown[] }): Verdict {
  const [value] = raw.values;
  if (raw.tag === 'Refused') return { kind: 'refused', refusal: value as Refusal };
  if (raw.tag === 'Waiting') return { kind: 'waiting', proposal: value as Proposal };
  return { kind: 'active', version: value as number };
}

export class Schedule {
  constructor(
    private readonly network: Network,
    /** The address of the contract, where the money arrives. */
    readonly address: string,
  ) {}

  /** Creates a contract. Its code is on the network already: only its address is new. */
  static async deploy(
    network: Network,
    by: Signer,
    options: { codeHash: Uint8Array; owner: string; token: string; title: string },
  ): Promise<Written<Schedule>> {
    const { owner, token, title } = options;
    const call = Operation.createCustomContract({
      address: Address.fromString(by.address),
      wasmHash: options.codeHash,
      constructorArgs: spec.funcArgsToScVals('__constructor', { owner, token, title }),
      salt: crypto.getRandomValues(new Uint8Array(32)),
    });
    const { hash, value } = await network.invoke(call, by);
    return { hash, value: new Schedule(network, Address.fromScVal(value!).toString()) };
  }

  status(): Promise<Status> {
    return this.read('status', {});
  }

  /** The verdict on a file, without keeping anything. */
  async check(file: Uint8Array): Promise<Verdict> {
    return toVerdict(await this.read('check', { file }));
  }

  /** What a waiting version, or the active one, gives to each person for some total. */
  preview(fileHash: Uint8Array | null, total: bigint): Promise<Share[]> {
    return this.read('preview', { file_hash: fileHash ?? undefined, total });
  }

  proposal(fileHash: Uint8Array): Promise<Proposal> {
    return this.read('proposal', { file_hash: fileHash });
  }

  version(number: number): Promise<Version> {
    return this.read('version', { number });
  }

  /** The exact signed file, put together from the contract and checked against its hash. */
  async file(review: Review): Promise<Uint8Array> {
    const parts = await Promise.all(review.file_parts.map((hash) => this.read<Uint8Array>('part', { hash })));
    const file = join(parts);
    if (toHex(await sha256(file)) !== toHex(review.file_hash)) {
      throw new Rejected('The file received is not the one that was signed.');
    }
    return file;
  }

  /** Proposes a file as the next version. A file that breaks a rule gets a named refusal. */
  async propose(
    from: Signer,
    file: Uint8Array,
    progress?: (sent: number) => void,
  ): Promise<Written<Verdict>> {
    if (file.length <= DIRECT_BYTES) {
      const written = await this.write('propose', { from: from.address, file }, from);
      return { ...written, value: toVerdict(written.value as never) };
    }
    const parts: Uint8Array[] = [];
    for (let at = 0; at < file.length; at += PART_BYTES) {
      const part = file.slice(at, at + PART_BYTES);
      parts.push((await this.write<Uint8Array>('put_part', { part }, from)).value);
      progress?.(Math.min(1, (at + PART_BYTES) / file.length));
    }
    const call = { from: from.address, file_hash: await sha256(file), parts };
    const written = await this.write('propose_parts', call, from);
    return { ...written, value: toVerdict(written.value as never) };
  }

  /** Signs a waiting version for one or several people, in one transaction. */
  async sign(people: Signer[], fileHash: Uint8Array, payer = people[0]): Promise<Written<Verdict>> {
    const call = { people: people.map((person) => person.address), file_hash: fileHash };
    const written = await this.write('sign', call, payer, people);
    return { ...written, value: toVerdict(written.value as never) };
  }

  cancel(from: Signer, fileHash: Uint8Array): Promise<Written<void>> {
    return this.write('cancel', { from: from.address, file_hash: fileHash }, from);
  }

  /** Pays everyone. Anybody can ask for it. */
  distribute(by: Signer): Promise<Written<Payment[]>> {
    return this.write('distribute', {}, by);
  }

  /** Collects held money. Opens the account of the person to this currency if needed. */
  claim(person: Signer): Promise<Written<bigint>> {
    return this.write('claim', { person: person.address }, person);
  }

  extend(by: Signer): Promise<Written<void>> {
    return this.write('extend', {}, by);
  }

  private call(method: string, values: object): xdr.Operation {
    const args = spec.funcArgsToScVals(method, values);
    return Operation.invokeContractFunction({ contract: this.address, function: method, args });
  }

  private async read<T>(method: string, values: object): Promise<T> {
    return unwrap<T>(method, await this.network.read(this.call(method, values)));
  }

  private async write<T>(
    method: string,
    values: object,
    by: Signer,
    others: Signer[] = [],
  ): Promise<Written<T>> {
    const receipt: Receipt = await this.network.invoke(this.call(method, values), by, others);
    return { hash: receipt.hash, value: unwrap<T>(method, receipt.value!) };
  }
}

/** The answer of a function that can fail is wrapped once more by the library. */
function unwrap<T>(method: string, value: xdr.ScVal): T {
  const native = spec.funcResToNative(method, value);
  return (native instanceof contract.Ok ? native.unwrap() : native) as T;
}
