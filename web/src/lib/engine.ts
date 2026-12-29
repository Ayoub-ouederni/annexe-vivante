// The engine of the contract, running here. See crates/engine-web.

export interface Refusal {
  /** Such as `value_forged`. The full list is in docs/REFUSALS.md. */
  reason: string;
  sheet: string;
  cell: string;
  found: string;
  expected: string;
}

export interface Place {
  sheet: string;
  cell: string;
}

export interface Cell {
  sheet: number;
  row: number;
  column: number;
  kind: 'number' | 'text' | 'bool' | 'error' | 'empty';
  value: string;
  formula?: string;
}

export interface Grid {
  sheets: string[];
  cells: Cell[];
}

export interface Line {
  name: string;
  address: string;
  due: Place;
  addressAt: Place;
}

export interface Reading {
  /** Absent when the file cannot even be opened. */
  grid?: Grid;
  refused?: Refusal;
  schedule?: {
    totalAt: Place;
    totalInFile: string;
    formulas: number;
    payees: Line[];
  };
}

export interface Share {
  name: string;
  address: string;
  due: bigint;
}

export interface Change extends Place {
  before: string;
  after: string;
}

export interface Effect {
  name: string;
  address: string;
  before: bigint;
  after: bigint;
}

export interface Comparison {
  changeCount: number;
  changes: Change[];
  mustSign: string[];
  effects: Effect[];
}

export interface ExplainedCell extends Place {
  label: string;
  value: string;
}

/** A piece of a formula: some text, and the cells behind it if it is a reference. */
export interface Piece {
  text: string;
  count?: number;
  cells?: ExplainedCell[];
}

export interface Explanation {
  typed: (ExplainedCell & { isTotal: boolean })[];
  steps: (ExplainedCell & { formula: string; pieces: Piece[] })[];
}

export interface Edit {
  sheet: number;
  row: number;
  column: number;
  /** As typed in a spreadsheet: `=A1*2`, `45%` or a text. */
  text: string;
  /** Changes the stored result and keeps the formula, as a cheater would. */
  forged?: boolean;
}

interface Exports {
  memory: WebAssembly.Memory;
  reset(): void;
  room(length: number): number;
  [name: string]: unknown;
}

type Argument = Uint8Array | string | number;

export class Engine {
  private constructor(private readonly exports: Exports) {}

  static async load(wasm: BufferSource): Promise<Engine> {
    const { instance } = await WebAssembly.instantiate(wasm, {});
    return new Engine(instance.exports as unknown as Exports);
  }

  /**
   * What the contract would read in a file, for the money it has received. If only this amount
   * is a problem, the schedule is there too.
   */
  read(file: Uint8Array, received = 0n): Reading {
    return this.ask<Reading>('read', file, `${received}`)!;
  }

  /** What each person must have received for some total. */
  dues(file: Uint8Array, total: bigint): Share[] | null {
    const shares = this.ask<{ name: string; address: string; due: string }[]>('dues', file, `${total}`);
    return shares && shares.map((share) => ({ ...share, due: BigInt(share.due) }));
  }

  /** What a new version changes. `null` if one of the files is refused. */
  compare(before: Uint8Array, after: Uint8Array, total: bigint): Comparison | null {
    type Raw = Omit<Comparison, 'effects'> & { effects: (Omit<Effect, 'before' | 'after'> & Change)[] };
    const found = this.ask<Raw>('compare', before, after, `${total}`);
    if (!found) return null;
    const effects = found.effects.map((effect) => ({
      name: effect.name,
      address: effect.address,
      before: BigInt(effect.before),
      after: BigInt(effect.after),
    }));
    return { ...found, effects };
  }

  /** Every step from the total to the amount of one line of the table. */
  explain(file: Uint8Array, line: number, total: bigint): Explanation | null {
    return this.ask<Explanation>('explain', file, line, `${total}`);
  }

  /** The file with some cells changed and everything calculated again. `null` if it cannot be edited here. */
  edit(file: Uint8Array, edits: Edit[]): Uint8Array | null {
    const clean = (text: string) => text.replace(/[\t\n\r]+/g, ' ');
    const lines = edits.map((edit) =>
      [edit.sheet, edit.row, edit.column, edit.forged ? 'forged' : 'typed', clean(edit.text)].join('\t'),
    );
    return this.call('edit', file, lines.join('\n'));
  }

  private ask<T>(name: string, ...values: Argument[]): T | null {
    const answer = this.call(name, ...values);
    return answer && (JSON.parse(new TextDecoder().decode(answer)) as T);
  }

  /** Copies the arguments into the engine, and the answer out of it. */
  private call(name: string, ...values: Argument[]): Uint8Array | null {
    const { memory, reset, room } = this.exports;
    reset();
    const flat: number[] = [];
    for (const value of values) {
      if (typeof value === 'number') {
        flat.push(value);
        continue;
      }
      const bytes = typeof value === 'string' ? new TextEncoder().encode(value) : value;
      const start = room(bytes.length);
      new Uint8Array(memory.buffer, start, bytes.length).set(bytes);
      flat.push(start, bytes.length);
    }
    const run = this.exports[name] as (...values: number[]) => bigint;
    const answer = BigInt.asUintN(64, run(...flat));
    if (answer === 0n) return null;
    return new Uint8Array(memory.buffer, Number(answer >> 32n), Number(answer & 0xffff_ffffn)).slice();
  }
}
