// The page of one person, made for a phone: what they get, in plain words, and their signature.

import { useEffect, useMemo, useState } from 'preact/hooks';
import { formatAmount, formatNumber, ONE, parseAmount } from '../lib/amounts';
import type { Engine, Reading } from '../lib/engine';
import { Rejected, Unreachable, type Signer } from '../lib/network';
import { paymentsTo, type Received } from '../lib/past';
import { savedPocket } from '../lib/pocket';
import { explainCode, Schedule } from '../lib/schedule';
import { openSession } from '../lib/session';
import { Token } from '../lib/token';
import { useCase } from './case';
import { shortName } from './people';
import { savedSession } from './sessions';
import { downloadPdf, fileName, shortAddress, type World } from './world';

interface Props {
  world: World;
  /** Of the contract. */
  address: string;
  person: string;
  wallet: Signer | null;
  onWallet: () => Promise<Signer | null>;
}

const AMOUNTS = [1_000, 5_000, 10_000, 50_000, 100_000, 500_000, 1_000_000].map((n) => BigInt(n) * ONE);
const SHOWN = 4;

/** What someone gets for some total, all their lines together. */
function shareOf(engine: Engine, file: Uint8Array, person: string, total: bigint): bigint {
  const shares = engine.dues(file, total) ?? [];
  return shares.reduce((sum, { address, due }) => (address === person ? sum + due : sum), 0n);
}

/** The first amount that gives them something, the one before, and the next ones. */
function speakingAmounts(engine: Engine, file: Uint8Array, person: string): bigint[] {
  const first = AMOUNTS.findIndex((total) => shareOf(engine, file, person, total) > 0n);
  const start = Math.min(Math.max(0, first - 1), AMOUNTS.length - SHOWN);
  return AMOUNTS.slice(start, start + SHOWN);
}

/** What the sheet says this person had before the contract, if it has this column. */
function beforeOf({ grid, schedule }: Reading, person: string): string | undefined {
  const line = schedule?.payees.find(({ address }) => address === person);
  const row = Number(/\d+$/.exec(line?.due.cell ?? '')?.[0]);
  const sheet = grid?.sheets.indexOf(line?.due.sheet ?? '');
  const here = grid?.cells.filter((cell) => cell.sheet === sheet) ?? [];
  const header = here.find((cell) => cell.value === 'Before the contract');
  const found = header && here.find((cell) => cell.row === row && cell.column === header.column);
  return found && Number(found.value) !== 0 ? formatNumber(found.value) : undefined;
}

function wordsFor(error: unknown): string {
  if (error instanceof Rejected && error.code) return explainCode(error.code);
  if (error instanceof Unreachable) return `${error.message} Try again in a moment.`;
  return (error as { message?: string })?.message || 'The wallet did not answer.';
}

export function Person({ world, address, person, wallet, onWallet }: Props) {
  const { engine, network } = world;
  const schedule = useMemo(() => new Schedule(network, address), [network, address]);
  const { known, trouble, refresh } = useCase(schedule);
  const [busy, setBusy] = useState<string | null>(null);
  const [problem, setProblem] = useState<string | null>(null);
  const [said, setSaid] = useState<string | null>(null);
  const [payments, setPayments] = useState<Received[] | null>(null);
  const [typed, setTyped] = useState('');

  // Whoever tried it alone holds the test keys of everybody in this browser.
  const own = useMemo(() => {
    const saved = savedSession(address);
    const mine = saved && openSession(network, saved).people.find((one) => one.address === person);
    const pocket = savedPocket();
    return mine ?? (pocket?.address === person ? pocket : null);
  }, [network, address, person, wallet]);

  const account = known?.status.payees.find((payee) => payee.address === person);
  const paid = account?.paid ?? 0n;
  useEffect(() => {
    if (paid === 0n) return setPayments([]);
    // Without the dates, the rest of the page still works.
    paymentsTo(person, address).then(setPayments, () => setPayments(null));
  }, [person, address, paid]);

  if (!known) {
    return (
      <section class="person">
        <p>
          {trouble === 'unknown'
            ? 'This link does not lead to a schedule. Ask for it again.'
            : trouble
              ? 'The network does not answer. This page keeps trying.'
              : 'Reading the contract'}
        </p>
      </section>
    );
  }

  const { status, active } = known;
  const waiting = known.waiting.find(({ proposal }) => proposal.review.must_sign.includes(person));
  const hasSigned = waiting?.proposal.signed.includes(person);
  const current = active?.file ?? waiting?.file ?? known.waiting[0]?.file;
  const reading = current && engine.read(current);
  const next = waiting ? engine.read(waiting.file) : undefined;
  const line = [reading, next]
    .flatMap((one) => one?.schedule?.payees ?? [])
    .find((payee) => payee.address === person);
  if (!current || !line) {
    return (
      <section class="person">
        <h1>{status.title}</h1>
        <p>This address is not in the schedule. Ask for your link again.</p>
      </section>
    );
  }

  const act = async (label: string, work: (me: Signer) => Promise<string>) => {
    setProblem(null);
    setSaid(null);
    try {
      const me = own ?? (wallet?.address === person ? wallet : await onWallet());
      if (!me) return;
      if (me.address !== person) {
        throw new Error(
          `This wallet ends with ${me.address.slice(-4)}. The schedule has the address that ends with ${person.slice(-4)}. Choose that one, or tell the person who sent you this link.`,
        );
      }
      setBusy(label);
      if (!(await network.exists(me.address))) await network.fund(me.address);
      setSaid(await work(me));
    } catch (error) {
      console.warn(error);
      setProblem(wordsFor(error));
    }
    await refresh();
    setBusy(null);
  };
  const sign = () =>
    act('Signing', async (me) => {
      const { value } = await schedule.sign([me], waiting!.hash);
      return value.kind === 'active' ? 'Signed. Everybody has: it starts now.' : 'Signed. Thank you.';
    });
  const collect = () =>
    act('Collecting', async (me) => `${formatAmount((await schedule.claim(me)).value)} received.`);
  const statement = async () => {
    setProblem(null);
    setBusy('Writing your statement');
    try {
      const [{ writeStatement }, currency, dated] = await Promise.all([
        import('../lib/statement'),
        new Token(network, status.token).symbol().catch(() => 'test dollars'),
        payments ?? paymentsTo(person, address).catch(() => []),
      ]);
      const pdf = await writeStatement({
        title: status.title,
        name: line.name,
        address: person,
        schedule: address,
        currency: `${currency} (test money)`,
        income: status.received,
        due: account?.due ?? 0n,
        paid,
        held: account?.held ?? 0n,
        before: beforeOf(reading!, person),
        payments: dated,
        made: new Date(),
      });
      const date = new Date().toISOString().slice(0, 10);
      downloadPdf(pdf, `statement-${fileName(line.name)}-${date}.pdf`);
    } catch (error) {
      console.warn(error);
      setProblem('The statement could not be written. Try again in a moment.');
    }
    setBusy(null);
  };

  const isChange = Boolean(active && waiting);
  const amounts = speakingAmounts(engine, waiting?.file ?? current, person);
  const asked = parseAmount(typed);
  const still = (account?.due ?? 0n) - paid - (account?.held ?? 0n);
  return (
    <section class="person">
      <p class="project">{status.title}</p>
      <h1>{shortName(line.name)}, this is what you get</h1>

      <ul class="promises">
        {[...amounts, ...(asked && !amounts.includes(asked) ? [asked] : [])].map((total) => (
          <Promised
            key={`${total}`}
            total={total}
            now={shareOf(engine, current, person, total)}
            next={isChange ? shareOf(engine, waiting!.file, person, total) : undefined}
          />
        ))}
      </ul>
      <label class="another">
        Another amount
        <input
          inputMode="decimal"
          placeholder="25,000"
          value={typed}
          onInput={(event) => setTyped(event.currentTarget.value)}
        />
      </label>
      <p class="hint">Amounts are what the contract receives altogether, not one payment.</p>

      <div class="news" role="status">
        {busy && !said && <p class="working">{busy}</p>}
        {problem && <p class="problem">{problem}</p>}
        {said && <p class="good">{said}</p>}
      </div>

      {waiting && !hasSigned && (
        <div class="act">
          <h2>{isChange ? 'A change needs your signature' : 'It starts when everybody has signed'}</h2>
          <p>
            {isChange
              ? 'Until you sign, the shares stay as they are.'
              : 'Once you have signed, nobody can change your share without you.'}
          </p>
          <button class="main" disabled={busy !== null} onClick={sign}>
            Sign
          </button>
          <p class="hint">Your address ends with {person.slice(-4)}. If it is not yours, do not sign.</p>
        </div>
      )}
      {waiting && hasSigned && (
        <div class="act">
          <h2>You have signed</h2>
          <p>
            {waiting.proposal.review.must_sign.length - waiting.proposal.signed.length} still to sign. Then
            the contract pays by itself.
          </p>
        </div>
      )}

      {active && (
        <div class="act">
          <h2>So far</h2>
          <dl>
            <dt>Received by the contract</dt>
            <dd>{formatAmount(status.received)}</dd>
            <dt>Paid to you</dt>
            <dd>{formatAmount(paid)}</dd>
            {(account?.held ?? 0n) > 0n && (
              <>
                <dt>Kept for you</dt>
                <dd>{formatAmount(account!.held)}</dd>
              </>
            )}
            <dt>Still owed to you</dt>
            <dd>{formatAmount(still > 0n ? still : 0n)}</dd>
          </dl>
          {(account?.held ?? 0n) > 0n && (
            <button class="main" disabled={busy !== null} onClick={collect}>
              Collect {formatAmount(account!.held)}
            </button>
          )}
          {payments && payments.length > 0 && (
            <ul class="payments" aria-label="Payments">
              {payments.slice(0, 5).map((payment) => (
                <li key={payment.hash}>
                  <span>{payment.date.toLocaleDateString('en-GB', { dateStyle: 'long' })}</span>
                  <b>{formatAmount(payment.amount)}</b>
                </li>
              ))}
            </ul>
          )}
          <button disabled={busy !== null} onClick={statement}>
            Download my statement (PDF)
          </button>
        </div>
      )}

      <p class="hint">
        <a href={`#/${address}`}>See the whole file</a>, and how your share is calculated. Your address:{' '}
        <code>{shortAddress(person)}</code>
      </p>
    </section>
  );
}

function Promised({ total, now, next }: { total: bigint; now: bigint; next?: bigint }) {
  const you = next ?? now;
  return (
    <li>
      <span>
        If <b>{formatAmount(total)}</b> {total === ONE ? 'arrives' : 'arrive'},
      </span>{' '}
      <span>
        you get {you > 0n ? <strong>{formatAmount(you)}</strong> : <em>nothing yet</em>}
        {next !== undefined && next !== now && (
          <small class={next < now ? 'less' : 'more'}> instead of {formatAmount(now)}</small>
        )}
      </span>
    </li>
  );
}
