// What an old sheet gives, next to what the contract gives.

import { formatNumber, ONE, parseAmount } from './amounts';
import type { Engine } from './engine';
import type { OldReader, Plan } from './old';

/** `1,234.50` as the engine writes it: `1234.50`. Empty if it is not a number. */
export function plain(text: string): string {
  const typed = text.replace(/\s/g, '');
  const number = /^\d{1,3}(,\d{3})+(\.\d*)?$/.test(typed) ? typed.replace(/,/g, '') : typed.replace(',', '.');
  return /^\d+(\.\d+)?$/.test(number) ? number : '';
}

/** What is wrong with an amount that someone typed, in their words. Empty if it is one, or nothing. */
export function wrongAmount(text: string): string {
  const typed = text.trim();
  const number = plain(typed.replace(/^[-−]/, ''));
  if (!typed) return '';
  if (!number) return `“${typed}” is not an amount. Type a number, such as 1,250.50.`;
  if (number !== plain(typed)) return `${typed} is below zero. Type what was received or paid.`;
  return number.split('.')[0].length > 12 ? `${typed} is more than the contract can hold.` : '';
}

/** In cents. What is not a number counts for nothing. */
export const cents = (value: string) => {
  const number = Number(value);
  return Number.isFinite(number) ? BigInt(Math.round(number * 100)) : 0n;
};
export const fromCents = (value: string | bigint) => (BigInt(value) * ONE) / 100n;

const distance = (a: bigint, b: bigint) => (a > b ? a - b : b - a);
/** The sheet and the contract round in their own way: a gap under a cent is no gap. */
export const isClose = (units: bigint, value: string) =>
  distance(units, fromCents(cents(value))) <= ONE / 100n;

/** Three amounts that speak to the owner: near what the cell holds now, and much more. */
export function someTotals(value: string | undefined): string[] {
  const now = Math.abs(Number(value)) || 10_000;
  const scale = 10 ** Math.floor(Math.log10(now));
  const round = Math.max(1, Math.round(now / scale) * scale);
  return [round, round * 3, round * 10].map((total) => formatNumber(`${total}`));
}

export interface Compared {
  /** For each total, then for each line: what the old sheet writes. */
  before: string[][];
  /** The same from the contract. `undefined` when it gives nothing. */
  after: (bigint | undefined)[][];
  /** For each total, what goes to nobody. */
  left: bigint[];
  /** For the totals that are amounts. */
  agrees: boolean;
}

/** For several totals, as typed. Without a new file, only the old one speaks. */
export function compare(
  old: OldReader,
  engine: Engine,
  file: Uint8Array,
  plan: Plan,
  made: Uint8Array | undefined,
  totals: string[],
): Compared {
  const received = totals.map((total) => parseAmount(plain(total)) ?? 0n);
  const before = old.tryOut(
    file,
    plan,
    totals.map((total) => plain(total) || '0'),
  );
  const shares = received.map((total) => (made ? engine.dues(made, total) : null) ?? []);
  const after = shares.map((lines) => plan.lines.map((_, line) => lines[line]?.due));
  const left = received.map((total, i) => shares[i].reduce((rest, { due }) => rest - due, total));
  const agrees = after.every(
    (lines, i) =>
      received[i] === 0n ||
      lines.every((due, line) => due !== undefined && isClose(due, before[i]?.[line] ?? '')),
  );
  return { before, after, left, agrees };
}

/** Whether two payments of the same amount give the same as one that is twice as large. In cents. */
export function oneByOne(old: OldReader, file: Uint8Array, plan: Plan, amount: string) {
  const twice = `${Number(amount) * 2}`;
  // Typed one after the other, nothing else in the sheet changes in between.
  const [once] = old.tryOut(file, { ...plan, before: undefined, fixes: [] }, [amount]);
  const [whole] = old.tryOut(file, { ...plan, before: undefined }, [twice]);
  const rows = once.map((value, i) => ({ separate: `${cents(value) * 2n}`, together: `${cents(whole[i])}` }));
  const agree = rows.every(({ separate, together }) => distance(BigInt(separate), BigInt(together)) <= 2n);
  return { twice, rows, agree };
}

const LETTERS = 'ABCDEFGHIJKLMNOPQRSTUVWXYZ234567';

/** Well written addresses that belong to nobody, one per line: a file needs some to be tried. */
export function standIns(count: number): string[] {
  return Array.from({ length: count }, (_, i) => {
    // A key is written with its kind before it, and a checksum after it.
    const bytes = [6 << 3, ...Array<number>(30).fill(0), (i + 1) >> 8, (i + 1) & 255];
    let sum = 0;
    for (const byte of bytes) {
      sum ^= byte << 8;
      for (let bit = 0; bit < 8; bit++) sum = ((sum << 1) ^ (sum & 0x8000 ? 0x1021 : 0)) & 0xffff;
    }
    bytes.push(sum & 255, sum >> 8);
    const bits = bytes.map((byte) => byte.toString(2).padStart(8, '0')).join('');
    return bits.replace(/.{5}/g, (five) => LETTERS[parseInt(five, 2)]);
  });
}
