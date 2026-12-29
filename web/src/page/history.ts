// The past of a schedule, in words.

import { useEffect, useRef, useState } from 'preact/hooks';
import { formatAmount } from '../lib/amounts';
import { History, type Moment } from '../lib/history';
import type { Network } from '../lib/network';
import type { Said } from '../lib/schedule';
import type { Case } from './case';
import { listNames, shortName } from './people';

/** Asks again each time the contract was read again. */
export function useHistory(network: Network, address: string | undefined, known: Case | null): Moment[] {
  const history = useRef<History | null>(null);
  const [moments, setMoments] = useState<Moment[]>([]);
  useEffect(() => {
    if (!address || !known) return;
    history.current ??= new History(network, address, known.status.token);
    // The past is a bonus: without it, the rest of the page still works.
    history.current.update().then(setMoments, console.warn);
  }, [network, address, known]);
  return moments;
}

export function describe({ said, arrived, left }: Moment, nameOf: (address: string) => string): string {
  const who = (address: string) => shortName(nameOf(address));
  const all = <N extends Said['name']>(name: N) =>
    said.filter((one): one is Extract<Said, { name: N }> => one.name === name);
  const [refused] = all('refused');
  if (refused) {
    const { cell, reason } = refused.refusal;
    return `File refused${cell ? ` at ${cell}` : ''}: ${reason.replace(/_/g, ' ')}`;
  }
  const [cancelled] = all('cancelled');
  if (cancelled) return 'Proposal withdrawn';
  const [claimed] = all('claimed');
  if (claimed) return `${formatAmount(claimed.amount)} claimed by ${who(claimed.to)}`;

  const parts: string[] = [];
  const [proposed] = all('proposed');
  if (proposed) parts.push(`File proposed by ${who(proposed.by)}`);
  else if (all('signed').length > 0) {
    parts.push(`Signed by ${listNames(all('signed').map(({ by }) => who(by)))}`);
  }
  const [activated] = all('activated');
  if (activated) parts.push(`version ${activated.version} is active`);
  if (arrived > 0n) parts.push(`${formatAmount(arrived)} arrive`);
  const shared = left + all('held').reduce((sum, { amount }) => sum + amount, 0n);
  if (shared > 0n) parts.push(`${formatAmount(shared)} shared`);
  const text = parts.join(', ') || 'Another call of the contract';
  return text[0].toUpperCase() + text.slice(1);
}
