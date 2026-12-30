// The sheet, and what one can do with it.

import { useEffect, useMemo, useState } from 'preact/hooks';
import { formatAmount, formatChange, ONE } from '../lib/amounts';
import { toHex } from '../lib/bytes';
import { locate, type Position } from '../lib/cells';
import type { Reading, Refusal } from '../lib/engine';
import { Rejected, Unreachable, type Signer } from '../lib/network';
import { explainCode, type Schedule } from '../lib/schedule';
import type { Transaction } from '../lib/session';
import { demonstration, takeSome, Token } from '../lib/token';
import { commit, type Cheat } from '../lib/cheats';
import { useCase, type Case, type Trouble, type Waiting } from './case';
import { Explain } from './Explain';
import { barKey, FormulaBar } from './FormulaBar';
import { describe, useHistory } from './history';
import { Ledger } from './Ledger';
import { Links } from './Links';
import { listNames, shortName } from './people';
import { Connecting, Rail } from './Rail';
import { Sheet, SheetTabs } from './Sheet';
import { Signatures } from './Signatures';
import type { Cut } from './Strip';
import { Unreadable } from './Unreadable';
import { forecast, type Forecast } from './verdict';
import { download, fileName, loadFile, type World } from './world';

/** For whom the visitor can sign. */
export interface Hands {
  signers: Signer[];
  /** Pays the fee of what anybody can ask. */
  anyone: Signer | null;
  /** Has money to put in the contract. */
  buyer: Signer | null;
}

interface Draft {
  name: string;
  about?: string;
  file: Uint8Array;
  /** The answer of the contract, once asked. */
  refused?: { refusal: Refusal; hash: string };
}

export interface Payday {
  amount: bigint;
  cuts: Cut[];
}

interface Props {
  world: World;
  /** `null` until the visitor has a contract to talk to. */
  schedule: Schedule | null;
  hands: Hands;
  /** Shown until the contract answers, if this visitor has it already. */
  file?: Uint8Array;
  title: string;
  /** The title written in the contract, once it is known. */
  onTitle?: (title: string) => void;
  /** Tells the story of the film, step by step. */
  story: boolean;
  transactions: Transaction[];
  onTransaction: (transaction: Transaction) => void;
  /** What to show instead of the steps when there is no contract yet. */
  start?: preact.ComponentChildren;
}

const NOTHING: Hands = { signers: [], anyone: null, buyer: null };
/** One transaction carries the signatures of this many people. */
const SIGNERS_AT_ONCE = 10;

function wordsFor(error: unknown): string {
  if (error instanceof Rejected && error.code) return explainCode(error.code);
  if (error instanceof Unreachable) return `${error.message} Try again in a moment.`;
  if (error instanceof Error) return error.message;
  return (error as { message?: string })?.message ?? 'Something went wrong.';
}

export function Desk(props: Props) {
  const { known, trouble, refresh } = useCase(props.schedule);
  const title = known?.status.title;
  useEffect(() => {
    if (title) props.onTitle?.(title);
  }, [title]);
  const base = known?.active?.file ?? known?.waiting[0]?.file ?? props.file;
  if (base) return <OpenDesk {...props} {...{ known, trouble, refresh, base }} />;
  return (
    <div class="desk">
      <div class="paper unreadable" />
      <aside class="rail">
        <Connecting trouble={trouble} empty={known !== null} />
      </aside>
    </div>
  );
}

interface Opened extends Props {
  known: Case | null;
  trouble: Trouble | null;
  refresh: () => Promise<void>;
  /** The active file, or the first one proposed. */
  base: Uint8Array;
}

function OpenDesk(props: Opened) {
  const { world, schedule, title, story, start, transactions, onTransaction } = props;
  const { known, trouble, refresh, base } = props;
  const { engine, network } = world;
  const hands = schedule ? props.hands : NOTHING;
  // In the story, everything that happens is done here.
  const moments = useHistory(network, story ? undefined : schedule?.address, known);
  const [draft, setDraft] = useState<Draft | null>(null);
  const [front, setFront] = useState('main');
  const [selected, setSelected] = useState<Position | null>(null);
  const [busy, setBusy] = useState<string | null>(null);
  const [problem, setProblem] = useState<string | null>(null);
  const [payday, setPayday] = useState<Payday | null>(null);
  const [person, setPerson] = useState(2);

  const status = known?.status;
  const received = status?.received ?? 0n;
  const first = known && !known.active ? known.waiting[0] : undefined;

  // The contract replaces the total typed in a file by the money it has received.
  const withMoney = (file: Uint8Array) => {
    const { grid, schedule, refused } = engine.read(file);
    const total = schedule && !refused && locate(grid!, schedule.totalAt);
    if (!known?.active || received === 0n || !total) return file;
    const dollars = `${received / ONE}.${(received % ONE).toString().padStart(7, '0')}`;
    return engine.edit(file, [{ ...total, text: dollars }]) ?? file;
  };
  const live = useMemo(() => withMoney(base), [engine, base, known?.active, received]);
  // An active version can break for some total. Its people and its cells are still there.
  const look = (file: Uint8Array): Reading => {
    const reading = engine.read(file, received);
    return { ...reading, grid: engine.read(withMoney(file)).grid ?? reading.grid };
  };

  const changes = known?.active ? known.waiting : [];
  const chosen = changes.find(({ hash }) => toHex(hash) === front);
  /** The file as it is, down to the last byte. */
  const original = front === 'draft' && draft ? draft.file : (chosen?.file ?? base);
  const mainReading = useMemo(() => look(base), [engine, base, known?.active, received]);
  const reading = useMemo(
    () => (original === base ? mainReading : look(original)),
    [engine, original, base, mainReading, known?.active, received],
  );
  const total =
    received > 0n ? received : BigInt(Math.round(Number(mainReading.schedule?.totalInFile ?? 0))) * ONE;

  const expected: Forecast | null = useMemo(() => {
    if (front === 'draft' && draft) {
      return forecast(engine, base, draft.file, engine.read(draft.file, received), total);
    }
    return chosen ? forecast(engine, base, chosen.file, engine.read(chosen.file), total) : null;
  }, [engine, front, draft, chosen, base, received, total]);

  // A tab can disappear when the contract moves on.
  useEffect(() => {
    if (front === 'main' || (front === 'draft' && draft) || chosen) return;
    setFront('main');
  }, [front, draft, chosen]);

  useEffect(() => {
    if (selected || !mainReading.schedule) return;
    const third = mainReading.schedule.payees[2] ?? mainReading.schedule.payees[0];
    setSelected(locate(mainReading.grid!, third.due));
  }, [mainReading]);

  // Someone is called as in the active version, and as on their first line.
  const names = new Map(
    [reading, mainReading]
      .flatMap((one: Reading) => [...(one.schedule?.payees ?? [])].reverse())
      .map(({ address, name }) => [address, name]),
  );
  const nameOf = (address: string) => names.get(address) ?? `${address.slice(0, 4)}…${address.slice(-4)}`;
  const signerFor = (address: string) => hands.signers.find((signer) => signer.address === address);
  const keeper =
    hands.signers.find(({ address }) => address === status?.owner) ??
    hands.signers.find(({ address }) => status?.payees.some((payee) => payee.address === address)) ??
    null;

  async function run(label: string, work: () => Promise<void>) {
    setBusy(label);
    setProblem(null);
    try {
      const wallet = hands.anyone;
      if (wallet && !(await network.exists(wallet.address))) {
        setBusy('Opening an account on the test network');
        await network.fund(wallet.address);
        setBusy(label);
      }
      await work();
    } catch (error) {
      console.warn(error);
      setProblem(wordsFor(error));
    }
    await refresh();
    setBusy(null);
  }

  const actions = {
    sign: ({ hash, proposal }: Waiting, asked: Signer[]) =>
      run('Signing', async () => {
        // Someone may have signed on their phone since this page was last up to date.
        const { signed: already } = await schedule!.proposal(hash);
        const people = asked.filter(({ address }) => !already.includes(address));
        if (people.length === 0) return;
        const who = listNames(people.map(({ address }) => shortName(nameOf(address))));
        for (let at = 0; at < people.length; at += SIGNERS_AT_ONCE) {
          const group = people.slice(at, at + SIGNERS_AT_ONCE);
          const payer = people.length > 1 ? (keeper ?? group[0]) : group[0];
          const signed = await schedule!.sign(group, hash, payer);
          onTransaction({ what: `Signed by ${who}`, hash: signed.hash });
          if (signed.value.kind === 'active') {
            setFront('main');
            if (proposal.replaces > 0) setPayday(null);
          }
        }
      }),
    pay: (amount: bigint) =>
      run('The money is on its way', async () => {
        const token = new Token(network, status!.token);
        const buyer = hands.buyer!;
        if (((await token.balance(buyer.address)) ?? 0n) < amount) {
          const money = demonstration(world.deployment);
          if (token.address !== money.address) throw new Error('This wallet does not have that much.');
          setBusy('First, some demonstration dollars');
          const taken = await takeSome(money, network, buyer);
          onTransaction({ what: 'Demonstration dollars taken', hash: taken.hash });
          setBusy('The money is on its way');
        }
        const moved = await token.transfer(buyer, schedule!.address, amount);
        onTransaction({ what: `${formatAmount(amount)} arrive`, hash: moved.hash });
        setBusy('The contract shares it');
        await share(amount);
      }),
    share: () => run('The contract shares it', () => share(status!.available)),
    claim: (person: Signer) =>
      run('Claiming', async () => {
        const claimed = await schedule!.claim(person);
        const who = shortName(nameOf(person.address));
        onTransaction({ what: `${formatAmount(claimed.value)} claimed by ${who}`, hash: claimed.hash });
      }),
    send: () =>
      run('The contract reads the file', async () => {
        const { value, hash } = await schedule!.propose(keeper!, draft!.file);
        if (value.kind === 'refused') {
          onTransaction({ what: `${draft!.name}: refused`, hash });
          setDraft({ ...draft!, refused: { refusal: value.refusal, hash } });
          return;
        }
        onTransaction({ what: `${draft!.name}: ${value.kind === 'active' ? 'accepted' : 'proposed'}`, hash });
        await refresh();
        setDraft(null);
        setFront(value.kind === 'waiting' ? toHex(value.proposal.review.file_hash) : 'main');
      }),
    withdraw: (one: Waiting) =>
      run('Withdrawing', async () => {
        const { hash } = await schedule!.cancel(signerFor(one.proposal.proposer)!, one.hash);
        onTransaction({ what: 'Proposal withdrawn', hash });
      }),
    cheat: async (cheat: Cheat) => {
      setProblem(null);
      const file = await commit(engine, cheat, live, loadFile);
      if (file) openDraft(cheat.name, file, cheat.about);
    },
    drop: async (file: File) => {
      setProblem(null);
      openDraft(file.name, new Uint8Array(await file.arrayBuffer()));
    },
    discard: () => {
      setDraft(null);
      setFront('main');
      setProblem(null);
    },
    download: () => download(original, `${fileName(title)}.xlsx`),
  };

  async function share(amount: bigint) {
    const { value: payments, hash } = await schedule!.distribute(hands.anyone!);
    onTransaction({ what: `${formatAmount(amount)} shared`, hash });
    const cuts = status!.payees.map((payee, line) => {
      const payment = payments.find(({ address }) => address === payee.address);
      return { line, name: payee.name, amount: payment?.amount ?? 0n, held: payment?.delivered === false };
    });
    setPayday({ amount, cuts });
    setFront('main');
  }

  function openDraft(name: string, file: Uint8Array, about?: string) {
    setDraft({ name, file, about });
    setFront('draft');
    const { grid, refused } = engine.read(file, received);
    const place = grid && refused && locate(grid, refused);
    const [change] = (grid && engine.compare(base, file, total)?.changes) ?? [];
    const target = place || (change && grid && locate(grid, change));
    if (target) setSelected(target);
  }

  const cell = reading.grid?.cells.find(
    ({ sheet, row, column }) =>
      sheet === selected?.sheet && row === selected.row && column === selected.column,
  );
  const edit = (text: string, forged: boolean) => {
    const source = front === 'draft' && draft ? draft.file : live;
    const file = engine.edit(source, [{ ...selected!, text, forged }]);
    if (file) openDraft(draft?.name ?? 'My change', file);
    else setProblem('This file is written in a way this page cannot edit. Change it in your spreadsheet.');
  };

  const refusal =
    expected?.kind === 'refused' ? expected.refusal : front === 'main' ? mainReading.refused : undefined;
  const comparison = expected && 'comparison' in expected ? expected.comparison : undefined;
  const waitingShown = chosen ?? (front === 'main' ? first : undefined);

  const margin = (line: number) => {
    const payees = reading.schedule?.payees ?? [];
    const payee = payees[line];
    // Someone with two lines has one amount, on the first.
    if (!payee || payees.findIndex(({ address }) => address === payee.address) !== line) return null;
    if (comparison) {
      const effect = comparison.effects.find(({ address }) => address === payee.address);
      const change = effect ? effect.after - effect.before : 0n;
      if (change === 0n) return comparison.mustSign.includes(payee.address) ? <i>same today</i> : null;
      return <b class={change < 0n ? 'less' : 'more'}>{formatChange(change)}</b>;
    }
    const account = status?.payees.find(({ address }) => address === payee.address);
    if (!account || !known?.active) return null;
    if (account.held > 0n) {
      return (
        <>
          <b>{formatAmount(account.held)}</b> held
        </>
      );
    }
    return account.paid > 0n ? (
      <>
        <b>{formatAmount(account.paid)}</b> paid
      </>
    ) : null;
  };
  // What the visitor looks at, unless the contract cannot read it.
  const explained = reading.schedule ? { file: original, reading } : null;

  const mine = new Set(transactions.map(({ hash }) => hash));
  const past = moments
    .filter(({ hash }) => !mine.has(hash))
    .map((moment) => ({ what: describe(moment, nameOf), hash: moment.hash }));

  const hasMargin = Boolean(comparison || (known?.active && received > 0n));

  const tabs = [
    { id: 'main', name: known?.active ? `Version ${known.active.number}` : 'First version', tone: 'main' },
    ...changes.map(({ hash }) => ({ id: toHex(hash), name: 'Waiting for signatures', tone: 'waiting' })),
    ...(draft
      ? [{ id: 'draft', name: draft.name, tone: draft.refused || refusal ? 'refused' : 'draft' }]
      : []),
  ];

  return (
    <>
      <div class="desk">
        <div class={`paper ${front === 'main' ? '' : (tabs.find(({ id }) => id === front)?.tone ?? '')}`}>
          {selected && reading.grid && (
            <FormulaBar key={barKey(selected, cell)} cell={cell} at={selected} onEdit={edit} />
          )}
          {reading.grid ? (
            <Sheet
              reading={reading}
              selected={selected}
              onSelect={setSelected}
              changes={comparison?.changes}
              refusal={draft?.refused?.refusal ?? refusal}
              margin={hasMargin ? margin : undefined}
              marginTitle={comparison ? 'Change' : 'The contract'}
            />
          ) : (
            <Unreadable refusal={reading.refused!} />
          )}
          <SheetTabs
            sheets={reading.grid?.sheets ?? []}
            shown={selected?.sheet ?? 0}
            onShow={(sheet) => setSelected({ sheet, row: 1, column: 1 })}
          />
          <footer>
            <div class="tabs" role="tablist">
              {tabs.map((tab) => (
                <button
                  key={tab.id}
                  role="tab"
                  aria-selected={front === tab.id}
                  class={tab.tone}
                  onClick={() => setFront(tab.id)}
                >
                  {tab.name}
                </button>
              ))}
            </div>
            <button class="link" title="The exact file, down to the last byte" onClick={actions.download}>
              Download .xlsx
            </button>
          </footer>
          <Signatures
            payees={reading.schedule?.payees ?? mainReading.schedule?.payees ?? []}
            wanted={
              waitingShown ? waitingShown.proposal.review.must_sign : known?.active?.version.review.must_sign
            }
            signed={waitingShown ? waitingShown.proposal.signed : known?.active?.version.signed}
            hidden={front === 'draft'}
            nameOf={nameOf}
            onSign={(address) => {
              const signer = signerFor(address);
              return waitingShown && signer && !busy ? () => actions.sign(waitingShown, [signer]) : undefined;
            }}
          />
        </div>
        <Rail
          {...{
            hands,
            known,
            trouble,
            busy,
            problem,
            payday,
            story,
            start,
            title,
            actions,
            keeper,
            nameOf,
            signerFor,
          }}
          schedule={schedule}
          reading={mainReading}
          waiting={waitingShown}
          draft={front === 'draft' ? draft : null}
          expected={expected}
          total={total}
        />
      </div>
      {!story && schedule && known && (
        <Links
          schedule={schedule.address}
          payees={reading.schedule?.payees ?? mainReading.schedule?.payees ?? []}
          missing={
            waitingShown?.proposal.review.must_sign.filter(
              (address) => !waitingShown.proposal.signed.includes(address),
            ) ?? []
          }
        />
      )}
      {mainReading.schedule && (
        <Explain
          engine={engine}
          file={explained?.file ?? base}
          reading={explained?.reading ?? mainReading}
          received={received}
          proposed={Boolean(known?.active && explained && front !== 'main')}
          line={person}
          onLine={setPerson}
        />
      )}
      <Ledger transactions={[...past, ...transactions].reverse()} schedule={schedule} />
    </>
  );
}

export type Actions = {
  sign: (waiting: Waiting, people: Signer[]) => void;
  pay: (amount: bigint) => void;
  share: () => void;
  claim: (person: Signer) => void;
  send: () => void;
  withdraw: (waiting: Waiting) => void;
  cheat: (cheat: Cheat) => void;
  drop: (file: File) => void;
  discard: () => void;
  download: () => void;
};
export type { Draft };
