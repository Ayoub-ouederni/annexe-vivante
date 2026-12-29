// The line above the sheet: what the selected cell holds, and a way to change it.

import { useRef, useState } from 'preact/hooks';
import { cellName, type Position } from '../lib/cells';
import type { Cell } from '../lib/engine';

interface Props {
  cell: Cell | undefined;
  at: Position;
  /** Absent when this visitor cannot propose anything. */
  onEdit?: (text: string, forged: boolean) => void;
}

const contentOf = (cell: Cell | undefined) => (cell?.formula ? `=${cell.formula}` : (cell?.value ?? ''));

/** A new bar for each cell, and each time its content changes. */
export const barKey = (at: Position, cell: Cell | undefined) =>
  [at.sheet, at.row, at.column, cell?.value, cell?.formula].join(':');

export function FormulaBar({ cell, at, onEdit }: Props) {
  const [text, setText] = useState(contentOf(cell));
  const [forged, setForged] = useState(false);
  const input = useRef<HTMLInputElement>(null);
  const canForge = Boolean(cell?.formula);
  const original = forged ? (cell?.value ?? '') : contentOf(cell);

  const commit = () => {
    if (onEdit && text !== original) onEdit(text, forged);
  };
  return (
    <form
      class="formula-bar"
      onSubmit={(event) => {
        event.preventDefault();
        commit();
        input.current?.blur();
      }}
    >
      <output>{cellName(at)}</output>
      <label>
        <span class="sr">Content of the cell</span>
        <input
          ref={input}
          id="formula"
          value={text}
          readOnly={!onEdit}
          spellcheck={false}
          autocomplete="off"
          onInput={(event) => setText(event.currentTarget.value)}
          onKeyDown={(event) => event.key === 'Escape' && setText(original)}
        />
      </label>
      {onEdit && canForge && (
        <label class="forge" title="Keeps the formula and changes the result stored next to it">
          <input
            type="checkbox"
            checked={forged}
            onChange={(event) => {
              const on = event.currentTarget.checked;
              setForged(on);
              setText(on ? (cell?.value ?? '') : contentOf(cell));
            }}
          />
          Forge the result
        </label>
      )}
      {onEdit && text !== original && <button type="submit">Change</button>}
    </form>
  );
}
