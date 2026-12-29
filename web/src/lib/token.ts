// Any Stellar asset, through the contract that comes with it.

import { Address, nativeToScVal, Operation, scValToNative, type xdr } from '@stellar/stellar-sdk';
import type { Network, Receipt, Signer } from './network';

const address = (text: string) => Address.fromString(text).toScVal();
const amount = (units: bigint) => nativeToScVal(units, { type: 'i128' });

export class Token {
  constructor(
    private readonly network: Network,
    readonly address: string,
  ) {}

  private call(name: string, ...args: xdr.ScVal[]): xdr.Operation {
    return Operation.invokeContractFunction({ contract: this.address, function: name, args });
  }

  /** An ordinary transfer. This is how money arrives in a schedule. */
  transfer(from: Signer, to: string, units: bigint): Promise<Receipt> {
    return this.network.invoke(
      this.call('transfer', address(from.address), address(to), amount(units)),
      from,
    );
  }

  async symbol(): Promise<string> {
    return scValToNative(await this.network.read(this.call('symbol')));
  }

  /** What someone has. `null` if they never opened their account to this asset. */
  async balance(of: string): Promise<bigint | null> {
    return this.network.read(this.call('balance', address(of))).then(scValToNative, () => null);
  }

  /** Gives the right to create this asset to a contract, for good. */
  setAdministrator(by: Signer, to: string): Promise<Receipt> {
    return this.network.invoke(this.call('set_admin', address(to)), by);
  }
}

/** Takes some of the demonstration asset. See contracts/faucet. */
export function drip(network: Network, faucet: string, to: Signer, units: bigint): Promise<Receipt> {
  const args = [address(to.address), amount(units)];
  return network.invoke(Operation.invokeContractFunction({ contract: faucet, function: 'drip', args }), to);
}
