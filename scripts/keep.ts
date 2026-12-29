// What everything on the test network needs to stay readable for about six months.

import { Address, Contract, xdr } from '@stellar/stellar-sdk';
import { fromHex, sha256 } from '../web/src/lib/bytes';
import type { Deployment } from '../web/src/lib/deployment';
import type { Network, Signer } from '../web/src/lib/network';
import { Schedule } from '../web/src/lib/schedule';
import { read } from './terminal';

const codeKey = (hash: Uint8Array) => xdr.LedgerKey.contractCode(new xdr.LedgerKeyContractCode({ hash }));
const contractKey = (address: string) => new Contract(address).getFootprint();
const balanceKey = (token: string, of: string) =>
  xdr.LedgerKey.contractData(
    new xdr.LedgerKeyContractData({
      contract: Address.fromString(token).toScAddress(),
      key: xdr.ScVal.scvVec([xdr.ScVal.scvSymbol('Balance'), Address.fromString(of).toScVal()]),
      durability: xdr.ContractDataDurability.persistent,
    }),
  );

/** The code of the schedules, the faucet, the asset and the example with all its data. */
export async function keepAlive(network: Network, deployment: Deployment, by: Signer): Promise<void> {
  const { codeHash, faucet, token, example } = deployment;
  const faucetHash = await sha256(await read('prebuilt/faucet.wasm'));
  await network.keep([codeKey(fromHex(codeHash))], by);
  await network.keep(
    [
      codeKey(faucetHash),
      contractKey(faucet),
      contractKey(token.address),
      balanceKey(token.address, example.address),
    ],
    by,
  );
  await new Schedule(network, example.address).extend(by);
}
