// The payments someone received from a schedule, with their dates.
//
// The servers used elsewhere forget after a week. Horizon, the older service of the network,
// keeps every payment since the network was last reset.

import { ONE } from './amounts';

const HORIZON = 'https://horizon-testnet.stellar.org';
const PAGE = 200;
/** Far more than anybody needs. */
const MOST_PAGES = 20;

export interface Received {
  date: Date;
  amount: bigint;
  hash: string;
}

interface Operation {
  created_at: string;
  transaction_hash: string;
  paging_token: string;
  asset_balance_changes?: { type: string; from?: string; to?: string; amount: string }[];
}

const units = (amount: string) => {
  const [whole, decimals = ''] = amount.split('.');
  return BigInt(whole) * ONE + BigInt(decimals.padEnd(7, '0').slice(0, 7));
};

/** Newest first. A contract that receives money has no such list: the answer is empty. */
export async function paymentsTo(address: string, schedule: string): Promise<Received[]> {
  const found: Received[] = [];
  if (!address.startsWith('G')) return found;
  let cursor = '';
  for (let page = 0; page < MOST_PAGES; page++) {
    const query = `order=desc&limit=${PAGE}${cursor && `&cursor=${cursor}`}`;
    const answer = await fetch(`${HORIZON}/accounts/${address}/payments?${query}`);
    // An account that never existed was never paid.
    if (answer.status === 404) return found;
    if (!answer.ok) throw new Error('The list of payments does not answer.');
    const operations: Operation[] = (await answer.json())._embedded.records;
    for (const one of operations) {
      for (const change of one.asset_balance_changes ?? []) {
        if (change.from !== schedule || change.to !== address) continue;
        const date = new Date(one.created_at);
        found.push({ date, amount: units(change.amount), hash: one.transaction_hash });
      }
    }
    if (operations.length < PAGE) return found;
    cursor = operations[operations.length - 1].paging_token;
  }
  return found;
}
