// Any Stellar asset, through the contract that comes with it.

import { Address, Asset, nativeToScVal, Operation, scValToNative, type xdr } from '@stellar/stellar-sdk';
import { ONE } from './amounts';
import type { Deployment } from './deployment';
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

/** What a schedule can pay with, and how somebody gets some of it for a try. */
export interface Currency {
  asset: Asset;
  address: string;
  /** Fills the pocket of the buyer. */
  fill(network: Network, buyer: Signer): Promise<Receipt>;
}

/** The asset of the demonstration, without any value. See contracts/faucet. */
export const demonstration = ({ token, faucet }: Deployment): Currency => ({
  asset: new Asset(token.code, token.issuer),
  address: token.address,
  fill: (network, buyer) => {
    const args = [address(buyer.address), amount(500_000n * ONE)];
    return network.invoke(
      Operation.invokeContractFunction({ contract: faucet, function: 'drip', args }),
      buyer,
    );
  },
});

/** For somebody who comes with their own wallet: opens it to a currency, and puts some in it. */
export async function takeSome(currency: Currency, network: Network, who: Signer): Promise<Receipt> {
  await network.send([Operation.changeTrust({ asset: currency.asset })], who);
  return currency.fill(network, who);
}

const USDC = new Asset('USDC', 'GBBD47IF6LWK7P7MDEVSCWR7DPUWV3NY3DTQEVFL4NAT4AQH3ZLLFLA5');

/** Circle's own test dollars, bought with test lumens on the exchange of the test network. */
export const testDollars: Currency = {
  asset: USDC,
  address: 'CBIELTK6YBZJU5UP2WWQEUCYKLPU6AUNZ2BQ4WWFEIE3USCIHMXQDAMA',
  fill: (network, buyer) =>
    network.send(
      [
        Operation.pathPaymentStrictReceive({
          sendAsset: Asset.native(),
          sendMax: '45',
          destination: buyer.address,
          destAsset: USDC,
          destAmount: '18.40',
        }),
      ],
      buyer,
    ),
};
