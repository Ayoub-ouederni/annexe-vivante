// Every transaction of this page, with a link to check it elsewhere.

import { EXPLORER } from '../lib/network';
import type { Schedule } from '../lib/schedule';
import type { Transaction } from '../lib/session';

export function Ledger({
  transactions,
  schedule,
}: {
  transactions: Transaction[];
  schedule: Schedule | null;
}) {
  if (transactions.length === 0 || !schedule) return null;
  return (
    <section class="ledger" id="ledger">
      <div>
        <h2>On the public ledger</h2>
        <p>
          Nothing here is a simulation. Each line is a transaction on Stellar's test network, and anyone can
          open it.
        </p>
        <p>
          <a href={`${EXPLORER}/contract/${schedule.address}`} target="_blank" rel="noreferrer">
            The contract, with its balance
          </a>
        </p>
      </div>
      <ol>
        {transactions.map(({ what, hash }) => (
          <li key={hash}>
            <a href={`${EXPLORER}/tx/${hash}`} target="_blank" rel="noreferrer">
              <span>{what}</span>
              <code>{hash.slice(0, 8)}</code>
            </a>
          </li>
        ))}
      </ol>
    </section>
  );
}
