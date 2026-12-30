// How the page talks to the engine: see crates/engine-web/src/wasm.rs.

interface Exports {
  memory: WebAssembly.Memory;
  reset(): void;
  room(length: number): number;
  [name: string]: unknown;
}

type Argument = Uint8Array | string | number;

export class Wasm {
  protected constructor(private readonly exports: Exports) {}

  protected static async open(wasm: BufferSource): Promise<Exports> {
    const { instance } = await WebAssembly.instantiate(wasm, {});
    return instance.exports as unknown as Exports;
  }

  protected ask<T>(name: string, ...values: Argument[]): T | null {
    const answer = this.call(name, ...values);
    return answer && (JSON.parse(new TextDecoder().decode(answer)) as T);
  }

  /** Copies the arguments into the engine, and the answer out of it. */
  protected call(name: string, ...values: Argument[]): Uint8Array | null {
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
