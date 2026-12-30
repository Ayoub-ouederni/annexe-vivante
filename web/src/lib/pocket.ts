// A wallet for a try, made in this browser. It only exists on the test network, where money is
// worth nothing. So anybody can sign from a phone, without installing anything.

import { contract, Keypair, Operation } from '@stellar/stellar-sdk';
import type { Deployment } from './deployment';
import { PASSPHRASE, type Network, type Signer } from './network';
import { demonstration } from './token';

const PLACE = 'live-schedule/wallet';

const signer = (secret: string): Signer => new contract.KeypairSigner(Keypair.fromSecret(secret), PASSPHRASE);

/** The one this browser already has. */
export function savedPocket(): Signer | null {
  try {
    const secret = localStorage.getItem(PLACE);
    return secret ? signer(secret) : null;
  } catch {
    return null;
  }
}

/** Opens an account, ready to receive demonstration dollars. */
export async function makePocket(network: Network, deployment: Deployment): Promise<Signer> {
  const known = savedPocket();
  const secret = known ? null : Keypair.random().secret();
  const mine = known ?? signer(secret!);
  if (secret) localStorage.setItem(PLACE, secret);
  if (!(await network.exists(mine.address))) await network.fund(mine.address);
  await network.send([Operation.changeTrust({ asset: demonstration(deployment).asset })], mine);
  return mine;
}
