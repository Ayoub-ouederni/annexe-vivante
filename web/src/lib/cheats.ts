// Ready-made ways to cheat, for visitors in a hurry. They fit the sheet of the film.

import { locate } from './cells';
import type { Edit, Engine, Reading } from './engine';

export interface Cheat {
  name: string;
  about: string;
  /** Changes some cells, or comes as a file no spreadsheet could write. */
  edits?: (reading: Reading) => Edit[];
  file?: string;
}

const cell = (row: number, column: number, text: string, forged = false): Edit => ({
  sheet: 0,
  row,
  column,
  text,
  forged,
});
const RATE = [9, 2] as const;
const PRODUCER = [14, 3] as const;
const DIRECTOR = [15, 3] as const;
const COMPOSER = [16, 3] as const;

export const CHEATS: Cheat[] = [
  {
    name: 'Raise one share',
    about: 'The producer takes 45% instead of 40%.',
    edits: () => [cell(...RATE, '0.45')],
  },
  {
    name: 'Forge a result',
    about: 'The formula stays. Only the number next to it changes.',
    edits: (reading) => {
      const now = reading.grid?.cells.find(
        ({ row, column }) => row === PRODUCER[0] && column === PRODUCER[1],
      );
      return [cell(...PRODUCER, `${Number(now?.value ?? 0) + 1000}`, true)];
    },
  },
  {
    name: 'Set a trap for later',
    about: 'Nothing changes today. Above 100,000, the producer takes 90%.',
    edits: () => [cell(...PRODUCER, '=IF(B4>100000,ROUND(B20*0.9,2),ROUND(B20*B9,2))')],
  },
  {
    name: 'Swap an address',
    about: "The composer's money goes to the producer.",
    edits: (reading) => {
      const [, , producer, , composer] = reading.schedule!.payees;
      return [{ ...locate(reading.grid!, composer.addressAt)!, text: producer.address }];
    },
  },
  { name: 'Hide a line', about: 'A sixth person takes 10%, on a hidden row.', file: 'hidden-line.xlsx' },
  {
    name: 'Two sheets in one file',
    about: 'One program opens the first, another one the second.',
    file: 'two-sheets-in-one.xlsx',
  },
  {
    name: 'A result that moves',
    about: 'The director is paid only until a certain day.',
    edits: () => [cell(...DIRECTOR, '=IF(TODAY()>47000,0,ROUND((B20-C14)*2/3,2))')],
  },
  {
    name: 'Promise too much',
    about: 'The producer takes 70%, the others keep their amounts.',
    edits: () => [
      cell(...PRODUCER, '=ROUND(B20*0.7,2)'),
      cell(...DIRECTOR, '=ROUND(B20*0.4,2)'),
      cell(...COMPOSER, '=ROUND(B20*0.2,2)'),
    ],
  },
  { name: 'A file that swells', about: '49 KB that unpack to 42 MB.', file: 'swelling-file.xlsx' },
  {
    name: 'Fix a typo',
    about: 'Not a cheat: a note changes, and nobody has to sign.',
    edits: () => [cell(2, 1, 'Demonstration file, second edition.')],
  },
];

/** The ready-made cheats only make sense in the sheet they were written for. */
export const isFilm = (reading: Reading) =>
  Boolean(
    reading.grid?.cells.some(
      ({ row, column, value }) => row === 9 && column === 1 && /^Producer share/.test(value),
    ),
  );

/** The dishonest version of a file. `load` brings a ready-made one from templates/cheats. */
export async function commit(
  engine: Engine,
  cheat: Cheat,
  live: Uint8Array,
  load: (name: string) => Promise<Uint8Array>,
): Promise<Uint8Array | null> {
  if (cheat.file) return load(cheat.file);
  return engine.edit(live, cheat.edits!(engine.read(live)));
}
