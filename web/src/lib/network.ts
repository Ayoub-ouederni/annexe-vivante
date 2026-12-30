// Reading and writing on the Stellar test network.

import {
  Account,
  Address,
  authorizeEntry,
  BASE_FEE,
  contract,
  Keypair,
  Networks,
  Operation,
  rpc,
  SorobanDataBuilder,
  TransactionBuilder,
  xdr,
  type Transaction,
} from '@stellar/stellar-sdk';
import { fromBase64, toHex } from './bytes';

export type Signer = contract.Signer;
type HostFunctionCall = { func: xdr.HostFunction; auth?: xdr.SorobanAuthorizationEntry[] };

export const PASSPHRASE = Networks.TESTNET;
export const EXPLORER = 'https://stellar.expert/explorer/testnet';
export const RPC = 'https://soroban-testnet.stellar.org';
/** The second one must accept questions from a web page, which not all of them do. */
const SERVERS = [RPC, 'https://rpc.ankr.com/stellar_testnet_soroban'];
const FRIENDBOT = 'https://friendbot.stellar.org';

/** In milliseconds: a server that says nothing for longer is left for the other one. */
const PATIENCE = 15_000;

/** Above the smallest fee, so that a busy test network does not leave us out. */
const FEE = `${Number(BASE_FEE) * 100}`;
/** How long a signature on a call stays valid: about an hour. */
const SIGNATURE_LEDGERS = 720;
/** In ledgers: the longest life of an entry, about six months. It must be even. */
const LONGEST_LIFE = 3_110_398;
/** Signatures cost a little more than the simulation says. */
const LEEWAY = { cpuInstructions: 1_000_000 };
/** Anybody can ask a question: this account does not exist. */
const NOBODY = 'GAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAWHF';

/** Somebody new, whose key lives only in memory. */
export const newSigner = (): Signer => new contract.KeypairSigner(Keypair.random(), PASSPHRASE);

/** The network answered, and the answer is no. */
export class Rejected extends Error {
  constructor(
    message: string,
    /** The number of the error in the contract, if it comes from one. */
    readonly code?: number,
  ) {
    super(message);
    this.name = 'Rejected';
  }

  static from(details: string): Rejected {
    const code = /Error\(Contract, #(\d+)\)/.exec(details)?.[1];
    return new Rejected(details.split('\n')[0], code ? Number(code) : undefined);
  }
}

/** The transaction is on the ledger, but it did nothing. */
class Failed extends Rejected {
  constructor(readonly hash: string) {
    super('Someone else did something at the same moment. Try again.');
  }
}

/** The network does not answer at all. */
export class Unreachable extends Error {
  constructor() {
    super('The Stellar test network does not answer.');
    this.name = 'Unreachable';
  }
}

export interface Receipt {
  hash: string;
  value?: xdr.ScVal;
}

const wait = (seconds: number) => new Promise((resolve) => setTimeout(resolve, seconds * 1000));

export class Network {
  private servers = SERVERS.map((url) => new rpc.Server(url, { timeout: PATIENCE }));
  /** The ledger of our last transaction. */
  private seen = 0;

  /** Asks the main server, then the other one if it does not answer. */
  private async ask<T>(question: (server: rpc.Server) => Promise<T>): Promise<T> {
    for (let attempt = 0; attempt < 4; attempt++) {
      try {
        return await question(this.servers[0]);
      } catch (error) {
        if (!isSilence(error)) throw error;
        this.servers.push(this.servers.shift()!);
        await wait(attempt / 2);
      }
    }
    throw new Unreachable();
  }

  /** The same, from a server that knows our last transaction: some are a few seconds late. */
  private async askLatest<T extends { latestLedger: number }>(
    question: (server: rpc.Server) => Promise<T>,
  ): Promise<T> {
    for (let second = 0; second < 30; second++) {
      const answer = await this.ask(question);
      if (answer.latestLedger >= this.seen) return answer;
      await wait(1);
    }
    throw new Unreachable();
  }

  /** An account, ready to send its next transaction. `null` if it does not exist. */
  private async account(address: string): Promise<Account | null> {
    const accountId = Keypair.fromPublicKey(address).xdrPublicKey();
    const key = xdr.LedgerKey.account(new xdr.LedgerKeyAccount({ accountId }));
    const [entry] = (await this.askLatest((server) => server.getLedgerEntries(key))).entries;
    return entry?.val.type === 'account' ? new Account(address, `${entry.val.account.seqNum}`) : null;
  }

  /**
   * What some contracts wrote on the ledger after `cursor`, or for as long as the network
   * remembers, which is about a week.
   */
  async events(filters: rpc.Api.EventFilter[], cursor?: string) {
    const events: rpc.Api.EventResponse[] = [];
    let startLedger = cursor ? 0 : (await this.ask((server) => server.getHealth())).oldestLedger + 100;
    for (;;) {
      const page = await this.ask((server) =>
        server.getEvents(cursor ? { filters, cursor } : { filters, startLedger }),
      );
      events.push(...page.events);
      cursor = page.cursor;
      // A server looks at some thousands of ledgers at a time. A cursor starts with its ledger.
      const reached = Number(BigInt(cursor.split('-')[0]) >> 32n);
      if (reached >= page.latestLedger) return { events, cursor };
    }
  }

  /** Runs a call without writing anything, and returns its answer. */
  async read(call: xdr.Operation): Promise<xdr.ScVal> {
    const transaction = new TransactionBuilder(new Account(NOBODY, '0'), {
      fee: FEE,
      networkPassphrase: PASSPHRASE,
    })
      .addOperation(call)
      .setTimeout(60)
      .build();
    const simulation = await this.simulate(transaction);
    return simulation.result!.retval;
  }

  /**
   * Runs one call of a contract. `source` pays the fee. `others` sign their own part of the
   * call when the contract asks for it.
   *
   * A transaction announces what it reads and writes. When two people act in the same five
   * seconds, the second one meets a contract that has changed, and fails. It is then prepared again.
   */
  async invoke(call: xdr.Operation, source: Signer, others: Signer[] = []): Promise<Receipt> {
    try {
      return await this.invokeOnce(call, source, others);
    } catch (error) {
      if (!(error instanceof Failed)) throw error;
      console.info(`Transaction ${error.hash} failed. Once more.`);
      return this.invokeOnce(call, source, others);
    }
  }

  private async invokeOnce(call: xdr.Operation, source: Signer, others: Signer[]): Promise<Receipt> {
    let transaction = await this.build([call], source.address);
    let simulation = await this.simulate(transaction);
    const wanted = (simulation.result?.auth ?? []).map(signerOf);
    if (wanted.some((address) => address)) {
      const until = simulation.latestLedger + SIGNATURE_LEDGERS;
      const auth = await Promise.all(
        simulation.result!.auth.map((entry, i) => {
          if (!wanted[i]) return entry;
          const signer = others.find((other) => other.address === wanted[i]);
          if (!signer?.signAuthEntry) throw new Rejected(`${wanted[i]} must sign too.`);
          return signEntry(entry, signer, until);
        }),
      );
      const { func } = transaction.operations[0] as unknown as HostFunctionCall;
      const signed = Operation.invokeHostFunction({ func, auth });
      transaction = await this.build([signed], source.address);
      simulation = await this.simulate(transaction);
    }
    return this.submit(rpc.assembleTransaction(transaction, simulation).build(), [source]);
  }

  /** Sends ordinary operations, which need no simulation. */
  async send(operations: xdr.Operation[], source: Signer, others: Signer[] = []): Promise<Receipt> {
    return this.submit(await this.build(operations, source.address), [source, ...others]);
  }

  /**
   * Keeps some entries of the ledger for as long as the network allows, about six months.
   * In two steps, because the rent of a large contract for so long is over the largest fee a
   * transaction can pay.
   */
  async keep(keys: xdr.LedgerKey[], source: Signer): Promise<void> {
    for (const extendTo of [LONGEST_LIFE / 2, LONGEST_LIFE]) {
      const extension = Operation.extendFootprintTtl({ extendTo });
      const footprint = new SorobanDataBuilder().setReadOnly(keys).build();
      const transaction = await this.build([extension], source.address, footprint);
      const simulation = await this.simulate(transaction);
      await this.submit(rpc.assembleTransaction(transaction, simulation).build(), [source]);
    }
  }

  /** Creates an account with 10,000 test lumens. */
  async fund(address: string): Promise<void> {
    for (let attempt = 0; attempt < 3; attempt++) {
      await fetch(`${FRIENDBOT}?addr=${address}`).catch(() => null);
      // The answer may be lost and the account created, or the account not visible yet.
      for (let second = 0; second < 5; second++) {
        if (await this.exists(address)) return;
        await wait(1);
      }
    }
    throw new Unreachable();
  }

  async exists(address: string): Promise<boolean> {
    return (await this.account(address)) !== null;
  }

  private async build(
    operations: xdr.Operation[],
    source: string,
    footprint?: xdr.SorobanTransactionData,
  ): Promise<Transaction> {
    const account = await this.account(source);
    if (!account) throw new Rejected('This account does not exist on the test network yet.');
    const builder = new TransactionBuilder(account, { fee: FEE, networkPassphrase: PASSPHRASE });
    operations.forEach((operation) => builder.addOperation(operation));
    if (footprint) builder.setSorobanData(footprint);
    return builder.setTimeout(120).build();
  }

  private async simulate(transaction: Transaction): Promise<rpc.Api.SimulateTransactionSuccessResponse> {
    const simulation = await this.askLatest((server) => server.simulateTransaction(transaction, LEEWAY));
    if (rpc.Api.isSimulationError(simulation)) throw Rejected.from(simulation.error);
    if (rpc.Api.isSimulationRestore(simulation)) {
      throw new Rejected(
        'This schedule was archived by the network. Anyone can restore it with stellar-cli.',
      );
    }
    return simulation;
  }

  private async submit(transaction: Transaction, signers: Signer[]): Promise<Receipt> {
    let envelope = transaction.toXdr();
    for (const signer of signers) {
      const options = { networkPassphrase: PASSPHRASE, address: signer.address };
      const { signedTxXdr, error } = await signer.signTransaction(envelope, options);
      if (error) throw new Rejected(error.message);
      envelope = signedTxXdr;
    }
    const signed = TransactionBuilder.fromXdr(envelope, PASSPHRASE) as Transaction;
    for (let attempt = 0; ; attempt++) {
      const sent = await this.ask((server) => server.sendTransaction(signed));
      if (sent.status === 'PENDING' || sent.status === 'DUPLICATE') break;
      if (sent.status === 'ERROR' || attempt === 5) {
        throw new Rejected(
          `The network refused the transaction: ${sent.errorResult?.result.type ?? sent.status}`,
        );
      }
      await wait(2);
    }
    return this.confirm(toHex(signed.hash()));
  }

  /** A transaction is final as soon as it is in a ledger, about five seconds later. */
  private async confirm(hash: string): Promise<Receipt> {
    for (let second = 0; second < 90; second++) {
      const found = await this.ask((server) => server.getTransaction(hash));
      if (found.status === rpc.Api.GetTransactionStatus.SUCCESS) {
        this.seen = Math.max(this.seen, found.ledger);
        return { hash, value: found.returnValue };
      }
      if (found.status === rpc.Api.GetTransactionStatus.FAILED) {
        this.seen = Math.max(this.seen, found.ledger);
        throw new Failed(hash);
      }
      await wait(1);
    }
    throw new Unreachable();
  }
}

/** Who must sign this part of a call. `null` when the signature of the transaction is enough. */
function signerOf({ credentials }: xdr.SorobanAuthorizationEntry): string | null {
  if (credentials.type === 'sorobanCredentialsAddress') return addressOf(credentials.address);
  if (credentials.type === 'sorobanCredentialsAddressV2') return addressOf(credentials.addressV2);
  return null;
}

const addressOf = (credentials: xdr.SorobanAddressCredentials) =>
  Address.fromScAddress(credentials.address).toString();

function signEntry(entry: xdr.SorobanAuthorizationEntry, signer: Signer, until: number) {
  const sign = async (preimage: xdr.HashIdPreimage) => {
    const options = { networkPassphrase: PASSPHRASE, address: signer.address };
    const answer = await signer.signAuthEntry!(preimage.toXdr('base64'), options);
    if (answer.error) throw new Rejected(answer.error.message);
    return {
      signature: fromBase64(answer.signedAuthEntry),
      publicKey: answer.signerAddress ?? signer.address,
    };
  };
  return authorizeEntry(entry, sign, until, PASSPHRASE);
}

/** No answer, or a server in trouble. Other errors are answers. */
function isSilence(error: unknown): boolean {
  // A busy server says so in an answer of its own: "preflight queue full; retry later".
  if (!(error instanceof Error)) return /retry later/.test((error as { message?: string })?.message ?? '');
  const status = (error as { response?: { status?: number } }).response?.status;
  if (status) return status === 429 || status >= 500;
  // Safari says "Load failed" without a network, and "canceled" when a server was silent for too long.
  return error instanceof TypeError || /timeout|network|fetch|load failed|cancel/i.test(error.message);
}
