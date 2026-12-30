// A workbook that was not made for the contract, and what its owner says about it.
//
// The work is done by a second engine, crates/engine-web/src/old. It reads what the contract
// refuses. The engine of the contract always has the last word.

import type { Position } from './cells';
import type { Cell, Engine, Refusal } from './engine';
import { Wasm } from './wasm';

export interface OldCell extends Cell {
  cell: string;
  look?: 'percent' | 'date';
  /** Why the contract could not calculate this cell. */
  strange?: string;
}

export interface OldGrid {
  sheets: string[];
  /** For each sheet. */
  hidden: boolean[];
  from1904: boolean;
  cells: OldCell[];
}

export interface Source extends Position {
  cell: string;
  value: string;
  /** The nearest words on its left, and above it. */
  onRow: string;
  above: string;
}

export interface Trace {
  /** Whether the cell is calculated. */
  formula: boolean;
  /** The typed cells behind it, or the cell itself. */
  typed: Source[];
  /** What changes with it. */
  follow: (Position & { cell: string })[];
}

export interface PlanLine extends Position {
  name: string;
  /** Empty when it is not known yet: the contract refuses the file until it is there. */
  address: string;
  /** What this person already got elsewhere, when it is not what the sheet says. */
  paid?: string;
}

/** What the owner chose. Amounts are written as in the file: `1234.5`. */
export interface Plan {
  title: string;
  /** The name of the old file. */
  source: string;
  /** The typed cell that follows the money. */
  income: Position;
  /** What came in and was shared before the contract. */
  before?: string;
  /** Typed cells that take another value. */
  fixes: (Position & { text: string })[];
  lines: PlanLine[];
  compact?: boolean;
}

interface OldPlace {
  sheet: string;
  cell: string;
}

/** Everything that is not as it was. */
export interface Report {
  problems: Refusal[];
  /** Formulas that became the number they gave. `used`: a payment is made from it. */
  frozen: (OldPlace & { reason: string; value: string; used: boolean })[];
  /** What was hidden and now shows. */
  shown: { kind: 'sheet' | 'row' | 'column' | 'merged'; sheet: string; what: string }[];
  /** Sheets that no payment depends on. */
  leftOut: string[];
  reworded: OldPlace[];
  lost: ('macros' | 'links' | 'extras')[];
  cellsLeftOut: number;
  before: string[];
}

export interface Prepared {
  report: Report;
  /** Absent when something is in the way: see `problems` of the report, then `refused`. */
  file?: Uint8Array;
  /** What the contract says about the new file. */
  refused?: Refusal;
  /** Only the cells that decide the payments were kept, because the whole file was too large. */
  compact: boolean;
}

const TOO_LARGE = ['file_too_large', 'too_many_cells', 'too_much_work'];

const clean = (text: string) => text.replace(/[\t\n\r]+/g, ' ').trim();
const place = ({ sheet, row, column }: Position) => `${sheet}\t${row}\t${column}`;

function write(plan: Plan): string {
  return [
    `title\t${clean(plan.title)}`,
    `source\t${clean(plan.source)}`,
    `income\t${place(plan.income)}`,
    ...(plan.before === undefined ? [] : [`before\t${plan.before}`]),
    ...(plan.compact ? ['compact'] : []),
    ...plan.fixes.map((fix) => `fix\t${place(fix)}\t${clean(fix.text)}`),
    ...plan.lines.map((line) =>
      ['line', place(line), clean(line.address), line.paid ?? '', clean(line.name)].join('\t'),
    ),
  ].join('\n');
}

const DAY = 86_400_000;

/** A date or a percentage, as the spreadsheet shows it. */
function asShown({ kind, look, value }: OldCell, from1904: boolean): string | undefined {
  if (kind !== 'number' || !look) return undefined;
  if (look === 'percent') return `${Number((Number(value) * 100).toPrecision(12))}%`;
  const start = from1904 ? Date.UTC(1904, 0, 1) : Date.UTC(1899, 11, 30);
  return new Date(start + Number(value) * DAY).toLocaleDateString('en-GB', { timeZone: 'UTC' });
}

export class OldReader extends Wasm {
  static async load(wasm: BufferSource): Promise<OldReader> {
    return new OldReader(await Wasm.open(wasm));
  }

  grid(file: Uint8Array): OldGrid | { refused: Refusal } {
    const grid = this.ask<OldGrid | { refused: Refusal }>('old_grid', file)!;
    if ('refused' in grid) return grid;
    return { ...grid, cells: grid.cells.map((cell) => ({ ...cell, shown: asShown(cell, grid.from1904) })) };
  }

  trace(file: Uint8Array, at: Position): Trace {
    return this.ask<Trace>('old_trace', file, place(at))!;
  }

  /** What the old sheet gives to each line, for several totals received by the contract. */
  tryOut(file: Uint8Array, plan: Plan, totals: string[]): string[][] {
    return this.ask<string[][]>('old_try', file, write(plan), totals.join('\t')) ?? [];
  }

  /** The new file, and what the contract says about it. */
  prepare(engine: Engine, file: Uint8Array, plan: Plan): Prepared {
    for (const compact of plan.compact ? [true] : [false, true]) {
      const text = write({ ...plan, compact });
      const report = this.ask<Report>('old_report', file, text)!;
      const made = this.call('old_adopt', file, text);
      if (!made) return { report, compact };
      const { refused } = engine.read(made);
      if (compact || !refused || !TOO_LARGE.includes(refused.reason)) {
        return { report, file: made, refused, compact };
      }
    }
    throw new Error('unreachable');
  }

  /** Every reason to refuse a file, not only the first. Empty if the contract accepts it. */
  problems(engine: Engine, file: Uint8Array): Refusal[] {
    const found = this.ask<Refusal[]>('problems', file) ?? [];
    const { refused } = engine.read(file);
    if (!refused) return [];
    const same = (one: Refusal) =>
      one.reason === refused.reason && (!refused.cell || one.cell === refused.cell);
    return found.some(same) ? found : [refused, ...found];
  }
}
