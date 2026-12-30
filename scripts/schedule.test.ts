// The command, as an agent runs it: the built file, and what it answers.

import { execFile } from 'node:child_process';
import { mkdtemp, readFile, rm } from 'node:fs/promises';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import { afterAll, beforeAll, expect, test } from 'vitest';
import { standIns } from '../web/src/lib/compare';

const COMMAND = 'skills/live-schedule/schedule.mjs';
const OLD = 'templates/old-label.xlsx';
const CELLS = ['--income', 'B5', '--names', 'A16:A18', '--amounts', 'Split!C16:C18'];
let folder: string;
beforeAll(async () => void (folder = await mkdtemp(join(tmpdir(), 'live-schedule-'))));
afterAll(() => rm(folder, { recursive: true }));

const run = (...words: string[]) =>
  new Promise<{ code: number; text: string }>((resolve) => {
    execFile(process.execPath, [COMMAND, ...words], (error, out, wrong) =>
      resolve({ code: error ? Number(error.code) : 0, text: out + wrong }),
    );
  });

test('a file made for the contract is accepted', async () => {
  const { code, text } = await run('check', 'templates/film.xlsx');
  expect(text).toContain('The contract accepts this file');
  expect(code).toBe(0);
});

test('every mistake is told at once, with what to do', async () => {
  const { code, text } = await run('check', OLD);
  expect(code).toBe(1);
  for (const reason of ['total_missing', 'table_missing', 'changes_by_itself', 'hidden_sheet']) {
    expect(text).toContain(`[${reason}]`);
  }
  expect(text).toContain('to do:');
});

test('an old sheet can be read, and its numbers followed', async () => {
  const sheets = await run('look', OLD);
  expect(sheets.text).toContain('A5 "Received from the distributor" | B5 12000');
  expect(sheets.text).toContain('# Costs (hidden)');
  const cell = await run('look', OLD, 'Split!B7');
  expect(cell.text).toContain('Split!B5 12,000  (Received from the distributor)');
});

test('an old sheet becomes a schedule, and nothing is decided in silence', async () => {
  const before = await readFile(OLD);
  const target = join(folder, 'new.xlsx');
  const addresses = ['Zoé Marchetti', 'Idris Bello', 'Paper Lanterns Records'].flatMap((name, i) => [
    '--address',
    `${name}=${standIns(3)[i]}`,
  ]);
  const { code, text } = await run('prepare', OLD, target, ...CELLS, ...addresses);
  expect(text).toContain('The contract pays the same as the old sheet.');
  expect(text).toContain('Is Split!B5 the total since the beginning, or one payment at a time?');
  expect(text).toContain('1,500 go to nobody');
  expect(code).toBe(0);
  expect((await run('check', target)).code).toBe(0);
  expect(await readFile(OLD)).toEqual(before);
});

test('without the addresses, the new file says what is missing', async () => {
  const target = join(folder, 'waiting.xlsx');
  const made = await run('prepare', OLD, target, ...CELLS, '--before', '12,000', '--set', 'B11=0');
  expect(made.text).toContain('Addresses to add');
  const { code, text } = await run('check', target);
  expect(code).toBe(1);
  expect(text.match(/\[bad_address\]/g)).toHaveLength(3);
});

test('a wrong question gets an answer, not a crash', async () => {
  for (const words of [
    [],
    ['check'],
    ['check', 'nowhere.xlsx'],
    ['look', OLD, 'Z'],
    ['look', OLD, 'Nowhere!B5'],
    ['prepare', OLD, join(folder, 'x.xlsx')],
    ['prepare', OLD, OLD, ...CELLS],
    ['prepare', OLD, join(folder, 'x.xlsx'), ...CELLS, '--paid', 'Nobody=5'],
    ['prepare', OLD, join(folder, 'x.xlsx'), '--income', 'B7', '--names', 'A16', '--amounts', 'C16'],
    ['prepare', OLD, join(folder, 'x.xlsx'), '--colour', 'red'],
  ]) {
    const { code, text } = await run(...words);
    expect(code, words.join(' ')).toBe(2);
    expect(text).not.toContain('    at ');
  }
});
