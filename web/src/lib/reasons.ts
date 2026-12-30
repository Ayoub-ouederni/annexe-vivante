// The reasons of docs/REFUSALS.md, for people.

import { formatNumber } from './amounts';
import type { Refusal } from './engine';

const REASONS: Record<string, string> = {
  not_a_workbook: 'This is not an .xlsx file. Open it in your spreadsheet and save it as .xlsx.',
  password_protected: 'The file is protected by a password: nobody could read what they sign.',
  archive_damaged: 'The file contradicts itself: two programs could read two different things.',
  duplicate_part:
    'The file holds two parts with the same name. One program would open the first sheet, another one the second.',
  macros_inside: 'The file contains a program.',
  linked_workbook: 'The file reads another workbook, which nobody signed.',
  xml_damaged: 'A part of the file is not written as the format requires.',
  file_too_large:
    'Once unpacked, the file is far larger than it looks. The contract stopped before opening it.',
  too_many_cells: 'More than 1,500 cells hold something.',
  too_much_work: 'Reading this file would not fit in one transaction.',
  hidden_sheet: 'A sheet is hidden.',
  hidden_row: 'A row holds something, and is hidden from the people who sign.',
  hidden_column: 'A column holds something, and is hidden from the people who sign.',
  hidden_by_merge: 'A cell holds something under a merged one, where nobody can see it.',
  unknown_function: 'The contract does not know this function, and does not guess.',
  changes_by_itself: 'This formula changes by itself: two people opening the file would see two results.',
  unsupported_formula: 'Something in this formula is not supported.',
  circular_formula: 'This cell depends on itself.',
  bad_names: 'A name in this workbook has two meanings.',
  number_out_of_range: 'A number is too large or too precise to be read exactly.',
  never_calculated: 'This file was never calculated by a spreadsheet. Open it, save it, and try again.',
  value_forged: 'The result stored in the file is not what its formula gives.',
  total_missing: 'No cell says “Total received to date”.',
  total_twice: 'Two cells say “Total received to date”.',
  total_not_typed: 'The cell next to “Total received to date” must hold a typed number.',
  table_missing: 'No row has the three headers “Payee”, “Due to date” and “Stellar address”.',
  table_twice: 'Two rows have the headers of the table.',
  no_payees: 'The table is empty.',
  too_many_payees: 'The table has more than 40 lines.',
  payee_unnamed: 'A line has an address and no name.',
  bad_address: 'This address is missing, mistyped, or comes from a formula that could change it one day.',
  due_not_a_number: 'For some total, this amount is not a number.',
  due_negative: 'For some total, this amount is negative.',
  pays_too_much: 'For some total, the lines add up to more than the money received.',
};

export const reasonText = ({ reason }: Refusal) => REASONS[reason] ?? 'The contract refuses this file.';

/** `pays_too_much` says `for a total of 18400`. */
export const totalOf = (expected: string) => formatNumber(expected.replace(/^.* /, ''));

/** The note written in red next to the cell. */
export function pencilNote({ reason, found, expected }: Refusal): string {
  if (reason === 'value_forged') return `should be ${formatNumber(expected)}`;
  if (reason === 'pays_too_much') return `${formatNumber(found)} for ${totalOf(expected)}?`;
  if (reason === 'changes_by_itself' || reason === 'unknown_function') return `${found}?`;
  return 'no';
}
