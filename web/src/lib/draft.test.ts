import { readFile } from 'node:fs/promises';
import { PDFDocument } from 'pdf-lib';
import { describe, expect, test } from 'vitest';
import { formatAmount, ONE } from './amounts';
import { compare, oneByOne, plain, standIns, wrongAmount } from './compare';
import {
  addressIn,
  answerPath,
  invitationPath,
  newDraft,
  paidPeople,
  peopleFrom,
  planOf,
  readAnswer,
  readInvitation,
  type Draft,
} from './draft';
import { Engine } from './engine';
import { OldReader, type OldGrid } from './old';
import { owed, writeStatement } from './statement';

const read = async (path: string) =>
  new Uint8Array(await readFile(new URL(`../../../${path}`, import.meta.url)));
const engine = await Engine.load(await read('prebuilt/engine.wasm'));
const old = await OldReader.load(await read('prebuilt/old.wasm'));
const file = await read('templates/old-label.xlsx');
const grid = old.grid(file) as OldGrid;
const at = (row: number, column: number) => ({ sheet: 0, row, column });
const INCOME = at(5, 2);

/** What a label manager would have clicked. */
function clicked(changes: Partial<Draft> = {}): Draft {
  const { follow } = old.trace(file, INCOME);
  const people = peopleFrom(grid, at(16, 1), at(16, 3), follow);
  return { ...newDraft('old-label.xlsx', file), income: INCOME, people, hasPast: false, ...changes };
}

describe('the clicks', () => {
  test('find the people, and leave the total out', () => {
    const { people } = clicked();
    expect(people.map(({ name, isPaid }) => [name, isPaid])).toEqual([
      ['Zoé Marchetti', true],
      ['Idris Bello', true],
      ['Paper Lanterns Records', true],
      ['Total', false],
    ]);
  });

  test('lead from a calculated cell to the one that is typed', () => {
    const { formula, typed } = old.trace(file, at(7, 2));
    expect(formula).toBe(true);
    expect(typed.map(({ cell, onRow }) => [cell, onRow])).toContainEqual([
      'B5',
      'Received from the distributor',
    ]);
  });

  test('show what a sheet that shares payments one by one gets wrong', () => {
    const { agree, rows } = oneByOne(old, file, planOf(clicked()), '12000');
    expect(agree).toBe(false);
    // The recording costs would be paid back twice, on the account of the musicians.
    expect(rows[0]).toEqual({ separate: '364000', together: '539000' });
  });
});

describe('the new file', () => {
  const dues = (draft: Draft, total: bigint) => {
    const made = old.prepare(engine, file, planOf(draft, standIns(paidPeople(draft).length)));
    expect(made.refused).toBeUndefined();
    return engine.dues(made.file!, total * ONE)!.map(({ due }) => formatAmount(due));
  };

  test('gives what the old one gave', () => {
    expect(dues(clicked(), 12_000n)).toEqual(['1,820', '780', '7,600']);
  });

  test('says what the sheet gives to nobody', () => {
    const plan = planOf(clicked(), standIns(3));
    const { file: made } = old.prepare(engine, file, plan);
    const { agrees, left } = compare(old, engine, file, plan, made, ['10,000', '200']);
    expect(agrees).toBe(true);
    expect(left.map(formatAmount)).toEqual(['1,500', '30']);
  });

  test('waits for the addresses', () => {
    const made = old.prepare(engine, file, planOf(clicked()));
    expect(made.refused).toMatchObject({ reason: 'bad_address', cell: 'C7' });
    expect(old.problems(engine, made.file!).filter(({ reason }) => reason === 'bad_address')).toHaveLength(3);
  });

  test('takes over from what was already shared', () => {
    const draft = clicked({ hasPast: true, past: '12,000' });
    expect(dues(draft, 0n)).toEqual(['0', '0', '0']);
    expect(dues(draft, 10_000n)).toEqual(['2,975', '1,275', '4,250']);
  });

  test('waits until an advance is caught up', () => {
    const draft = clicked({ hasPast: true, past: '12000' });
    draft.people[1].paid = '2,000';
    expect(dues(draft, 10_000n)[1]).toBe('55');
    expect(dues(draft, 1_000n)[1]).toBe('0');
  });
});

describe('links', () => {
  const invitation = { draft: 'abc', person: 1, name: 'Zoé Marchetti', title: 'Été 夏' };
  const [address] = standIns(1);

  test('carry an invitation, and its answer', () => {
    expect(readInvitation(invitationPath(invitation).replace('#/join/', ''))).toEqual(invitation);
    const answer = { ...invitation, address };
    expect(readAnswer(answerPath(answer).replace('#/answer/', ''))).toEqual(answer);
    expect(addressIn(` https://example.org/x/${answerPath(answer)}\n`)).toBe(address);
    expect(addressIn(address)).toBe(address);
  });

  test('that lost a part are not believed', () => {
    const path = answerPath({ ...invitation, address });
    expect(addressIn(path.slice(0, -9))).toBeNull();
    const wrong = address.slice(0, -1) + (address.endsWith('A') ? 'B' : 'A');
    expect(addressIn(wrong)).toBeNull();
    expect(addressIn(answerPath({ ...invitation, address: wrong }))).toBeNull();
    expect(readInvitation('e30')).toBeNull();
  });
});

test('amounts are read as people type them', () => {
  expect(plain('12,000')).toBe('12000');
  expect(plain('1 234,50')).toBe('1234.50');
  expect(plain('12,5')).toBe('12.5');
  for (const text of ['', '-5', '1e3', 'ten', '12.']) expect(plain(text)).toBe('');
});

test('what is not an amount is said in words', () => {
  for (const fine of ['', '0', '1,250.50', '999999999999']) expect(wrongAmount(fine)).toBe('');
  expect(wrongAmount('abc')).toContain('“abc” is not an amount');
  expect(wrongAmount('-200')).toContain('below zero');
  expect(wrongAmount('999999999999999')).toContain('more than the contract can hold');
});

test('a statement is a PDF, however long', async () => {
  const one = {
    title: 'Paper Lanterns',
    name: 'Zoé Marchetti',
    address: 'G',
    schedule: 'C',
    currency: 'test dollars',
    income: 18_400n * ONE,
    due: 5_474n * ONE,
    paid: 5_000n * ONE,
    held: 0n,
    before: '1,820',
    payments: Array.from({ length: 60 }, (_, i) => ({
      hash: `${i}`.repeat(12),
      date: new Date(0),
      amount: ONE,
    })),
    made: new Date(0),
  };
  expect(owed(one)).toBe(474n * ONE);
  expect(owed({ due: 1n, paid: 5n, held: 0n })).toBe(0n);
  const pdf = await PDFDocument.load(await writeStatement(one));
  expect(pdf.getPageCount()).toBeGreaterThan(1);
});
