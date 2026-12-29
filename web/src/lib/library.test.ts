import { readFile } from 'node:fs/promises';
import { describe, expect, test } from 'vitest';
import { formatAmount, formatChange, ONE, parseAmount } from './amounts';
import { fromBase64, fromHex, join, toBase64, toHex } from './bytes';
import { columnName, locate } from './cells';
import { Engine } from './engine';
import { explainCode } from './schedule';
import { withAddresses } from './session';

const read = async (path: string) =>
  new Uint8Array(await readFile(new URL(`../../../${path}`, import.meta.url)));
const engine = await Engine.load(await read('prebuilt/engine.wasm'));
const film = await read('templates/film.xlsx');

describe('amounts', () => {
  test('are written with every digit they have', () => {
    expect(formatAmount(18_400n * ONE)).toBe('18,400');
    expect(formatAmount(ONE / 2n)).toBe('0.50');
    expect(formatAmount(1_234_567n * ONE + 1n)).toBe('1,234,567.0000001');
    expect(formatChange(-72n * ONE)).toBe('−72');
    expect(formatChange(108n * ONE)).toBe('+108');
  });

  test('are read as typed, or not at all', () => {
    expect(parseAmount('18,400.50')).toBe(184_005_000_000n);
    expect(parseAmount('1,234,567')).toBe(1_234_567n * ONE);
    expect(parseAmount('12,5')).toBe(125_000_000n);
    expect(parseAmount('0,125')).toBe(1_250_000n);
    for (const text of [
      '',
      '0',
      '-5',
      '1e3',
      '12.',
      '1,2,3',
      '1,23.4',
      'ten',
      '1.00000001',
      '1'.repeat(20),
    ]) {
      expect(parseAmount(text)).toBeNull();
    }
  });
});

test('bytes keep their value', () => {
  const bytes = Uint8Array.from({ length: 256 }, (_, i) => i);
  expect(fromHex(toHex(bytes))).toEqual(bytes);
  expect(fromBase64(toBase64(bytes))).toEqual(bytes);
  expect(join([bytes.slice(0, 7), bytes.slice(7)])).toEqual(bytes);
});

test('cells have the names of a spreadsheet', () => {
  expect([1, 26, 27, 702, 703].map(columnName)).toEqual(['A', 'Z', 'AA', 'ZZ', 'AAA']);
  const grid = { sheets: ['First', 'Second'], cells: [] };
  expect(locate(grid, { sheet: 'Second', cell: 'AB12' })).toEqual({ sheet: 1, row: 12, column: 28 });
  expect(locate(grid, { sheet: 'Third', cell: 'A1' })).toBeNull();
});

test('errors of the contract have words', () => {
  expect(explainCode(10)).toBe('Only the person who proposed a version may cancel it.');
  expect(explainCode(9)).toBe('Already signed');
  expect(explainCode(99)).toBe('Error 99');
});

describe('the engine', () => {
  const C14 = { sheet: 0, row: 14, column: 3 };

  test('shares the income of the film', () => {
    const shares = engine.dues(film, 28_400n * ONE)!;
    expect(shares.map(({ due }) => due / ONE)).toEqual([2840n, 14400n, 4464n, 4464n, 2232n]);
  });

  test('names a forged cell, and says who a change concerns', () => {
    const forged = engine.edit(film, [{ ...C14, text: '1864', forged: true }])!;
    expect(engine.read(forged).refused).toMatchObject({
      reason: 'value_forged',
      cell: 'C14',
      expected: '864',
    });

    const greedy = engine.edit(film, [{ sheet: 0, row: 9, column: 2, text: '45%' }])!;
    const found = engine.compare(film, greedy, 18_400n * ONE)!;
    expect(found.changes).toEqual([
      { sheet: 'Recoupment schedule', cell: 'B9', before: '0.4', after: '0.45' },
    ]);
    expect(found.mustSign).toHaveLength(3);
    expect(found.effects.map(({ before, after }) => (after - before) / ONE)).toEqual([
      0n,
      0n,
      108n,
      -72n,
      -36n,
    ]);
  });

  test('sees a trap that costs nothing today', () => {
    const trap = '=IF(B4>100000,ROUND(B20*0.9,2),ROUND(B20*B9,2))';
    const file = engine.edit(film, [{ ...C14, text: trap }])!;
    const found = engine.compare(film, file, 18_400n * ONE)!;
    expect(found.effects.every(({ before, after }) => before === after)).toBe(true);
    expect(found.mustSign).toHaveLength(3);
  });

  test('ignores the example amount typed in the total cell', () => {
    const other = engine.edit(film, [{ sheet: 0, row: 4, column: 2, text: '28400' }])!;
    expect(engine.compare(film, other, ONE)).toMatchObject({ changeCount: 0, mustSign: [] });
  });

  test('puts other addresses in the table', () => {
    const { payees } = engine.read(film).schedule!;
    const addresses = payees.map(({ address }) => address).reverse();
    const file = withAddresses(engine, film, addresses)!;
    expect(engine.read(file).schedule!.payees.map(({ address }) => address)).toEqual(addresses);
    expect(withAddresses(engine, new Uint8Array(10), addresses)).toBeNull();
  });

  test('refuses every file of templates/cheats by its name', async () => {
    const reasons = {
      'hidden-line': 'hidden_row',
      'two-sheets-in-one': 'duplicate_part',
      'swelling-file': 'file_too_large',
      'another-workbook': 'linked_workbook',
    };
    for (const [name, reason] of Object.entries(reasons)) {
      expect(engine.read(await read(`templates/cheats/${name}.xlsx`)).refused?.reason).toBe(reason);
    }
  });
});
