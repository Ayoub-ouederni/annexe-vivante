// Looks at a workbook, says everything that is in the way, and makes a schedule out of it.
// For people, and for the agents that help them: see skills/live-schedule/SKILL.md.

import { readFile, writeFile } from 'node:fs/promises';
import { basename } from 'node:path';
import { parseArgs } from 'node:util';
import { formatAmount, formatNumber, ONE } from '../web/src/lib/amounts';
import { cellName, locate, type Position } from '../web/src/lib/cells';
import {
  cents,
  compare,
  fromCents,
  oneByOne,
  plain,
  someTotals,
  standIns,
  type Compared,
} from '../web/src/lib/compare';
import { Engine, type Refusal } from '../web/src/lib/engine';
import { OldReader, type OldCell, type OldGrid, type Plan, type Prepared } from '../web/src/lib/old';
import { FROZEN, LOST, reasonText } from '../web/src/lib/reasons';
import engineWasm from '../prebuilt/engine.wasm?base64';
import oldWasm from '../prebuilt/old.wasm?base64';

const HELP = `Live Schedule: the spreadsheet that pays. Nothing leaves this computer.

  check FILE.xlsx
      Whether the contract accepts this file, and everything to correct if not.

  look FILE.xlsx [CELL]
      What the file holds, sheet by sheet. With a cell: where its number comes from, and what
      follows it.

  prepare OLD.xlsx NEW.xlsx --income CELL --names CELLS --amounts CELLS
      Makes a schedule from a sheet that shares money. The old file does not change.

      --income CELL       the typed cell that holds the money received
      --names CELLS       who is paid, such as Split!A16:A18
      --amounts CELLS     what each one gets, in the same order, such as Split!C16:C18
      --title TEXT        the name of the project
      --before AMOUNT     what came in and was shared before the contract
      --paid NAME=AMOUNT  what someone already got, when it is not what the sheet says
      --set CELL=NUMBER   a typed cell that was updated after each payment, as it was at the start
      --address NAME=G... where someone is paid. Without it, the cell stays empty, to fill in
      --totals A,B,C      the totals to compare. By default, three round ones

      --names, --amounts, --paid, --set and --address can be repeated.

A cell is written B5, Split!B5 or 'My sheet'!B5. Without a sheet, it is on the first one.
It answers 0 if the contract accepts the file, 1 if it does not, 2 if the question is wrong.
`;

/** The question is wrong, not the file. */
class Unclear extends Error {}

const engine = await Engine.load(Buffer.from(engineWasm, 'base64'));
const old = await OldReader.load(Buffer.from(oldWasm, 'base64'));
const say = (text = '') => console.log(text);

async function open(path: string | undefined): Promise<Uint8Array> {
  if (!path) throw new Unclear('Which file?');
  try {
    return new Uint8Array(await readFile(path));
  } catch {
    throw new Unclear(`There is no file at ${path}.`);
  }
}

// ---- check

/** How to put it right. The reason alone is enough for the others. */
const REPAIR: Record<string, string> = {
  not_a_workbook: 'Open it in a spreadsheet program and save it as .xlsx.',
  password_protected: 'Remove the password in Excel: File, Info, Protect Workbook.',
  macros_inside: 'Save it as .xlsx, which leaves the programs out.',
  linked_workbook: 'Copy the cells that read another file and paste their values.',
  file_too_large: 'Keep only the cells that decide the payments. `prepare` can do it.',
  too_many_cells: 'Keep only the cells that decide the payments. `prepare` can do it.',
  too_much_work: 'Keep only the cells that decide the payments. `prepare` can do it.',
  hidden_sheet: 'Show it, or delete it if no payment depends on it.',
  hidden_row: 'Show it, or empty it.',
  hidden_column: 'Show it, or empty it.',
  hidden_by_merge: 'Unmerge the cells, and empty those that were covered.',
  unknown_function: 'Write it with other functions, or type its result if it never changes.',
  changes_by_itself: 'Type the value instead of the formula.',
  unsupported_formula: 'Write it in a simpler way, or type its result if it never changes.',
  circular_formula: 'Break the loop: one of these cells must be typed.',
  never_calculated: 'Open it in a spreadsheet program, and save it.',
  value_forged: 'Open it in a spreadsheet program, let it calculate again, and save it.',
  total_missing: 'Not made for the contract yet? `prepare` adds this cell and the table.',
  total_twice: 'Keep one, and word the other in another way.',
  total_not_typed: 'Type the total received so far there: 0 if nothing came in.',
  table_missing: 'Not made for the contract yet? `prepare` adds the table.',
  bad_address: 'Paste the address of this person: 56 characters, which start with G or C.',
  due_negative: 'Put the formula in MAX(0, ...).',
  pays_too_much: 'The shares must stay under the money received, whatever the total.',
};

function explain(refusal: Refusal, several: boolean) {
  const { reason, sheet, cell, found, expected } = refusal;
  const place = cell ? (several ? `${sheet}!${cell}` : cell) : sheet && `Sheet “${sheet}”`;
  say(`- ${place ? `${place}: ` : ''}${reasonText(refusal)}  [${reason}]`);
  if (found) say(`    found: ${formatNumber(found)}`);
  if (expected)
    say(`    ${reason === 'value_forged' ? 'its formula gives' : 'expected'}: ${formatNumber(expected)}`);
  if (REPAIR[reason]) say(`    to do: ${REPAIR[reason]}`);
}

async function check(path: string | undefined): Promise<number> {
  const file = await open(path);
  const { schedule, grid } = engine.read(file);
  const problems = old.problems(engine, file);
  if (problems.length > 0) {
    say(`The contract would refuse this file. ${problems.length} to correct:\n`);
    problems.forEach((one) => explain(one, (grid?.sheets.length ?? 2) > 1));
    return 1;
  }
  const { payees, formulas, totalAt } = schedule!;
  say(`The contract accepts this file: ${payees.length} to pay, ${formulas} formulas calculated again.`);
  say(`The money received is read in ${totalAt.sheet}!${totalAt.cell}.\n`);
  const totals = someTotals(schedule!.totalInFile).map((total) => plain(total));
  // Several lines can have the same address: the contract adds them up.
  const people = [...new Map(payees.map(({ address, name }) => [address, name]))];
  const shares = totals.map((total) => engine.dues(file, fromCents(cents(total))) ?? []);
  const left = shares.map((lines, i) =>
    lines.reduce((rest, { due }) => rest - due, fromCents(cents(totals[i]))),
  );
  table([
    ['If it receives', ...totals.map(formatNumber)],
    ...people.map(([address, name]) => [
      name,
      ...shares.map((lines) => formatAmount(lines.find((line) => line.address === address)?.due ?? 0n)),
    ]),
    ...(left.some((rest) => rest >= ONE) ? [['Nobody', ...left.map(formatAmount)]] : []),
  ]);
  return 0;
}

/** Aligned, the first column on the left. */
function table(rows: string[][]) {
  const wide = rows[0].map((_, column) => Math.max(...rows.map((row) => row[column].length)));
  for (const row of rows) {
    say(
      `  ${row.map((text, i) => (i === 0 ? text.padEnd(wide[i]) : text.padStart(wide[i] + 2))).join('')}`.trimEnd(),
    );
  }
}

// ---- look

function gridOf(file: Uint8Array): OldGrid {
  const grid = old.grid(file);
  if ('refused' in grid) {
    say('This file cannot be read:\n');
    explain(grid.refused, false);
    throw new Unclear('Nothing else can be said about it.');
  }
  return grid;
}

function place(grid: OldGrid, text: string): Position {
  const match = /^(?:(?:'((?:[^']|'')+)'|([^!']+))!)?\$?([A-Za-z]{1,3})\$?(\d+)$/.exec(text.trim());
  if (!match) throw new Unclear(`“${text}” is not a cell. Write it as B5, Split!B5 or 'My sheet'!B5.`);
  const sheet = (match[1]?.replace(/''/g, "'") ?? match[2] ?? grid.sheets[0]).trim();
  const at = locate(grid, { sheet, cell: match[3].toUpperCase() + match[4] });
  if (!at) throw new Unclear(`There is no sheet “${sheet}”. There are: ${grid.sheets.join(', ')}.`);
  return at;
}

/** Every cell of a range, row by row. */
function cells(grid: OldGrid, text: string): Position[] {
  const [first, last] = text.split(/:(?=[^!]*$)/);
  const from = place(grid, first);
  if (!last) return [from];
  const { row, column } = place(grid, last);
  const found: Position[] = [];
  for (let r = from.row; r <= row; r++) {
    for (let c = from.column; c <= column; c++) found.push({ ...from, row: r, column: c });
  }
  return found;
}

const at = (grid: OldGrid, { sheet, row, column }: Position): OldCell | undefined =>
  grid.cells.find((cell) => cell.sheet === sheet && cell.row === row && cell.column === column);
const written = (cell: OldCell) =>
  cell.kind === 'text' ? JSON.stringify(cell.value) : (cell.shown ?? cell.value);
const named = (grid: OldGrid, position: Position) =>
  `${grid.sheets.length > 1 ? `${grid.sheets[position.sheet]}!` : ''}${cellName(position)}`;

const MOST_ROWS = 300;

async function look(path: string | undefined, cell: string | undefined): Promise<number> {
  const file = await open(path);
  const grid = gridOf(file);
  if (cell) {
    const position = place(grid, cell);
    const { formula, typed, follow } = old.trace(file, position);
    const found = at(grid, position);
    say(
      `${named(grid, position)} holds ${found ? written(found) : 'nothing'}${found?.formula ? `, from =${found.formula.replace(/^=/, '')}` : ', typed by hand'}.`,
    );
    if (formula) {
      say('\nIt comes from these typed cells:');
      for (const one of typed) {
        const words = [one.onRow, one.above].filter(Boolean).join(', under ');
        say(`- ${named(grid, one)} ${formatNumber(one.value)}${words && `  (${words})`}`);
      }
    }
    say(
      `\n${follow.length} other cells change with it${
        follow.length
          ? `: ${follow
              .slice(0, 60)
              .map((one) => named(grid, one))
              .join(' ')}`
          : '.'
      }`,
    );
    return 0;
  }
  grid.sheets.forEach((name, sheet) => {
    say(`# ${name}${grid.hidden[sheet] ? ' (hidden)' : ''}`);
    const rows = new Map<number, OldCell[]>();
    for (const one of grid.cells) {
      if (one.sheet !== sheet || one.kind === 'empty') continue;
      rows.set(one.row, [...(rows.get(one.row) ?? []), one]);
    }
    for (const row of [...rows.values()].slice(0, MOST_ROWS)) {
      say(
        row
          .map((one) => {
            const strange = one.strange ? `  [${one.strange}]` : '';
            return `${cellName(one)} ${written(one)}${one.formula ? ` {=${one.formula.replace(/^=/, '')}}` : ''}${strange}`;
          })
          .join(' | '),
      );
    }
    if (rows.size > MOST_ROWS) say(`(${rows.size - MOST_ROWS} more rows)`);
    say();
  });
  return 0;
}

// ---- prepare

interface Wishes {
  income?: string;
  names?: string[];
  amounts?: string[];
  title?: string;
  before?: string;
  paid?: string[];
  set?: string[];
  address?: string[];
  totals?: string;
}

/** `Zoé Marchetti=2,000`, for each name. */
function byName(wishes: string[] | undefined, names: string[], what: string): Map<string, string> {
  return new Map(
    (wishes ?? []).map((wish) => {
      const cut = wish.lastIndexOf('=');
      const name = wish.slice(0, cut).trim();
      if (cut < 0 || !names.includes(name)) {
        throw new Unclear(`--${what} ${wish}: write NAME=..., with one of these names: ${names.join(', ')}.`);
      }
      return [name, wish.slice(cut + 1).trim()];
    }),
  );
}

function amount(text: string, what: string): string {
  const number = plain(text);
  if (!number) throw new Unclear(`--${what}: “${text}” is not an amount.`);
  return number;
}

function planOf(grid: OldGrid, source: string, wishes: Wishes): Plan {
  if (!wishes.income || !wishes.names || !wishes.amounts) {
    throw new Unclear('`prepare` needs --income, --names and --amounts. `look` shows the cells.');
  }
  const income = place(grid, wishes.income);
  const incomeCell = at(grid, income);
  if (incomeCell?.formula || (incomeCell && !['number', 'empty'].includes(incomeCell.kind))) {
    throw new Unclear(
      `${wishes.income} is not a typed number. \`look ${source} ${wishes.income}\` says where it comes from.`,
    );
  }
  const names = wishes.names
    .flatMap((range) => cells(grid, range))
    .map((one) => at(grid, one)?.value.trim() ?? '');
  const amounts = wishes.amounts.flatMap((range) => cells(grid, range));
  if (names.length !== amounts.length) {
    throw new Unclear(`${names.length} names for ${amounts.length} amounts.`);
  }
  const nameless = names.findIndex((name) => !name);
  if (nameless >= 0) throw new Unclear(`There is no name for ${named(grid, amounts[nameless])}.`);
  const paid = byName(wishes.paid, names, 'paid');
  const addresses = byName(wishes.address, names, 'address');
  return {
    title:
      wishes.title ??
      basename(source)
        .replace(/\.xls[xm]$/i, '')
        .replace(/[-_]+/g, ' '),
    source: basename(source),
    income,
    before: wishes.before === undefined ? undefined : amount(wishes.before, 'before'),
    fixes: (wishes.set ?? []).map((wish) => {
      const cut = wish.lastIndexOf('=');
      if (cut < 0) throw new Unclear(`--set ${wish}: write CELL=NUMBER.`);
      return { ...place(grid, wish.slice(0, cut)), text: amount(wish.slice(cut + 1), 'set') };
    }),
    lines: amounts.map((position, i) => ({
      ...position,
      name: names[i],
      address: addresses.get(names[i]) ?? '',
      paid: paid.has(names[i]) ? amount(paid.get(names[i])!, 'paid') : undefined,
    })),
  };
}

function beforeAndAfter(plan: Plan, totals: string[], { before, after, left }: Compared) {
  const sheet = (value = '') =>
    Number.isFinite(Number(value)) ? formatAmount(fromCents(cents(value))) : value;
  table([
    ['If the contract receives', ...totals.flatMap((total) => ['', formatNumber(plain(total))])],
    ['', ...totals.flatMap(() => ['old sheet', 'contract'])],
    ...plan.lines.map(({ name }, line) => [
      name,
      ...totals.flatMap((_, i) => {
        const due = after[i][line];
        return [sheet(before[i]?.[line]), due === undefined ? '?' : formatAmount(due)];
      }),
    ]),
    ...(left.some((rest) => rest >= ONE)
      ? [['Nobody', ...left.flatMap((rest) => ['', formatAmount(rest)])]]
      : []),
  ]);
}

function changes(grid: OldGrid, plan: Plan, { report, compact }: Prepared) {
  const several = grid.sheets.length > 1;
  const on = (one: { sheet: string; cell?: string; what?: string }) =>
    `${several ? `${one.sheet}!` : ''}${one.cell ?? one.what}`;
  say('\nWhat changed in the new file:');
  say('- A new first sheet, “Live Schedule”, with the total, the names, the amounts and the addresses.');
  say(
    `- ${named(grid, plan.income)} now reads the total of that sheet${plan.before && plan.before !== '0' ? `, added to the ${formatNumber(plan.before)} of before` : ''}.`,
  );
  plan.fixes.forEach((fix) => say(`- ${named(grid, fix)} is now ${fix.text}.`));
  for (const one of report.frozen.filter(({ used }) => used || !compact)) {
    const place = locate(grid, one);
    const value = (place && at(grid, place)?.shown) ?? (formatNumber(one.value) || 'empty');
    say(
      `- ${on(one)} ${FROZEN[one.reason] ?? 'cannot be calculated'}: it is now typed, ${value}. ${one.used ? 'PAYMENTS ARE MADE FROM IT.' : 'No payment depends on it.'}`,
    );
  }
  for (const one of report.shown) {
    say(
      `- Hidden, and now shown: ${one.kind === 'sheet' ? `the sheet “${one.sheet}”` : `the ${one.kind} ${on(one)}`}.`,
    );
  }
  if (report.leftOut.length > 0)
    say(`- Left out, because no payment depends on them: ${report.leftOut.join(', ')}.`);
  if (compact)
    say(
      `- The file was too large. Only the cells that decide the payments are kept: ${report.cellsLeftOut} are left out.`,
    );
  report.reworded.forEach((one) =>
    say(`- ${on(one)} said “Total received to date”: it now adds “in this sheet”.`),
  );
  report.lost.forEach((one) => say(`- ${LOST[one]}`));
}

/** What only the owner of the sheet can answer. */
function questions(file: Uint8Array, grid: OldGrid, plan: Plan, totals: string[], left: bigint[]): string[] {
  const asked: string[] = [];
  const income = named(grid, plan.income);
  const now = at(grid, plan.income)?.value;
  const example = Number(now) > 0 ? now! : '10000';
  const { agree, rows, twice } = oneByOne(old, file, plan, example);
  if (!agree) {
    const i = rows.findIndex(({ separate, together }) => separate !== together);
    const [one, both] = [rows[i].separate, rows[i].together].map((value) => formatAmount(fromCents(value)));
    asked.push(
      `Is ${income} the total since the beginning, or one payment at a time? The contract works on the total. Two payments of ${formatNumber(example)} shared one by one give ${one} to ${plan.lines[i].name}; the contract gives ${both} for ${formatNumber(twice)}. The owner must say that this is right.`,
    );
    if (plan.fixes.length === 0) {
      asked.push(
        'Is another cell updated after each payment, such as “already paid back”? Give its value at the start with --set.',
      );
    }
  }
  if (plan.before === undefined && Number(now) > 0) {
    asked.push(
      `Was the ${formatNumber(now!)} of ${income} already shared? Then add --before ${now}: the contract only pays the money it receives itself.`,
    );
  }
  const unshared = left.findIndex((rest) => rest >= ONE);
  if (unshared >= 0) {
    asked.push(
      `Of ${formatNumber(plain(totals[unshared]))}, ${formatAmount(left[unshared])} go to nobody and would stay in the contract. Is it the fee of someone who needs a line?`,
    );
  }
  return asked;
}

async function prepare(
  source: string | undefined,
  target: string | undefined,
  wishes: Wishes,
): Promise<number> {
  const file = await open(source);
  if (!target) throw new Unclear('Where should the new file go? Give it a name after the old one.');
  if (source === target) throw new Unclear('Give the new file another name: the old one must not change.');
  const grid = gridOf(file);
  const plan = planOf(grid, source!, wishes);
  // The addresses may come later. Others stand for them while the file is tried.
  const tried = {
    ...plan,
    lines: plan.lines.map((line, i) => ({ ...line, address: standIns(plan.lines.length)[i] })),
  };
  const made = old.prepare(engine, file, tried);
  const problems =
    made.report.problems.length > 0 ? made.report.problems : made.refused ? [made.refused] : [];
  if (!made.file || problems.length > 0) {
    say('No new file: something in the old one is in the way.\n');
    problems.forEach((one) => explain(one, grid.sheets.length > 1));
    return 1;
  }
  const totals = wishes.totals?.split(/[,;]\s*(?=\d)/) ?? someTotals(at(grid, plan.income)?.value);
  const compared = compare(old, engine, file, tried, made.file, totals);
  const written = old.prepare(engine, file, { ...plan, compact: made.compact });
  await writeFile(target, written.file!);

  const missing = plan.lines.filter(({ address }) => !address).map(({ name }) => name);
  const wrong = missing.length === 0 ? written.refused : undefined;
  say(
    `${target} is written. ${wrong ? 'The contract would refuse it, see below.' : missing.length > 0 ? 'Once the addresses are there, the contract accepts it.' : 'The contract accepts it.'}\n`,
  );
  beforeAndAfter(plan, totals, compared);
  say(
    compared.agrees
      ? '\nThe contract pays the same as the old sheet.'
      : '\nNOT THE SAME: compare the two columns above before going on.',
  );
  changes(grid, plan, made);
  const asked = questions(file, grid, plan, totals, compared.left);
  if (asked.length > 0) {
    say('\nTo ask the owner of the sheet:');
    asked.forEach((one) => say(`- ${one}`));
  }
  if (wrong) {
    say('\nTo correct:');
    explain(wrong, true);
  }
  if (missing.length > 0) say(`\nAddresses to add, in the column “Stellar address”: ${missing.join(', ')}.`);
  return wrong || !compared.agrees ? 1 : 0;
}

// ----

try {
  const several = { type: 'string', multiple: true } as const;
  const { values, positionals } = parseArgs({
    allowPositionals: true,
    options: {
      help: { type: 'boolean', short: 'h' },
      income: { type: 'string' },
      names: several,
      amounts: several,
      title: { type: 'string' },
      before: { type: 'string' },
      paid: several,
      set: several,
      address: several,
      totals: { type: 'string' },
    },
  });
  const [command, first, second] = positionals;
  if (command === 'check') process.exitCode = await check(first);
  else if (command === 'look') process.exitCode = await look(first, second);
  else if (command === 'prepare') process.exitCode = await prepare(first, second, values);
  else {
    say(HELP);
    if (!values.help) process.exitCode = 2;
  }
} catch (error) {
  const isUsage = error instanceof Unclear || (error as { code?: string }).code?.startsWith('ERR_PARSE_ARGS');
  if (!isUsage) throw error;
  console.error((error as Error).message);
  process.exitCode = 2;
}
