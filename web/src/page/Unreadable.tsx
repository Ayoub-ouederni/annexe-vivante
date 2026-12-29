import type { Refusal } from '../lib/engine';

/** In place of the sheet, when the contract stops before its cells. */
export const Unreadable = ({ refusal }: { refusal: Refusal }) => (
  <div class="unreadable">
    <p>The contract stopped {refusal.cell ? `at ${refusal.cell}` : 'here'}.</p>
    {refusal.found && <code>{refusal.found}</code>}
  </div>
);
