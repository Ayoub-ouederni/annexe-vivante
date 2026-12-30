// The new file, next to what the old one gave, and everything that is not as it was.

import { useMemo, useState } from 'preact/hooks';
import { formatAmount, formatNumber, ONE, parseAmount } from '../lib/amounts';
import { cellName, locate, type Position } from '../lib/cells';
import { cellAt, cents, fromCents, paidPeople, plain, planOf, standIns, type Draft } from '../lib/draft';
import type { Reading, Refusal } from '../lib/engine';
import type { OldGrid, OldReader, Prepared } from '../lib/old';
import { reasonText } from '../lib/reasons';
import { Where } from './Adopt';
import { Sheet, SheetTabs } from './Sheet';
import { download, fileName, type World } from './world';

interface Props {
  world: World;
  old: OldReader;
  /** The old file, as it shows. */
  reading: Reading;
  file: Uint8Array;
  draft: Draft;
  change: (changes: Partial<Draft>) => void;
  onBack: () => void;
  onNext: () => void;
}

/** Three amounts that speak to the owner: near what the cell holds now, and much more. */
function someTotals(value: string | undefined): string[] {
  const now = Math.abs(Number(value)) || 10_000;
  const scale = 10 ** Math.floor(Math.log10(now));
  const round = Math.max(1, Math.round(now / scale) * scale);
  return [round, round * 3, round * 10].map((total) => formatNumber(`${total}`));
}

const unitsOf = (text: string) => (plain(text) ? (parseAmount(plain(text)) ?? 0n) : null);
/** The sheet and the contract round in their own way: a gap under a cent is no gap. */
const isClose = (a: bigint, b: bigint) => (a > b ? a - b : b - a) <= ONE / 100n;

export function Result({ world, old, reading, file, draft, change, onBack, onNext }: Props) {
  const { engine } = world;
  const people = paidPeople(draft);
  const plan = useMemo(() => planOf(draft, standIns(people.length)), [draft]);
  const made = useMemo(() => old.prepare(engine, file, plan), [old, engine, file, plan]);
  const [totals, setTotals] = useState(() =>
    someTotals(cellAt(reading.grid as OldGrid, draft.income!)?.value),
  );
  const [isRead, setIsRead] = useState(false);
  const [shown, setShown] = useState(0);
  const [selected, setSelected] = useState<Position | null>(null);

  const before = useMemo(
    () =>
      old.tryOut(
        file,
        plan,
        totals.map((total) => plain(total) || '0'),
      ),
    [plan, totals],
  );
  const after = useMemo(
    () => totals.map((total) => (made.file ? engine.dues(made.file, unitsOf(total) ?? 0n) : null)),
    [made, totals],
  );
  const problems =
    made.report.problems.length > 0 ? made.report.problems : made.refused ? [made.refused] : [];
  const newReading = useMemo(() => {
    const read = made.file && engine.read(made.file);
    if (!read?.grid) return;
    // Nobody was asked yet: an address that belongs to nobody must not look like one of theirs.
    const borrowed = standIns(people.length);
    const cells = read.grid.cells.map((cell) =>
      borrowed.includes(cell.value) ? { ...cell, value: 'Asked in the next step' } : cell,
    );
    return { ...read, grid: { ...read.grid, cells } };
  }, [engine, made]);
  const agrees = totals.every((_, i) =>
    people.every((_, line) => {
      const share = after[i]?.[line]?.due;
      return share !== undefined && isClose(share, fromCents(cents(before[i]?.[line] ?? '')));
    }),
  );

  // What the sheet takes away without giving it to anybody, such as the fee of a distributor.
  const left = totals.map((total, i) => {
    const shares = after[i]?.reduce((sum, { due }) => sum + due, 0n) ?? 0n;
    return (unitsOf(total) ?? 0n) - shares;
  });
  const unshared = left.findIndex((rest) => rest >= ONE);

  return (
    <section class="desk create adopt">
      <div>
        <div class="paper compare">
          <h2>{draft.hasPast ? 'What each person gets from the new money' : 'What each person gets'}</h2>
          <div class="amounts" tabIndex={0} role="region" aria-label="What each person gets">
            <table>
              <thead>
                <tr>
                  <th scope="col">If the contract receives</th>
                  {totals.map((total, i) => (
                    <th key={i} colSpan={2}>
                      <input
                        value={total}
                        inputMode="decimal"
                        aria-label={`Amount ${i + 1}`}
                        size={9}
                        onInput={(event) => {
                          const text = event.currentTarget.value;
                          setTotals(totals.map((one, other) => (other === i ? text : one)));
                        }}
                      />
                    </th>
                  ))}
                </tr>
                <tr>
                  <td />
                  {totals.map((_, i) => [
                    <td key={`${i}b`}>Your sheet</td>,
                    <td key={`${i}a`} class="new">
                      The contract
                    </td>,
                  ])}
                </tr>
              </thead>
              <tbody>
                {people.map((person, line) => (
                  <tr key={line}>
                    <th scope="row">{person.name}</th>
                    {totals.map((_, i) => {
                      const share = after[i]?.[line]?.due;
                      const sheet = before[i]?.[line] ?? '';
                      const same = share !== undefined && isClose(share, fromCents(cents(sheet)));
                      return [
                        <td key={`${i}b`}>
                          {Number.isFinite(Number(sheet)) ? formatAmount(fromCents(cents(sheet))) : sheet}
                        </td>,
                        <td key={`${i}a`} class={same ? 'new' : 'new less'}>
                          {share === undefined ? '' : formatAmount(share)}
                        </td>,
                      ];
                    })}
                  </tr>
                ))}
                {unshared >= 0 && (
                  <tr class="nobody">
                    <th scope="row">Nobody</th>
                    {left.map((rest, i) => [
                      <td key={`${i}b`} />,
                      <td key={`${i}a`} class="new less">
                        {formatAmount(rest)}
                      </td>,
                    ])}
                  </tr>
                )}
              </tbody>
            </table>
          </div>
        </div>
        {newReading?.grid && (
          <div class="paper">
            <Sheet
              reading={newReading}
              selected={selected ?? { sheet: shown, row: 0, column: 0 }}
              onSelect={setSelected}
              refusal={made.refused}
            />
            <SheetTabs
              sheets={newReading.grid.sheets}
              shown={shown}
              onShow={(sheet) => {
                setShown(sheet);
                setSelected(null);
              }}
            />
          </div>
        )}
      </div>
      <aside class="rail">
        <Where step="result" />
        {problems.length > 0 ? (
          <Problems problems={problems} reading={reading} />
        ) : (
          <>
            <h2>{agrees ? 'Your file is ready, and it pays the same' : 'Check the amounts in red'}</h2>
            <label class="field">
              Name of the project
              <input
                id="title"
                value={draft.title}
                maxLength={100}
                onInput={(event) => change({ title: event.currentTarget.value })}
              />
            </label>
            {unshared >= 0 && (
              <div class="unshared">
                <h3>{formatAmount(left[unshared])} would go to nobody</h3>
                <p>
                  Of {totals[unshared]}, your sheet takes this away without saying who gets it. A fee for
                  someone? It would stay in the contract. To pay them too, give them a line in your
                  spreadsheet and take the file again.
                </p>
              </div>
            )}
            <h3>What changes in your file</h3>
            <Changes {...{ draft, reading, made }} />
            <label class="confirm">
              <input
                type="checkbox"
                checked={isRead}
                onChange={(event) => setIsRead(event.currentTarget.checked)}
              />
              I have read this. I know that everyone will be able to see this file and its amounts.
            </label>
          </>
        )}
        <div class="actions">
          {problems.length === 0 && (
            <button class="main" disabled={!isRead || !draft.title.trim()} onClick={onNext}>
              Next
            </button>
          )}
          <button onClick={onBack}>Back</button>
        </div>
        {made.file && problems.length === 0 && (
          <p>
            <button
              class="link"
              onClick={() =>
                download(
                  old.prepare(engine, file, planOf(draft)).file!,
                  `${fileName(draft.title)}-schedule.xlsx`,
                )
              }
            >
              Download the new file
            </button>
          </p>
        )}
      </aside>
    </section>
  );
}

function Problems({ problems, reading }: { problems: Refusal[]; reading: Reading }) {
  return (
    <>
      <h2>Something in the file is in the way</h2>
      <ul class="reasons">
        {problems.slice(0, 12).map((one, i) => (
          <li key={i} class="reason">
            {one.cell && <b>{one.cell}</b>}
            <p>
              {reasonText(one)}
              {one.sheet && (reading.grid?.sheets.length ?? 0) > 1 && <> Sheet “{one.sheet}”.</>}
            </p>
            {one.found && <code>{one.found}</code>}
          </li>
        ))}
      </ul>
      <p>
        Replace {problems.length === 1 ? 'it' : 'them'} in your spreadsheet, with a number you type or another
        formula. Then take the file again.
      </p>
    </>
  );
}

const WHY: Record<string, string> = {
  changes_by_itself: 'changes by itself',
  unknown_function: 'uses a function the contract does not know',
  unsupported_formula: 'uses something the contract does not know',
  linked_workbook: 'reads a sheet that is left out',
  too_much_work: 'does not follow the money',
  circular_formula: 'depends on itself',
  value_forged: 'holds a result that its formula does not give',
  number_out_of_range: 'holds a number that is too large',
};
const LOST = {
  macros: 'The programs (macros) stay in your old file.',
  links: 'The links to other workbooks stay in your old file.',
  extras: 'Pictures, charts and comments stay in your old file.',
};
const HIDDEN = { sheet: 'sheet', row: 'row', column: 'column', merged: 'cell' };

function Changes({ draft, reading, made }: { draft: Draft; reading: Reading; made: Prepared }) {
  const { report, compact } = made;
  const valueOf = (sheet: string, cell: string, value: string) => {
    const at = locate(reading.grid!, { sheet, cell });
    const found = at && cellAt(reading.grid as OldGrid, at);
    return found?.shown ?? formatNumber(value);
  };
  const several = reading.grid!.sheets.length > 1;
  const on = (sheet: string) => (several ? ` of “${sheet}”` : '');
  // What a payment is made from comes first.
  const frozen = [...report.frozen].sort((a, b) => Number(b.used) - Number(a.used));
  const said = compact ? frozen.filter(({ used }) => used) : frozen;
  return (
    <ul class="changes">
      <li>A new first sheet, “Live Schedule”: the total, the names, the amounts and the addresses.</li>
      <li>
        <b>{cellName(draft.income!)}</b> now reads the total of that sheet
        {draft.hasPast && plain(draft.past) !== '0' && (
          <>, added to the {formatNumber(plain(draft.past))} of before</>
        )}
        .
      </li>
      {draft.fixes.map((fix) => (
        <li key={cellName(fix)}>
          <b>{cellName(fix)}</b> becomes {fix.text || 'empty'}.
        </li>
      ))}
      {said.slice(0, 8).map((one) => (
        <li key={one.sheet + one.cell} class={one.used ? 'strong' : ''}>
          <b>{one.cell}</b>
          {on(one.sheet)} {WHY[one.reason] ?? 'cannot be calculated'}. It stays at{' '}
          {valueOf(one.sheet, one.cell, one.value) || 'nothing'}
          {one.used ? ', and payments are made from it.' : '. No payment depends on it.'}
        </li>
      ))}
      {said.length > 8 && <li>{said.length - 8} other cells keep their number the same way.</li>}
      {report.shown.slice(0, 6).map((one, i) => (
        <li key={i}>
          The hidden {HIDDEN[one.kind]} {one.what && <b>{one.what}</b>}
          {one.kind === 'sheet' ? `“${one.sheet}”` : on(one.sheet)} now shows: people sign what they see.
        </li>
      ))}
      {report.shown.length > 6 && <li>{report.shown.length - 6} other hidden places now show.</li>}
      {report.leftOut.length > 0 && (
        <li>
          Left out, because no payment depends on {report.leftOut.length === 1 ? 'it' : 'them'}:{' '}
          {report.leftOut.map((name) => `“${name}”`).join(', ')}.
        </li>
      )}
      {compact && (
        <li class="strong">
          The file is too large for the contract. Only the cells that decide the payments are kept, with the
          words next to them. {report.cellsLeftOut} others stay in your old file.
        </li>
      )}
      {report.reworded.length > 0 && (
        <li>A cell that said “Total received to date” now adds “in this sheet”.</li>
      )}
      {report.lost.map((one) => (
        <li key={one}>{LOST[one]}</li>
      ))}
    </ul>
  );
}
