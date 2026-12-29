// One amount of money, cut between people.

import { formatAmount } from '../lib/amounts';
import { colourOf, shortName } from './people';

export interface Cut {
  line: number;
  name: string;
  amount: bigint;
  held?: boolean;
}

export function Strip({ cuts }: { cuts: Cut[] }) {
  const total = cuts.reduce((sum, cut) => sum + cut.amount, 0n);
  if (total === 0n) return null;
  return (
    <figure class="strip">
      <div aria-hidden="true">
        {cuts
          .filter((cut) => cut.amount > 0n)
          .map((cut) => (
            <i
              key={cut.line}
              class={cut.held ? 'held' : ''}
              style={{ flexGrow: Number((cut.amount * 10_000n) / total), '--colour': colourOf(cut.line) }}
            />
          ))}
      </div>
      <ul>
        {cuts.map((cut) => (
          <li key={cut.line} class={cut.amount === 0n ? 'none' : ''}>
            <i style={{ '--colour': colourOf(cut.line) }} />
            <span>
              {shortName(cut.name)}
              {cut.held && <small> held</small>}
            </span>
            <b>{cut.amount === 0n ? '0' : `+${formatAmount(cut.amount)}`}</b>
          </li>
        ))}
      </ul>
    </figure>
  );
}
