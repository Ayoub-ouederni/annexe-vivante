import type { Grid, Place } from './engine';

export interface Position {
  sheet: number;
  row: number;
  column: number;
}

/** 1 is `A`, 27 is `AA`. */
export function columnName(column: number): string {
  let name = '';
  for (let rest = column; rest > 0; rest = Math.floor((rest - 1) / 26)) {
    name = String.fromCharCode(65 + ((rest - 1) % 26)) + name;
  }
  return name;
}

export const cellName = ({ row, column }: { row: number; column: number }) => `${columnName(column)}${row}`;

/** Where a cell is, from the name of its sheet and its own. */
export function locate(grid: Grid, { sheet, cell }: Place): Position | null {
  const match = /^([A-Z]{1,3})(\d+)$/.exec(cell);
  const index = grid.sheets.indexOf(sheet);
  if (!match || index < 0) return null;
  const column = [...match[1]].reduce((sum, letter) => sum * 26 + letter.charCodeAt(0) - 64, 0);
  return { sheet: index, row: Number(match[2]), column };
}
