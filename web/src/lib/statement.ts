// The statement of one person, as a PDF: what they received and when, and what they are owed.

import { PDFDocument, rgb, StandardFonts, type PDFFont, type PDFImage, type PDFPage } from 'pdf-lib';
import { formatAmount } from './amounts';
import { EXPLORER } from './network';
import type { Received } from './past';

export interface Statement {
  title: string;
  name: string;
  address: string;
  schedule: string;
  currency: string;
  /** Everything the project received, and the share of this person in it. */
  income: bigint;
  due: bigint;
  paid: bigint;
  /** Paid to them, but their account could not take it yet. */
  held: bigint;
  /** What they had received elsewhere, if the sheet says so. */
  before?: string;
  /** Newest first. */
  payments: Received[];
  made: Date;
}

const [WIDTH, HEIGHT, EDGE] = [595, 842, 56];
const [INK, SOFT, GREEN] = [rgb(0.07, 0.14, 0.11), rgb(0.33, 0.4, 0.36), rgb(0.05, 0.23, 0.18)];
const RULE = rgb(0.83, 0.87, 0.82);

export const day = (date: Date) =>
  date.toLocaleDateString('en-GB', { day: 'numeric', month: 'long', year: 'numeric', timeZone: 'UTC' });

/** Still to be paid. Never less than nothing. */
export const owed = ({ due, paid, held }: Pick<Statement, 'due' | 'paid' | 'held'>) =>
  due > paid + held ? due - paid - held : 0n;

export async function writeStatement(one: Statement): Promise<Uint8Array> {
  const pdf = await PDFDocument.create();
  pdf.setTitle(`${one.title}: statement for ${one.name}`);
  pdf.setCreationDate(one.made);
  const [normal, bold] = await Promise.all(
    [StandardFonts.Helvetica, StandardFonts.HelveticaBold].map((font) => pdf.embedFont(font)),
  );
  let page: PDFPage = pdf.addPage([WIDTH, HEIGHT]);
  let y = HEIGHT - EDGE;

  interface Look {
    x?: number;
    size?: number;
    font?: PDFFont;
    color?: ReturnType<typeof rgb>;
    /** Ends at this place instead of starting at `x`. */
    right?: number;
  }
  const write = async (
    text: string,
    { x = EDGE, size = 11, font = normal, color = INK, right }: Look = {},
  ) => {
    if (canWrite(font, text)) {
      const wide = font.widthOfTextAtSize(text, size);
      const at = right === undefined ? x : right - wide;
      // A long name gets smaller letters rather than none.
      const fits = Math.min(1, (WIDTH - EDGE - x) / wide);
      page.drawText(text, { x: at, y, size: size * fits, font, color });
      return;
    }
    // The fonts of every PDF reader only know western letters. The browser knows the others.
    const picture = await draw(pdf, text, size, font === bold);
    const fits = Math.min(1, (WIDTH - EDGE - x) / picture.width);
    picture.width *= fits;
    picture.height *= fits;
    const at = right === undefined ? x : right - picture.width;
    page.drawImage(picture.image, {
      x: at,
      y: y - size * 0.35,
      width: picture.width,
      height: picture.height,
    });
  };
  const rule = (color = RULE) =>
    page.drawLine({ start: { x: EDGE, y }, end: { x: WIDTH - EDGE, y }, thickness: 0.8, color });
  const end = WIDTH - EDGE;

  await write('Statement', { size: 10, color: SOFT });
  y -= 28;
  await write(one.name, { size: 24, font: bold, color: GREEN });
  y -= 20;
  await write(one.title, { size: 13 });
  y -= 18;
  await write(`On ${day(one.made)}. Amounts in ${one.currency}.`, { size: 10, color: SOFT });

  y -= 34;
  const facts: [string, bigint, boolean][] = [
    ['Received by the contract since it began', one.income, false],
    ['Your share of it', one.due, false],
    ['Already paid to you', one.paid, false],
    ['Kept for you until you collect it', one.held, false],
    ['Still owed to you', owed(one), true],
  ];
  for (const [words, amount, strong] of facts) {
    const font = strong ? bold : normal;
    await write(words, { font });
    await write(formatAmount(amount), { font, right: end });
    y -= 8;
    rule();
    y -= 17;
  }
  if (one.before) {
    await write(`Before this contract, according to the sheet: ${one.before}`, { size: 10, color: SOFT });
    y -= 17;
  }

  y -= 16;
  await write('Payments', { size: 15, font: bold, color: GREEN });
  y -= 22;
  if (one.payments.length === 0) {
    await write(one.paid > 0n ? 'The dates are not known.' : 'None yet.', { color: SOFT });
    y -= 20;
  }
  for (const payment of one.payments) {
    if (y < EDGE + 90) {
      page = pdf.addPage([WIDTH, HEIGHT]);
      y = HEIGHT - EDGE;
    }
    await write(day(payment.date));
    await write(`transaction ${payment.hash.slice(0, 12)}`, { x: EDGE + 170, size: 9, color: SOFT });
    await write(formatAmount(payment.amount), { right: end });
    y -= 8;
    rule();
    y -= 17;
  }
  const dated = one.payments.reduce((sum, { amount }) => sum + amount, 0n);
  if (one.payments.length > 0 && dated !== one.paid) {
    const rest = formatAmount(one.paid - dated);
    await write(`Not in this list, because their date is not known: ${rest}`, { size: 10, color: SOFT });
    y -= 20;
  }

  y = EDGE + 44;
  rule();
  const notes = [
    `Paid by the contract ${one.schedule}`,
    `to ${one.address}`,
    `Anyone can check it: ${EXPLORER}/contract/${one.schedule}`,
    'Test network: this money has no value. This is not a tax or legal document.',
  ];
  for (const note of notes) {
    y -= 12;
    await write(note, { size: 7.5, color: SOFT });
  }
  return pdf.save();
}

function canWrite(font: PDFFont, text: string): boolean {
  try {
    font.encodeText(text);
    return true;
  } catch {
    return false;
  }
}

/** A line of text as a picture, four times larger so that it prints well. */
async function draw(pdf: PDFDocument, text: string, size: number, isBold: boolean) {
  const SCALE = 4;
  const canvas = document.createElement('canvas');
  const font = `${isBold ? 700 : 400} ${size * SCALE}px Helvetica, Arial, sans-serif`;
  const pen = canvas.getContext('2d')!;
  pen.font = font;
  canvas.width = Math.ceil(pen.measureText(text).width) + 2;
  canvas.height = Math.ceil(size * SCALE * 1.5);
  pen.font = font;
  pen.fillStyle = isBold ? '#0d3b2e' : '#12241b';
  pen.textBaseline = 'alphabetic';
  pen.fillText(text, 0, size * SCALE * 1.15);
  const image: PDFImage = await pdf.embedPng(canvas.toDataURL('image/png'));
  return { image, width: canvas.width / SCALE, height: canvas.height / SCALE };
}
