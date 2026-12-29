// What happened to a schedule, as the network remembers it: about a week.

import { Address, nativeToScVal, scValToNative, type rpc } from '@stellar/stellar-sdk';
import type { Network } from './network';
import { readEvent, type Said } from './schedule';

/** One transaction. */
export interface Moment {
  hash: string;
  said: Said[];
  /** Money that came into the contract, and money that left it. */
  arrived: bigint;
  left: bigint;
}

export class History {
  private moments = new Map<string, Moment>();
  private cursor?: string;
  private readonly filters: rpc.Api.EventFilter[];

  constructor(
    private readonly network: Network,
    private readonly schedule: string,
    token: string,
  ) {
    const transfer = nativeToScVal('transfer', { type: 'symbol' }).toXdr('base64');
    const self = Address.fromString(schedule).toScVal().toXdr('base64');
    this.filters = [
      { type: 'contract', contractIds: [schedule] },
      {
        type: 'contract',
        contractIds: [token],
        topics: [
          [transfer, '*', self, '*'],
          [transfer, self, '*', '*'],
        ],
      },
    ];
  }

  /** Asks for what is new, and returns everything, oldest first. */
  async update(): Promise<Moment[]> {
    const { events, cursor } = await this.network.events(this.filters, this.cursor);
    this.cursor = cursor;
    for (const event of events) {
      const hash = event.txHash;
      const moment = this.moments.get(hash) ?? { hash, said: [], arrived: 0n, left: 0n };
      this.moments.set(hash, moment);
      if (event.contractId?.contractId() === this.schedule) {
        const said = readEvent(event);
        if (said) moment.said.push(said);
        continue;
      }
      const data = scValToNative(event.value);
      const amount: bigint = typeof data === 'bigint' ? data : data.amount;
      if (scValToNative(event.topic[2]) === this.schedule) moment.arrived += amount;
      else moment.left += amount;
    }
    return [...this.moments.values()];
  }
}
