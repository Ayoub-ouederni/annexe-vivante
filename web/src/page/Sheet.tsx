// The spreadsheet, as the contract reads it: raw values, no colours or formats from the file.

import type { ComponentChildren } from 'preact';
import { useEffect, useMemo, useRef, useState } from 'preact/hooks';
import { formatNumber } from '../lib/amounts';
import { cellName, columnName, locate, type Position } from '../lib/cells';
import type { Cell, Change, Grid, Reading, Refusal } from '../lib/engine';
import { pencilNote } from '../lib/reasons';

const MOST_ROWS = 400;
/** Empty rows in a row, above which they are not all drawn. */
const MOST_EMPTY = 3;
/** Widths of the first column and of the margin, in pixels. */
const NUMBERS = 38;
const MARGIN = 124;
/** The widest a column can be. On a phone, long labels take two lines instead. */
const WIDEST = { computer: 280, phone: 132 };
const PHONE = matchMedia('(max-width: 640px)');

interface Props {
  reading: Reading;
  selected: Position | null;
  onSelect?: (at: Position) => void;
  changes?: Change[];
  refusal?: Refusal;
  /** What the contract writes in the margin, next to the line of a payee. */
  margin?: (line: number) => ComponentChildren;
  marginTitle?: string;
  /** A class for some cells, such as those chosen by the visitor. */
  markOf?: (at: Position) => string | undefined;
}

type Kind = 'title' | 'section' | 'head' | 'total' | 'due' | 'typed' | 'formula' | 'address' | 'text';

const ARROWS: Record<string, { row: number; column: number }> = {
  ArrowUp: { row: -1, column: 0 },
  ArrowDown: { row: 1, column: 0 },
  ArrowLeft: { row: 0, column: -1 },
  ArrowRight: { row: 0, column: 1 },
};

const key = (row: number, column: number) => `${row}:${column}`;
const same = (a: Position | null, b: Position) =>
  a?.sheet === b.sheet && a.row === b.row && a.column === b.column;

/** The value, as it is shown. */
function written(cell: Cell, kind: Kind | undefined): string {
  if (kind === 'address') return `${cell.value.slice(0, 5)}…${cell.value.slice(-5)}`;
  if (cell.shown) return cell.shown;
  return cell.kind === 'number' ? formatNumber(cell.value) : cell.value;
}

interface Classified {
  cells: Cell[];
  at: Map<string, Cell>;
  kinds: Map<string, Kind>;
}

/** What a cell is for the contract. Its look in the file is ignored on purpose. */
function classify(reading: Reading, sheet: number): Classified {
  const grid = reading.grid!;
  const cells = grid.cells.filter((cell) => cell.sheet === sheet);
  const at = new Map(cells.map((cell) => [key(cell.row, cell.column), cell]));
  const kinds = new Map<string, Kind>();
  const heads = new Set<number>();
  for (const cell of cells) {
    if (cell.kind === 'text' && /^\W*due\W*to\W*date\W*$/i.test(cell.value)) heads.add(cell.row);
  }
  cells.forEach((cell, i) => {
    const alone = !cells.some((other) => other.row === cell.row && other.column > cell.column);
    const first = !cells.some((other) => other.row === cell.row && other.column < cell.column);
    let kind: Kind = 'text';
    if (heads.has(cell.row)) kind = 'head';
    else if (cell.formula) kind = 'formula';
    else if (cell.kind === 'number') kind = 'typed';
    else if (/^[GC][A-Z2-7]{55}$/.test(cell.value)) kind = 'address';
    else if (i === 0) kind = 'title';
    else if (alone && first && cell.value.length < 30) kind = 'section';
    kinds.set(key(cell.row, cell.column), kind);
  });
  for (const line of reading.schedule?.payees ?? []) {
    const due = locate(grid, line.due);
    if (due?.sheet === sheet) kinds.set(key(due.row, due.column), 'due');
  }
  const total = reading.schedule && locate(grid, reading.schedule.totalAt);
  if (total?.sheet === sheet) kinds.set(key(total.row, total.column), 'total');
  return { cells, at, kinds };
}

const FONT = "'Sofia Sans', system-ui";
const canvas = document.createElement('canvas').getContext('2d')!;

/** Room a cell needs, in pixels, with its margins and its tick. */
function widthOf(cell: Cell, kind: Kind | undefined): number {
  canvas.font = `${kind === 'due' || kind === 'head' ? 700 : 450} 15.5px ${FONT}`;
  return canvas.measureText(written(cell, kind)).width + (cell.formula ? 40 : 19);
}

/** Columns wide enough for the values that cannot run over the next cell. */
function widths({ cells, at, kinds }: Classified, columns: number, widest: number): number[] {
  const wide = Array.from({ length: columns }, () => 68);
  for (const cell of cells) {
    const free = cell.kind === 'text' && !at.has(key(cell.row, cell.column + 1));
    const kind = kinds.get(key(cell.row, cell.column));
    if (free && kind !== 'address' && kind !== 'head') continue;
    wide[cell.column - 1] = Math.max(wide[cell.column - 1], Math.min(widest, widthOf(cell, kind)));
  }
  return wide;
}

/** The empty cells that a note can run over, before the next one that holds something. */
function roomFor(cell: Cell, at: Map<string, Cell>, wide: number[]): string | undefined {
  let room = wide[cell.column - 1] - 8;
  for (let column = cell.column + 1; column <= wide.length; column++) {
    if (at.has(key(cell.row, column))) return `${room}px`;
    room += wide[column - 1];
  }
  return undefined;
}

/** What the last column lacks to show the notes that run over the empty cells next to them. */
function lacking({ cells, at }: Classified, wide: number[]): number {
  const notes = cells.filter((cell) => cell.kind === 'text' && !at.has(key(cell.row, cell.column + 1)));
  const sum = (from: number) => wide.slice(from - 1).reduce((total, width) => total + width, 0);
  return Math.max(0, ...notes.map((cell) => widthOf(cell, 'text') - sum(cell.column)));
}

/** Rows to draw: long empty stretches become one. */
function rowsOf(cells: Cell[]): (number | 'gap')[] {
  const rows: (number | 'gap')[] = [];
  let next = 1;
  for (const row of [...new Set(cells.map((cell) => cell.row))].sort((a, b) => a - b)) {
    if (row - next > MOST_EMPTY) rows.push('gap');
    else for (; next < row; next++) rows.push(next);
    rows.push(row);
    next = row + 1;
    if (rows.length > MOST_ROWS) return rows;
  }
  return rows;
}

/** How many formulas separate a cell from the total: the order in which it lights up. */
function depths(cells: Cell[]): Map<string, number> {
  const at = new Map(cells.map((cell) => [cellName(cell), cell]));
  const found = new Map<string, number>();
  const depth = (cell: Cell, path: number): number => {
    if (!cell.formula || path > 20) return 0;
    const name = cellName(cell);
    if (!found.has(name)) {
      const sources = (cell.formula.match(/\$?[A-Z]{1,3}\$?\d+/g) ?? []).map((source) =>
        at.get(source.replace(/\$/g, '')),
      );
      found.set(name, 1 + Math.max(0, ...sources.map((source) => (source ? depth(source, path + 1) : 0))));
    }
    return found.get(name)!;
  };
  if (cells.length < 600) cells.forEach((cell) => depth(cell, 0));
  return found;
}

/** Beside a changed cell. What is long is only shown beside the sheet. */
function noteFor({ before }: Change): string {
  if (!before) return 'new';
  return before.length > 12 ? 'changed' : `was ${formatNumber(before)}`;
}

/** Red pencil around a cell. */
const Ring = () => (
  <svg class="ring" viewBox="0 0 100 40" preserveAspectRatio="none" aria-hidden="true">
    <path d="M57 3C28 1 5 8 4 20c-1 12 25 17 50 16 27-1 43-8 42-18C95 7 70 2 40 5" />
  </svg>
);

const Tick = () => (
  <svg class="tick" viewBox="0 0 12 12" aria-hidden="true">
    <path d="M2 7l3 3 5-8" />
  </svg>
);

/** One tab for each sheet of the file, when there are several. */
export function SheetTabs(props: { sheets: string[]; shown: number; onShow: (sheet: number) => void }) {
  const { sheets, shown, onShow } = props;
  if (sheets.length < 2) return null;
  return (
    <div class="tabs sheets" role="tablist" aria-label="Sheets of the file">
      {sheets.map((name, sheet) => (
        <button key={sheet} role="tab" aria-selected={sheet === shown} onClick={() => onShow(sheet)}>
          {name}
        </button>
      ))}
    </div>
  );
}

export function Sheet(props: Props) {
  const { reading, selected, onSelect, changes = [], refusal, margin, marginTitle, markOf } = props;
  const grid = reading.grid as Grid;
  const sheet = selected?.sheet ?? 0;
  const all = useMemo(() => classify(reading, sheet), [reading, sheet]);
  const { cells, at, kinds } = all;
  const columns = Math.max(4, ...cells.map((cell) => cell.column));
  const [ready, setReady] = useState(false);
  useEffect(() => void document.fonts.load(`16px ${FONT}`).then(() => setReady(true)), []);
  const [phone, setPhone] = useState(PHONE.matches);
  useEffect(() => {
    const update = () => setPhone(PHONE.matches);
    PHONE.addEventListener('change', update);
    return () => PHONE.removeEventListener('change', update);
  }, []);
  const widest = phone ? WIDEST.phone : WIDEST.computer;
  const wide = useMemo(() => widths(all, columns, widest), [all, columns, widest, ready]);
  const spare = useMemo(() => lacking(all, wide), [all, wide]);
  const taken = NUMBERS + (margin ? MARGIN : 0) + wide.reduce((sum, width) => sum + width, 0);
  const order = useMemo(() => depths(cells), [cells]);

  const ringed = refusal && locate(grid, refusal);
  const changed = new Map(
    changes.flatMap((change) => {
      const place = locate(grid, change);
      return place?.sheet === sheet ? [[key(place.row, place.column), change] as const] : [];
    }),
  );
  const lines = new Map(
    (reading.schedule?.payees ?? []).flatMap((payee, i) => {
      const due = locate(grid, payee.due);
      return due?.sheet === sheet ? [[due.row, i] as const] : [];
    }),
  );

  // Cells whose value is new light up, in the order of the calculation.
  const before = useRef(new Map<string, string>());
  const fresh = new Set<string>();
  for (const cell of cells) {
    const old = before.current.get(cellName(cell));
    if (old !== undefined && old !== cell.value) fresh.add(cellName(cell));
  }
  useEffect(() => {
    before.current = new Map(cells.map((cell) => [cellName(cell), cell.value]));
  }, [cells]);

  // On a small screen, what the contract talks about may be out of sight.
  const box = useRef<HTMLDivElement>(null);
  const pointed = refusal || changes.length > 0 ? selected && cellName(selected) : null;
  useEffect(() => {
    const cell = pointed && box.current?.querySelector<HTMLTableCellElement>('td.selected');
    if (!cell) return;
    const { scrollLeft: left, clientWidth: seen } = box.current!;
    const { left: at, width } = cell.getBoundingClientRect();
    const from = at - box.current!.getBoundingClientRect().left + left;
    // On a phone, the first column stays in place.
    const fixed = PHONE.matches ? NUMBERS + wide[0] : 0;
    if (cell.cellIndex === 1 || (from >= left + fixed && from + width <= left + seen)) return;
    box.current!.scrollTo({ left: from - Math.max(fixed, seen / 3) });
  }, [pointed]);

  const rows = useMemo(() => rowsOf(cells), [cells]);
  const onKeyDown = (event: KeyboardEvent) => {
    const step = ARROWS[event.key];
    if (!step || !selected) return;
    event.preventDefault();
    const row = Math.max(1, selected.row + step.row);
    const column = Math.min(columns, Math.max(1, selected.column + step.column));
    onSelect?.({ sheet, row, column });
  };
  return (
    <div
      class="grid"
      ref={box}
      onKeyDown={onKeyDown}
      onScroll={({ currentTarget: grid }) => grid.toggleAttribute('data-moved', grid.scrollLeft > 0)}
      tabIndex={0}
      role="region"
      aria-label="The spreadsheet"
    >
      <table>
        <colgroup>
          <col style={{ width: `${NUMBERS}px` }} />
          {wide.map((width, i) => (
            <col
              key={i}
              style={{
                width:
                  i < columns - 1
                    ? `${width}px`
                    : `calc(${width}px + clamp(0px, 100cqw - ${taken}px, ${Math.max(0, spare - (margin ? MARGIN : 0))}px))`,
              }}
            />
          ))}
          {margin && <col style={{ width: `${MARGIN}px` }} />}
        </colgroup>
        <thead>
          <tr>
            <th />
            {wide.map((_, i) => (
              <th key={i} class={selected?.column === i + 1 ? 'on' : ''}>
                {columnName(i + 1)}
              </th>
            ))}
            {margin && <th class="margin">{marginTitle}</th>}
          </tr>
        </thead>
        <tbody>
          {rows.map((row, index) =>
            row === 'gap' ? (
              <tr key={`gap${index}`} class="gap">
                <th>⋮</th>
                <td colSpan={columns + (margin ? 1 : 0)} />
              </tr>
            ) : (
              <tr key={row}>
                <th class={selected?.row === row ? 'on' : ''}>{row}</th>
                {wide.map((_, i) => {
                  const place = { sheet, row, column: i + 1 };
                  const cell = at.get(key(row, i + 1));
                  const change = changed.get(key(row, i + 1));
                  const wrong = ringed && same(ringed, place);
                  const name = cellName(place);
                  const lit = fresh.has(name);
                  const classes = [
                    cell && kinds.get(key(row, i + 1)),
                    cell && cell.kind !== 'text' && 'figure',
                    cell && at.has(key(row, i + 2)) && 'short',
                    same(selected, place) && 'selected',
                    change && 'changed',
                    lit && 'fresh',
                    wrong && 'wrong',
                    markOf?.(place),
                  ];
                  return (
                    <td
                      key={i}
                      class={classes.filter(Boolean).join(' ')}
                      style={lit ? { '--turn': order.get(name) ?? 0 } : undefined}
                      title={cell && cell.value.length > 20 ? cell.value : undefined}
                      onClick={onSelect && (() => onSelect(place))}
                    >
                      {cell && (
                        <span
                          class="value"
                          key={lit ? cell.value : ''}
                          style={cell.kind === 'text' ? { maxWidth: roomFor(cell, at, wide) } : undefined}
                        >
                          {written(cell, kinds.get(key(row, i + 1)))}
                        </span>
                      )}
                      {cell?.formula && !refusal && <Tick />}
                      {wrong && <Ring />}
                      {wrong && <span class="pencil">{pencilNote(refusal!)}</span>}
                      {change && !wrong && <span class="pencil">{noteFor(change)}</span>}
                    </td>
                  );
                })}
                {margin && <td class="margin">{lines.has(row) && margin(lines.get(row)!)}</td>}
              </tr>
            ),
          )}
        </tbody>
      </table>
    </div>
  );
}
