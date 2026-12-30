// An old spreadsheet, made for people and not for a contract. Its owner points at the money and
// at the names. The page prepares a new file, and shows that it pays the same.

import { useMemo, useState } from 'preact/hooks';
import { formatAmount, formatNumber } from '../lib/amounts';
import { cellName, type Position } from '../lib/cells';
import { cents, fromCents, oneByOne, plain, wrongAmount } from '../lib/compare';
import {
  cellAt,
  fileOf,
  forgetDraft,
  paidPeople,
  peopleFrom,
  planOf,
  saveDraft,
  type Draft,
} from '../lib/draft';
import type { Reading } from '../lib/engine';
import type { Signer } from '../lib/network';
import type { OldGrid, OldReader } from '../lib/old';
import { Addresses } from './Addresses';
import { Result } from './Result';
import { Sheet, SheetTabs } from './Sheet';
import type { World } from './world';

interface Props {
  world: World;
  old: OldReader;
  grid: OldGrid;
  draft: Draft;
  onDraft: (draft: Draft) => void;
  onWallet: () => Promise<Signer | null>;
  /** `alone`: the addresses belong to nobody, and test accounts will take their place. */
  onDone: (file: Uint8Array, alone: boolean) => void;
  onLeave: () => void;
}

const STEPS = ['money', 'people', 'habit', 'past', 'result', 'addresses'] as const;
export type AdoptStep = (typeof STEPS)[number];

/** Where a draft stopped. */
function stepOf(draft: Draft): AdoptStep {
  if (!draft.income) return 'money';
  if (paidPeople(draft).length === 0) return 'people';
  if (!draft.habit) return 'habit';
  if (draft.hasPast === null) return 'past';
  return paidPeople(draft).some(({ address }) => address) ? 'addresses' : 'result';
}

export function Adopt(props: Props) {
  const { world, old, grid, draft, onWallet, onDone, onLeave } = props;
  const file = useMemo(() => fileOf(draft), [draft.file]);
  const [step, setStep] = useState<AdoptStep>(() => stepOf(draft));
  const [shown, setShown] = useState(draft.income?.sheet ?? 0);
  /** The last click, when it needs an answer. */
  const [clicked, setClicked] = useState<Position | null>(draft.income ?? null);
  /** The first name of a table, waiting for its first amount. */
  const [firstName, setFirstName] = useState<Position | null>(null);
  /** What is wrong with the last click. */
  const [missed, setMissed] = useState('');

  const change = (changes: Partial<Draft>) => {
    const next = { ...draft, ...changes };
    saveDraft(next);
    props.onDraft(next);
  };
  const go = (next: AdoptStep) => {
    setStep(next);
    setMissed('');
    if (next === 'money') setClicked(draft.income ?? null);
    scrollTo({ top: 0, behavior: 'smooth' });
  };
  const move = (by: number) => go(STEPS[STEPS.indexOf(step) + by]);

  const trace = useMemo(() => clicked && old.trace(file, clicked), [old, file, clicked]);
  const follow = useMemo(
    () => (draft.income ? old.trace(file, draft.income).follow : []),
    [old, file, draft.income],
  );

  const pickMoney = (at: Position) => {
    setClicked(at);
    const cell = cellAt(grid, at);
    const canHold = !cell || cell.kind === 'empty' || (cell.kind === 'number' && cell.look !== 'percent');
    setMissed(
      cell?.kind === 'text'
        ? `${cellName(at)} holds words. Click a number.`
        : cell?.look === 'percent' && !cell.formula
          ? `${cellName(at)} is a percentage, not money. Click an amount.`
          : '',
    );
    if (canHold && !cell?.formula) {
      // Other choices were made for another cell.
      change({ income: at, people: [], habit: undefined, fixes: [], hasPast: null, past: '' });
    } else change({ income: undefined });
  };
  const pickPeople = (at: Position) => {
    const cell = cellAt(grid, at);
    setMissed(
      cell?.kind === 'text' || (cell?.kind === 'number' && firstName)
        ? ''
        : firstName
          ? `${cellName(at)} holds no amount. Click the amount of ${cellAt(grid, firstName)?.value.trim()}.`
          : `${cellName(at)} holds no words. Click the name first, then the amount.`,
    );
    if (cell?.kind === 'text') setFirstName(at);
    else if (cell?.kind === 'number' && firstName) {
      const found = peopleFrom(grid, firstName, at, follow);
      const isNew = (one: Position) =>
        !draft.people.some(({ amount }) => cellName(amount) === cellName(one) && amount.sheet === one.sheet);
      change({ people: [...draft.people, ...found.filter(({ amount }) => isNew(amount))] });
      setFirstName(null);
    }
  };
  const pickFix = (at: Position) => {
    const cell = cellAt(grid, at);
    const isFree = cell?.kind === 'number' && !cell.formula && !(draft.income && isSame(draft.income, at));
    setMissed(isFree ? '' : `${cellName(at)} is not a number that you type after each payment.`);
    if (!isFree) return;
    const others = draft.fixes.filter((fix) => !isSame(fix, at));
    if (others.length === draft.fixes.length) change({ fixes: [...others, { ...at, text: '0' }] });
    else change({ fixes: others });
  };

  const picks = draft.habit === 'replace' ? pickFix : undefined;
  const onSelect = { money: pickMoney, people: pickPeople, habit: picks }[step as string];
  const markOf = (at: Position): string | undefined => {
    if (draft.income && isSame(draft.income, at)) return 'income';
    if (firstName && isSame(firstName, at)) return 'chosen';
    if (draft.fixes.some((fix) => isSame(fix, at))) return 'fixed';
    const person = draft.people.find(({ amount }) => isSame(amount, at));
    if (person) return person.isPaid ? 'chosen' : undefined;
    if (step === 'people' && firstName && follow.some((other) => isSame(other, at))) return 'candidate';
    return undefined;
  };

  const reading: Reading = useMemo(() => ({ grid }), [grid]);
  const questions = {
    old,
    grid,
    file,
    draft,
    change,
    clicked,
    trace,
    follow,
    firstName,
    missed,
    pickMoney,
    move,
  };
  if (step === 'result') {
    return (
      <Result
        {...{ world, old, reading, file, draft, change }}
        onBack={() => move(-1)}
        onNext={() => move(1)}
      />
    );
  }
  if (step === 'addresses') {
    return <Addresses {...{ world, old, file, draft, change, onWallet, onDone }} onBack={() => move(-1)} />;
  }
  return (
    <section class="desk create adopt">
      <div>
        <div class="paper">
          <Sheet
            reading={reading}
            selected={{ sheet: shown, row: 0, column: 0 }}
            onSelect={onSelect}
            markOf={markOf}
          />
          <SheetTabs
            sheets={grid.sheets.map((name, i) => (grid.hidden[i] ? `${name} (hidden)` : name))}
            shown={shown}
            onShow={setShown}
          />
        </div>
        {onSelect && <Echo {...questions} step={step} />}
      </div>
      <aside class="rail">
        <Where step={step} />
        {step === 'money' && <Money {...questions} />}
        {step === 'people' && <People {...questions} />}
        {step === 'habit' && <HabitQuestion {...questions} />}
        {step === 'past' && <Past {...questions} />}
        <p>
          <button
            class="link"
            onClick={() => {
              forgetDraft(draft);
              onLeave();
            }}
          >
            Take another file
          </button>
        </p>
      </aside>
    </section>
  );
}

export const isSame = (a: Position, b: Position) =>
  a.sheet === b.sheet && a.row === b.row && a.column === b.column;

export const Where = ({ step }: { step: AdoptStep }) => (
  <p class="where-in">
    Step {STEPS.indexOf(step) + 1} of {STEPS.length}
  </p>
);

interface Question {
  old: OldReader;
  grid: OldGrid;
  file: Uint8Array;
  draft: Draft;
  change: (changes: Partial<Draft>) => void;
  clicked: Position | null;
  trace: ReturnType<OldReader['trace']> | null;
  /** The cells that change with the money. */
  follow: Position[];
  firstName: Position | null;
  missed: string;
  pickMoney: (at: Position) => void;
  move: (by: number) => void;
}

/**
 * On a phone, the question is above the sheet and out of sight. What a click did is said again
 * at the bottom of the screen, with the way back to the question.
 */
function Echo({ step, grid, draft, clicked, trace, firstName, missed }: Question & { step: AdoptStep }) {
  const count = paidPeople(draft).length;
  let words = '';
  if (step === 'money') {
    const value = clicked && cellAt(grid, clicked)?.value;
    if (draft.income && trace?.typed[0]) {
      words = `${cellName(draft.income)} ${describe(trace.typed[0])}${value ? `: ${formatNumber(value)}` : ''}`;
    } else if (clicked && trace?.formula)
      words = `${cellName(clicked)} is calculated. Choose where it comes from.`;
  } else if (step === 'people') {
    if (firstName) words = `Now click the amount of ${cellAt(grid, firstName)?.value.trim()}`;
    else if (draft.people.length > 0) words = `${count} ${count === 1 ? 'person' : 'people'} to pay`;
  } else if (draft.fixes.length > 0)
    words = `${draft.fixes.map(cellName).join(', ')} starts again from the beginning`;
  if (!missed && !words) return null;
  return (
    <div class={`echo ${missed ? 'missed' : ''}`} aria-hidden="true">
      <p>{missed || words}</p>
      {!missed && !firstName && (
        <button tabIndex={-1} onClick={() => scrollTo({ top: 0, behavior: 'smooth' })}>
          Go on
        </button>
      )}
    </div>
  );
}

const describe = (cell: { onRow: string; above: string; cell: string }) =>
  [cell.onRow, cell.above].filter(Boolean).join(', ') || cell.cell;

/** Percentages and small rates are not money. */
const MOST_CHOICES = 8;

function Money({ grid, draft, clicked, trace, missed, pickMoney, move }: Question) {
  const cell = clicked && cellAt(grid, clicked);
  const choices = (trace?.formula ? trace.typed : [])
    .filter((one) => cellAt(grid, one)?.look !== 'percent' && !/^0?\.\d+$/.test(one.value))
    .reverse();
  const isDead = draft.income && trace?.follow.length === 0;
  return (
    <>
      <h2>Click the cell where you write the money that comes in</h2>
      {!clicked && <p>The amount from your distributor, your platform or your sales agent.</p>}
      {missed && <p class="problem">{missed}</p>}
      {trace?.formula && (
        <>
          <p>
            <b>{cellName(clicked!)}</b> is calculated from other cells.{' '}
            {choices.length > 0
              ? 'Which one gets the next payment?'
              : 'Click the cell where you type the money.'}
          </p>
          <ul class="choices">
            {choices.slice(0, MOST_CHOICES).map((one) => (
              <li key={`${one.sheet}${one.cell}`}>
                <button onClick={() => pickMoney(one)}>
                  <b>{one.cell}</b> {describe(one)}
                  <span>{formatNumber(one.value) || 'empty'}</span>
                </button>
              </li>
            ))}
          </ul>
        </>
      )}
      {draft.income && trace && !trace.formula && (
        <>
          <p>
            <b>{cellName(draft.income)}</b> {describe(trace.typed[0] ?? { onRow: '', above: '', cell: '' })}
            {cell?.value && `: ${formatNumber(cell.value)}`}
          </p>
          {isDead ? (
            <p class="problem">Nothing else in the file changes with this cell. It cannot be this one.</p>
          ) : (
            <p class="hint">
              {trace.follow.length} other {trace.follow.length === 1 ? 'cell changes' : 'cells change'} with
              it.
            </p>
          )}
        </>
      )}
      <div class="actions">
        <button class="main" disabled={!draft.income || isDead} onClick={() => move(1)}>
          Next
        </button>
      </div>
    </>
  );
}

function People({ grid, draft, change, follow, firstName, missed, move }: Question) {
  const { people } = draft;
  const edit = (i: number, changes: Partial<Draft['people'][number]>) =>
    change({ people: people.map((person, other) => (other === i ? { ...person, ...changes } : person)) });
  const count = paidPeople(draft).length;
  const isLong = count > 40;
  const still = people.filter(({ amount }) => !follow.some((other) => isSame(other, amount)));
  const amountOf = (at: Position) => {
    const cell = cellAt(grid, at);
    return cell?.shown ?? formatAmount(fromCents(cents(cell?.value ?? '')));
  };
  return (
    <>
      <h2>
        {firstName
          ? 'Now click the first amount'
          : people.length > 0
            ? 'Are these the people to pay?'
            : 'Click the name of the first person you pay'}
      </h2>
      {firstName && <p>The amount this person gets. The cells that change with the money are outlined.</p>}
      {!firstName && people.length === 0 && (
        <p>
          Your sheet has no names? Click the words beside the amount, such as “Artist share”. You can write
          the name after. The page takes the lines below too.
        </p>
      )}
      {missed && <p class="problem">{missed}</p>}
      {people.length > 0 && (
        <ul class="people">
          {people.map((person, i) => (
            <li key={`${person.amount.sheet}${cellName(person.amount)}`} class={person.isPaid ? '' : 'off'}>
              <input
                type="checkbox"
                checked={person.isPaid}
                aria-label={`Pay ${person.name}`}
                onChange={(event) => edit(i, { isPaid: event.currentTarget.checked })}
              />
              <input
                value={person.name}
                maxLength={80}
                aria-label="Name"
                onInput={(event) => edit(i, { name: event.currentTarget.value })}
              />
              <small>
                <b>{amountOf(person.amount)}</b> {cellName(person.amount)}
              </small>
            </li>
          ))}
        </ul>
      )}
      {!firstName && people.length > 0 && (
        <p class="hint">
          You can correct the names. Untick the totals. Someone is missing? Click their name, then their
          amount.
        </p>
      )}
      {!firstName && still.length > 0 && (
        <p class="hint">
          {still.map(({ amount }) => cellName(amount)).join(', ')} {still.length === 1 ? 'does' : 'do'} not
          change with the money that comes in. Wrong column? Start this step again.
        </p>
      )}
      {isLong && <p class="problem">A contract pays 40 people at most.</p>}
      <div class="actions">
        <button
          class="main"
          disabled={count === 0 || isLong || paidPeople(draft).some(({ name }) => !name.trim())}
          onClick={() => move(1)}
        >
          Next
        </button>
        <button onClick={() => (people.length > 0 ? change({ people: [] }) : move(-1))}>
          {people.length > 0 ? 'Start this step again' : 'Back'}
        </button>
      </div>
    </>
  );
}

const HABITS = [
  { habit: 'total', words: 'I add it to the number that is there' },
  { habit: 'replace', words: 'I type it over the last one' },
  { habit: 'new', words: 'I write it somewhere else: a new row, a new column, a new file' },
] as const;

function HabitQuestion({ old, grid, draft, change, missed, move }: Question) {
  const income = draft.income!;
  const amount = Math.abs(Number(cellAt(grid, income)?.value)) || 10_000;
  const test = useMemo(
    () => (draft.habit === 'replace' ? oneByOne(old, fileOf(draft), planOf(draft), `${amount}`) : null),
    [old, draft.habit, draft.fixes, draft.people, amount],
  );
  const people = paidPeople(draft);
  return (
    <>
      <h2>When the next payment comes, what do you do with {cellName(income)}?</h2>
      <fieldset class="options">
        {HABITS.map(({ habit, words }) => (
          <label key={habit}>
            <input
              type="radio"
              name="habit"
              checked={draft.habit === habit}
              onChange={() => change({ habit, fixes: habit === 'replace' ? draft.fixes : [], hasPast: null })}
            />
            {words}
          </label>
        ))}
      </fieldset>
      {draft.habit === 'total' && (
        <p>The contract works the same way: it counts from the beginning, and pays what is missing.</p>
      )}
      {draft.habit === 'new' && (
        <p>
          The contract will add every payment to {cellName(income)}. Your sheet then shares the sum, so
          nothing has to be copied again.
        </p>
      )}
      {test && (
        <>
          <p>
            {test.agree
              ? `Your sheet gives the same for one payment of ${formatNumber(test.twice)} as for two of ${formatNumber(`${amount}`)}. It can count from the beginning.`
              : 'Your sheet shares one payment at a time. If a cost is paid back first, the next payment would pay it back again.'}
          </p>
          <table class="effects twice">
            <thead>
              <tr>
                <th />
                <td>
                  {formatNumber(`${amount}`)} twice, <br />
                  one by one
                </td>
                <td>
                  {formatNumber(test.twice)} <br />
                  in the contract
                </td>
              </tr>
            </thead>
            <tbody>
              {test.rows.map(({ separate, together }, i) => (
                <tr key={i}>
                  <th>{people[i].name}</th>
                  <td class={separate === together ? '' : 'less'}>{formatAmount(fromCents(separate))}</td>
                  <td>{formatAmount(fromCents(together))}</td>
                </tr>
              ))}
            </tbody>
          </table>
          <p>
            Do you also update another cell after each payment, such as “already paid back”? Click it in the
            sheet.
          </p>
          {missed && <p class="problem">{missed}</p>}
          {draft.fixes.map((fix, i) => (
            <label key={cellName(fix)} class="field">
              {cellName(fix)} at the very beginning
              <input
                value={fix.text}
                inputMode="decimal"
                onInput={(event) => {
                  const text = event.currentTarget.value;
                  change({ fixes: draft.fixes.map((one, other) => (other === i ? { ...one, text } : one)) });
                }}
              />
            </label>
          ))}
        </>
      )}
      <div class="actions">
        <button class="main" disabled={!draft.habit} onClick={() => move(1)}>
          {test && !test.agree ? 'The contract’s column is right' : 'Next'}
        </button>
        <button onClick={() => move(-1)}>Back</button>
      </div>
    </>
  );
}

function Past({ old, grid, file, draft, change, move }: Question) {
  const now = cellAt(grid, draft.income!)?.value ?? '0';
  const inCell = Number(now) > 0 ? now : '';
  const people = paidPeople(draft);
  // What the sheet gives when the contract has received nothing.
  const start = useMemo(() => {
    const plan = { ...planOf(draft), before: undefined };
    const lines = plan.lines.map((line) => ({ ...line, paid: undefined }));
    return old.tryOut(file, { ...plan, lines }, [draft.hasPast ? plain(draft.past) || '0' : '0'])[0];
  }, [old, file, draft]);
  const leftover = draft.hasPast === false && start.some((value) => cents(value) !== 0n);
  // Older payments sit in other cells: only the one that follows the money can change here.
  const isEditable = draft.habit === 'replace';
  const tooLittle = (i: number) =>
    draft.hasPast && people[i].paid !== '' && cents(plain(people[i].paid)) < cents(start[i]);
  // What is not an amount comes first: “abc” is not a debt.
  const typed = [...(draft.hasPast && isEditable ? [draft.past] : []), ...people.map(({ paid }) => paid)];
  const unread = draft.hasPast ? typed.map(wrongAmount).find(Boolean) : undefined;
  const debt = !unread && people.some((_, i) => tooLittle(i));
  const setPaid = (amount: Position, paid: string) =>
    change({ people: draft.people.map((one) => (isSame(one.amount, amount) ? { ...one, paid } : one)) });
  return (
    <>
      <h2>Did you already share money with this sheet?</h2>
      <fieldset class="options">
        <label>
          <input
            type="radio"
            name="past"
            checked={draft.hasPast === true}
            onChange={() => change({ hasPast: true, past: draft.past || inCell || '0' })}
          />
          Yes. The contract takes over from here
        </label>
        <label>
          <input
            type="radio"
            name="past"
            checked={draft.hasPast === false}
            onChange={() => change({ hasPast: false })}
          />
          No. The contract starts from zero
        </label>
      </fieldset>
      {draft.hasPast && isEditable && (
        <label class="field">
          Everything that came in before the contract
          <input
            id="past"
            inputMode="decimal"
            value={draft.past}
            onInput={(event) => change({ past: event.currentTarget.value })}
          />
        </label>
      )}
      {draft.hasPast && (
        <>
          <p>
            The contract only pays the money it receives itself. So it starts from what each person already
            got:
          </p>
          <ul class="people paid">
            {people.map((person, i) => (
              <li key={i}>
                <span>{person.name}</span>
                <input
                  inputMode="decimal"
                  aria-label={`Already paid to ${person.name}`}
                  aria-invalid={tooLittle(i) || Boolean(wrongAmount(person.paid)) || undefined}
                  value={person.paid}
                  placeholder={formatAmount(fromCents(cents(start[i])))}
                  onInput={(event) => setPaid(person.amount, event.currentTarget.value)}
                />
              </li>
            ))}
          </ul>
          <p class="hint">
            In grey, what the sheet gives until today. Type another amount if someone got more, such as an
            advance.
          </p>
          {unread && <p class="problem">{unread}</p>}
          {debt && (
            <p class="problem">
              You still owe this person money from before. Pay it first: the contract never received it.
            </p>
          )}
        </>
      )}
      {leftover && (
        <p class="problem">
          Without any new money, the sheet already gives amounts to{' '}
          {people.length === 1 ? 'this person' : 'people'}: older payments are written in it. Choose “Yes”.
        </p>
      )}
      <div class="actions">
        <button
          class="main"
          disabled={
            draft.hasPast === null ||
            leftover ||
            debt ||
            Boolean(unread) ||
            (draft.hasPast && !plain(draft.past))
          }
          onClick={() => move(1)}
        >
          Next
        </button>
        <button onClick={() => move(-1)}>Back</button>
      </div>
    </>
  );
}
