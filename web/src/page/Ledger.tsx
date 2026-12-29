// Every transaction of this page, the last one first, with a link to check it elsewhere.

import { useState } from 'preact/hooks';
import { EXPLORER } from '../lib/network';
import type { Schedule } from '../lib/schedule';
import type { Transaction } from '../lib/session';

/** A contract that has lived long keeps the others behind a button. */
const MOST = 16;

export function Ledger({
  transactions,
  schedule,
}: {
  transactions: Transaction[];
  schedule: Schedule | null;
}) {
  const [all, setAll] = useState(false);
  if (transactions.length === 0 || !schedule) return null;
  const more = all ? 0 : transactions.length - MOST;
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
      <div>
        <ol>
          {transactions.slice(0, all ? undefined : MOST).map(({ what, hash }) => (
            <li key={hash}>
              <a href={`${EXPLORER}/tx/${hash}`} target="_blank" rel="noreferrer">
                <span>{what}</span>
                <code>{hash.slice(0, 8)}</code>
              </a>
            </li>
          ))}
        </ol>
        {more > 0 && (
          <button class="link" onClick={() => setAll(true)}>
            Show {more} more
          </button>
        )}
      </div>
    </section>
  );
}
