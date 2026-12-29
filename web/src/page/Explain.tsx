// "Why do I get this?" The formulas of the sheet, one after the other, with its own words.

import { useMemo, useState } from 'preact/hooks';
import { formatAmount, formatNumber, ONE, parseAmount } from '../lib/amounts';
import type { Engine, ExplainedCell, Piece, Reading } from '../lib/engine';
import { Chart, rangeFor } from './Chart';
import { colourOf, shortName } from './people';

interface Props {
  engine: Engine;
  file: Uint8Array;
  reading: Reading;
  received: bigint;
  /** The file is not the active version: it is only proposed. */
  proposed: boolean;
  line: number;
  onLine: (line: number) => void;
}

function Named({ cell }: { cell: ExplainedCell }) {
  return (
    <span class="named" title={`${cell.sheet}, ${cell.cell}`}>
      <b>{formatNumber(cell.value)}</b>
      <small>{cell.label || cell.cell}</small>
    </span>
  );
}

const SIGNS: Record<string, string> = { '*': '×', '-': '−', '/': '÷' };

/** Pieces that must stay on the same line: a sign and what follows it, up to the next comma. */
function groups(pieces: Piece[]): Piece[][] {
  const found: Piece[][] = [];
  let open = false;
  for (const piece of pieces) {
    const isSign = /^([-+*/&^=<>]|<=|>=|<>)$/.test(piece.text);
    if (!open || isSign) found.push([]);
    found.at(-1)!.push(piece);
    open = piece.text !== ',';
  }
  return found;
}

function Formula({ pieces }: { pieces: Piece[] }) {
  return (
    <span class="written">
      {groups(pieces).map((group, i) => (
        <span key={i}>
          {group.map((piece, j) => {
            if (piece.cells?.length === 1) return <Named key={j} cell={piece.cells[0]} />;
            if (piece.count === undefined) return <span key={j}>{SIGNS[piece.text] ?? piece.text}</span>;
            return (
              <span key={j} class="named" title={piece.cells?.map((cell) => cell.value).join(', ')}>
                <b>{piece.text}</b>
                <small>{piece.count} cells</small>
              </span>
            );
          })}
        </span>
      ))}
    </span>
  );
}

export function Explain({ engine, file, reading, received, proposed, line, onLine }: Props) {
  const payees = reading.schedule!.payees;
  const example = parseAmount(reading.schedule!.totalInFile) ?? 1000n * ONE;
  const [chosen, setChosen] = useState<bigint | null>(null);
  const total = chosen ?? (received > 0n ? received : example);
  const [typing, setTyping] = useState<string | null>(null);
  const most = rangeFor(received, example);

  const who = Math.min(line, payees.length - 1);
  const shares = useMemo(() => engine.dues(file, total) ?? [], [engine, file, total]);
  const explained = useMemo(() => engine.explain(file, who, total), [engine, file, who, total]);
  // Someone with two lines has one share, in the colour of the first.
  const lineOf = (address: string) => payees.findIndex((payee) => payee.address === address);
  const due = explained?.steps.at(-1)?.value ?? explained?.typed[0]?.value ?? '0';

  return (
    <section class="explain" id="explain">
      <div class="words">
        <h2>
          Why {proposed ? 'would' : 'does'} {shortName(payees[who].name)} get this?
        </h2>
        <div class="who" role="group" aria-label="Person">
          {payees.map((payee, i) => (
            <button key={i} aria-pressed={i === who} onClick={() => onLine(i)}>
              <i style={{ '--colour': colourOf(i) }} />
              {shortName(payee.name)}
            </button>
          ))}
        </div>
        <ol class="steps">
          {explained?.steps.map((step) => (
            <li key={step.cell}>
              <span class="label">
                {step.label || step.cell}
                <small>{step.cell}</small>
              </span>
              <Formula pieces={step.pieces} />
              <b class="result">{formatNumber(step.value)}</b>
            </li>
          ))}
        </ol>
        <p class="answer">
          <i style={{ '--colour': colourOf(who) }} />
          {proposed ? 'With this file, ' : ''}
          {Number(due) >= 0 ? (
            <>
              {shortName(payees[who].name)} must have received <b>{formatNumber(due)}</b> since the beginning.
              The contract pays what is missing.
            </>
          ) : (
            <>
              <b>{formatNumber(due)}</b> is not an amount. This line gets nothing until it is corrected.
            </>
          )}
        </p>
      </div>
      <div class="picture">
        <h3>
          If the total is{' '}
          <input
            id="total"
            inputMode="decimal"
            aria-label="Total received"
            size={Math.max(6, (typing ?? formatAmount(total)).length)}
            value={typing ?? formatAmount(total)}
            onInput={(event) => {
              setTyping(event.currentTarget.value);
              const amount = parseAmount(event.currentTarget.value);
              if (amount) setChosen(amount);
            }}
            onBlur={() => setTyping(null)}
          />
        </h3>
        <Chart
          engine={engine}
          file={file}
          total={total}
          received={received}
          most={most}
          colour={(address) => colourOf(lineOf(address))}
          onTotal={(value) => {
            setTyping(null);
            setChosen(value);
          }}
        />
        <ul class="shares">
          {shares.map((share) => (
            <li key={share.address}>
              <i style={{ '--colour': colourOf(lineOf(share.address)) }} />
              <span>{shortName(share.name)}</span>
              <b>{formatAmount(share.due)}</b>
            </li>
          ))}
        </ul>
        <p class="hint">
          Drag the line. Every amount comes from the formulas of the file.{' '}
          {chosen !== null && received > 0n && (
            <button class="link" onClick={() => setChosen(null)}>
              Back to {formatAmount(received)}, received so far
            </button>
          )}
        </p>
      </div>
    </section>
  );
}
