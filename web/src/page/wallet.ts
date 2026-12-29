// Real wallets. The library is large: it is only loaded by those who connect one.

import { StellarWalletsKit } from '@creit.tech/stellar-wallets-kit/sdk';
import { Networks } from '@creit.tech/stellar-wallets-kit/types';
import { ALBEDO_ID, AlbedoModule } from '@creit.tech/stellar-wallets-kit/modules/albedo';
import { HanaModule } from '@creit.tech/stellar-wallets-kit/modules/hana';
import { LobstrModule } from '@creit.tech/stellar-wallets-kit/modules/lobstr';
import { RabetModule } from '@creit.tech/stellar-wallets-kit/modules/rabet';
import { VarialModule } from '@creit.tech/stellar-wallets-kit/modules/varial';
import { XBULL_ID, xBullModule } from '@creit.tech/stellar-wallets-kit/modules/xbull';
import { PASSPHRASE, type Signer } from '../lib/network';

StellarWalletsKit.init({
  network: Networks.TESTNET,
  modules: [
    new VarialModule(),
    new xBullModule(),
    new AlbedoModule(),
    new LobstrModule(),
    new RabetModule(),
    new HanaModule(),
  ],
});

/** The wallets this browser can use first. */
export async function listWallets() {
  const wallets = await StellarWalletsKit.refreshSupportedWallets();
  return wallets
    .sort((a, b) => Number(b.isAvailable) - Number(a.isAvailable))
    .map((wallet) => ({ ...wallet, onItsSite: opensItsSite(wallet.id) }));
}

/** These two need no extension: they open their own page. */
const opensItsSite = (id: string) => id === ALBEDO_ID || (id === XBULL_ID && !('xBullSDK' in window));

export async function openWallet(id: string): Promise<Signer> {
  StellarWalletsKit.setWallet(id);
  const { address } = await StellarWalletsKit.fetchAddress();
  // Not every wallet can tell its network. Those that cannot will say no when they sign.
  const network = await StellarWalletsKit.getNetwork().catch(() => null);
  if (network?.networkPassphrase && network.networkPassphrase !== PASSPHRASE) {
    throw new Error('This wallet is on another network. Switch it to the test network and try again.');
  }
  return {
    address,
    signTransaction: (xdr, options) =>
      StellarWalletsKit.signTransaction(xdr, { networkPassphrase: PASSPHRASE, address, ...options }),
    signAuthEntry: (entry, options) =>
      StellarWalletsKit.signAuthEntry(entry, { networkPassphrase: PASSPHRASE, address, ...options }),
  };
}
