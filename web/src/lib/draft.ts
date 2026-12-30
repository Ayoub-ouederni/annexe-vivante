// An old file on its way to become a schedule. It can take days: people send their addresses
// one after the other. So a draft stays in this browser until the contract exists.

import { StrKey } from '@stellar/stellar-sdk';
import { fromBase64, toBase64 } from './bytes';
import type { Position } from './cells';
import { plain } from './compare';
import type { OldCell, OldGrid, Plan } from './old';

/** What the owner does with the money cell when the next payment comes. */
export type Habit = 'total' | 'replace' | 'new';

export interface Person {
  name: string;
  amount: Position;
  /** Some rows are totals, not people. */
  isPaid: boolean;
  address: string;
  /** What they already got, when it is not what the sheet says. */
  paid: string;
}

export interface Draft {
  id: string;
  fileName: string;
  /** The old file, in base64. */
  file: string;
  title: string;
  income?: Position;
  people: Person[];
  habit?: Habit;
  /** Cells that the owner updates after each payment, and what they held at the beginning. */
  fixes: (Position & { text: string })[];
  /** `null` until the owner has said it. */
  hasPast: boolean | null;
  /** What came in before the contract, as typed. */
  past: string;
}

export function newDraft(fileName: string, file: Uint8Array): Draft {
  const title = fileName.replace(/\.xls[xm]$/i, '').replace(/[-_]+/g, ' ');
  const id = toBase64(crypto.getRandomValues(new Uint8Array(6))).replace(/\W/g, 'x');
  const empty = { people: [], fixes: [], hasPast: null, past: '' };
  return { id, fileName, file: toBase64(file), title, ...empty };
}

export const fileOf = (draft: Draft) => fromBase64(draft.file);
export const paidPeople = ({ people }: Draft) => people.filter((person) => person.isPaid);

export function planOf(draft: Draft, addresses?: string[]): Plan {
  return {
    title: draft.title,
    source: draft.fileName,
    income: draft.income!,
    before: draft.hasPast ? plain(draft.past) || '0' : undefined,
    fixes: draft.fixes,
    lines: paidPeople(draft).map((person, i) => ({
      ...person.amount,
      name: person.name,
      address: addresses?.[i] ?? person.address,
      paid: plain(person.paid) || undefined,
    })),
  };
}

// ---- What the clicks mean

const same = (a: Position, b: Position) => a.sheet === b.sheet && a.row === b.row && a.column === b.column;
export const cellAt = (grid: OldGrid, at: Position): OldCell | undefined =>
  grid.cells.find((cell) => same(cell, at));

const SUMS = /^\W*(sub)?\W*(total|sum|check|balance|left|remaining|rest to share|net|gross)\b/i;

/**
 * The people of a table, from its first name and its first amount.
 *
 * Side by side, the names go down. One above the other, they go right. The list stops at the
 * first name without words, or after one row without an amount.
 */
export function peopleFrom(grid: OldGrid, name: Position, amount: Position, follow: Position[]): Person[] {
  const goesRight = name.column === amount.column && name.row !== amount.row;
  const step = goesRight ? { row: 0, column: 1 } : { row: 1, column: 0 };
  const people: Person[] = [];
  for (let i = 0, empty = 0; i < 400 && empty < 2; i++) {
    const move = (at: Position) => ({
      sheet: at.sheet,
      row: at.row + i * step.row,
      column: at.column + i * step.column,
    });
    const words = cellAt(grid, move(name));
    const place = move(amount);
    const money = cellAt(grid, place);
    if (words?.kind !== 'text' || !words.value.trim()) break;
    if (money?.kind !== 'number') {
      empty++;
      continue;
    }
    empty = 0;
    const moves = follow.some((other) => same(other, place));
    const text = words.value.trim();
    people.push({ name: text, amount: place, isPaid: moves && !SUMS.test(text), address: '', paid: '' });
  }
  return people;
}

// ---- Kept in this browser

const DRAFT = 'live-schedule/draft/';

export function saveDraft(draft: Draft): boolean {
  try {
    localStorage.setItem(DRAFT + draft.id, JSON.stringify(draft));
    localStorage.setItem(`${DRAFT}last`, draft.id);
    return true;
  } catch {
    return false;
  }
}

export function savedDraft(id?: string): Draft | null {
  try {
    const wanted = id ?? localStorage.getItem(`${DRAFT}last`);
    return wanted ? JSON.parse(localStorage.getItem(DRAFT + wanted) ?? 'null') : null;
  } catch {
    return null;
  }
}

export function forgetDraft({ id }: Draft) {
  try {
    localStorage.removeItem(DRAFT + id);
    localStorage.removeItem(`${DRAFT}last`);
  } catch {
    // Nothing was kept.
  }
}

// ---- Links

/** Asks someone for their address. It holds nothing secret, and nothing about the money. */
export interface Invitation {
  draft: string;
  /** Their place in the list. */
  person: number;
  name: string;
  title: string;
}

export interface Answer extends Invitation {
  address: string;
}

const pack = (value: object) =>
  toBase64(new TextEncoder().encode(JSON.stringify(value)))
    .replace(/\+/g, '-')
    .replace(/\//g, '_')
    .replace(/=+$/, '');

function unpack(text: string): unknown {
  try {
    const bytes = fromBase64(text.replace(/-/g, '+').replace(/_/g, '/'));
    return JSON.parse(new TextDecoder().decode(bytes));
  } catch {
    return null;
  }
}

export const isAddress = (text: string) =>
  StrKey.isValidEd25519PublicKey(text) || StrKey.isValidContract(text);
export const invitationPath = (one: Invitation) => `#/join/${pack(one)}`;
export const answerPath = (one: Answer) => `#/answer/${pack(one)}`;

export function readInvitation(text: string): Invitation | null {
  const one = unpack(text) as Invitation | null;
  const isWhole =
    typeof one?.draft === 'string' &&
    typeof one.person === 'number' &&
    [one.name, one.title].every((words) => typeof words === 'string' && words.length <= 200);
  return isWhole ? one : null;
}

export function readAnswer(text: string): Answer | null {
  const one = readInvitation(text) as Answer | null;
  return one && typeof one.address === 'string' && isAddress(one.address) ? one : null;
}

/** An address, or the link of an answer, as someone pasted it. */
export function addressIn(text: string): string | null {
  const typed = text.trim();
  if (isAddress(typed)) return typed;
  const link = /#\/answer\/([\w-]+)/.exec(typed);
  return (link && readAnswer(link[1])?.address) || null;
}
