// How each person of a schedule looks: a colour on the charts, a hand for the signature.

/** Checked for colour blindness in this order. Names are always written next to them. */
const COLOURS = ['#2b66d9', '#0e9a6b', '#d98a00', '#8a4fd0', '#d1478f'];
/** With the size at which they look alike. */
const HANDS = [
  { fontFamily: 'Mr Dafoe', fontSize: '28px' },
  { fontFamily: 'Homemade Apple', fontSize: '21px' },
  { fontFamily: 'Mrs Saint Delafield', fontSize: '34px' },
  { fontFamily: 'Zeyada', fontSize: '30px' },
  { fontFamily: 'La Belle Aurore', fontSize: '26px' },
];

export const colourOf = (line: number) => COLOURS[line] ?? '#7d877f';
export const handOf = (line: number) => HANDS[line % HANDS.length];

/** `Maya Lind, producer` signs `Maya Lind`. A long name signs with its first word. */
export function signatureOf(name: string): string {
  const whole = name.split(',')[0];
  return whole.length > 16 ? whole.split(' ')[0] : whole;
}
/** And answers to `Maya`. A company keeps its whole name. */
export const shortName = (name: string) => (name.includes(',') ? name.split(/[ ,]/)[0] : name);

/** `Tom`, `Tom and Ines`, `Tom, Ines and Investors`. */
export function listNames(names: string[]): string {
  if (names.length < 2) return names.join('');
  return `${names.slice(0, -1).join(', ')} and ${names[names.length - 1]}`;
}
