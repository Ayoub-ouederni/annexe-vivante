// Two people with a wallet of their own. No extension can be installed here, so a stand-in
// answers the page as Freighter (now Varial) does, and signs for real.

import { readFile } from 'node:fs/promises';
import { expect, test, type Browser } from '@playwright/test';
import { Keypair, Networks, TransactionBuilder } from '@stellar/stellar-sdk';
import { Engine } from '../src/lib/engine';

/** A new visitor, with this key in their wallet. */
async function visitor(browser: Browser, key: Keypair) {
  const page = await (await browser.newContext()).newPage();
  page.on('pageerror', (error) => {
    throw error;
  });
  await page.exposeFunction('standInSign', (xdr: string) => {
    const transaction = TransactionBuilder.fromXdr(xdr, Networks.TESTNET);
    transaction.sign(key);
    return transaction.toXdr();
  });
  await page.addInitScript(
    ({ publicKey, networkPassphrase }) => {
      const answers: Record<string, (request: { transactionXdr: string }) => unknown> = {
        REQUEST_CONNECTION_STATUS: () => ({ isConnected: true }),
        REQUEST_ALLOWED_STATUS: () => ({ isAllowed: true }),
        REQUEST_ACCESS: () => ({ publicKey }),
        REQUEST_PUBLIC_KEY: () => ({ publicKey }),
        REQUEST_NETWORK_DETAILS: () => ({ networkDetails: { network: 'TESTNET', networkPassphrase } }),
        SUBMIT_TRANSACTION: async ({ transactionXdr }) => ({
          signedTransaction: await (window as any).standInSign(transactionXdr),
          signerAddress: publicKey,
        }),
      };
      window.addEventListener('message', async ({ data }) => {
        if (data?.source !== 'FREIGHTER_EXTERNAL_MSG_REQUEST') return;
        const answer = await answers[data.type]?.(data);
        window.postMessage(
          { source: 'FREIGHTER_EXTERNAL_MSG_RESPONSE', messagedId: data.messageId, ...(answer as object) },
          window.location.origin,
        );
      });
    },
    { publicKey: key.publicKey(), networkPassphrase: Networks.TESTNET },
  );
  return page;
}

test('two people create and sign a schedule with their own wallets', async ({ browser }) => {
  const [producer, director] = [Keypair.random(), Keypair.random()];
  const engine = await Engine.load(await readFile('prebuilt/engine.wasm'));
  const film = new Uint8Array(await readFile('templates/film.xlsx'));
  const edits = [12, 13, 14, 15, 16].map((row) => ({
    sheet: 0,
    row,
    column: 4,
    text: (row === 15 ? director : producer).publicKey(),
  }));
  const file = Buffer.from(engine.edit(film, edits)!);

  const first = await visitor(browser, producer);
  await first.goto('/#/new');
  await first
    .locator('input[type=file]')
    .setInputFiles({ name: 'ours.xlsx', mimeType: 'application/octet-stream', buffer: file });
  await first.getByRole('button', { name: 'Connect a wallet and create it' }).click();
  await first.getByRole('button', { name: /Varial/ }).click();
  const firstRail = first.getByRole('complementary');
  await expect(firstRail).toContainText('Tom still has to sign');
  await expect(firstRail).toContainText('You have signed');
  await first.screenshot({ path: test.info().outputPath('created.png') });

  const second = await visitor(browser, director);
  await second.goto(first.url());
  await second.getByRole('button', { name: 'Connect a wallet' }).click();
  await second.getByRole('button', { name: /Varial/ }).click();
  await second.getByRole('list', { name: 'Signatures' }).getByRole('button', { name: 'Sign' }).click();
  const secondRail = second.getByRole('complementary');
  await expect(secondRail).toContainText('Version 1 is active');

  // The wallet has no money yet: the page takes some from the faucet first.
  await secondRail.getByLabel('Amount').fill('5000');
  await secondRail.getByRole('button', { name: 'Pay 5,000' }).click();
  await expect(secondRail).toContainText('5,000 shared');
  await expect(secondRail).toContainText('5,000 held for');
  await second.screenshot({ path: test.info().outputPath('paid.png') });

  // The producer never opened an account in this currency. One signature opens it and pays.
  await firstRail.getByRole('button', { name: /^Claim as/ }).click();
  await expect(firstRail).not.toContainText('held for');
  await first.screenshot({ path: test.info().outputPath('claimed.png') });
  await expect(first.locator('.problem')).toHaveCount(0);
});
