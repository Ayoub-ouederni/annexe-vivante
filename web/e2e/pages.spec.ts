// Everything around the story: the tricks, one's own file, shared links, and a silent network.

import { readFile } from 'node:fs/promises';
import { expect, test, type Page } from '@playwright/test';

const deployment = JSON.parse(await readFile('prebuilt/deployment.json', 'utf8'));
const rail = (page: Page) => page.getByRole('complementary');

async function picture(page: Page, name: string) {
  await page.waitForTimeout(1500);
  await page.screenshot({ path: test.info().outputPath(`${name}.png`) });
}

test.beforeEach(({ page }) => {
  page.on('pageerror', (error) => {
    throw error;
  });
});

test('every trick gets its answer before anything is sent', async ({ page }) => {
  await page.goto('/');
  const answers: Record<string, RegExp> = {
    'Raise one share': /ask Tom and Ines to sign|will ask/,
    'Forge a result': /C14.*not what its formula gives.*value_forged/s,
    'Set a trap for later': /Nobody loses anything today/,
    'Swap an address': /Maya.*\+432.*Ines.*−432.*ask Maya and Ines/s,
    'Hide a line': /hidden_row/,
    'Two sheets in one file': /duplicate_part/,
    'A result that moves': /C15.*changes_by_itself/s,
    'Promise too much': /Promised19,048Received18,400pays_too_much/,
    'A file that swells': /file_too_large/,
    'Fix a typo': /nobody has to sign/,
  };
  for (const [trick, answer] of Object.entries(answers)) {
    await rail(page).getByRole('button', { name: trick, exact: true }).click();
    await expect(rail(page)).toContainText(answer);
    await picture(page, trick.toLowerCase().replaceAll(' ', '-'));
    await rail(page).getByRole('button', { name: 'Back' }).click();
  }
});

test('a cell can be changed by hand, or forged', async ({ page }) => {
  await page.goto('/');
  await page.locator('.grid tr', { hasText: 'Investment to pay back' }).locator('td').nth(1).click();
  await page.getByLabel('Content of the cell').fill('20000');
  await page.getByRole('button', { name: 'Change' }).click();
  await expect(rail(page)).toContainText('My change');
  await expect(rail(page)).toContainText('B8 14,400 20,000');

  await page.locator('.grid tr', { hasText: 'Tom Okafor' }).locator('td').nth(1).click();
  await page.getByRole('region', { name: 'The spreadsheet' }).focus();
  await page.keyboard.press('ArrowRight');
  await page.keyboard.press('ArrowDown');
  await page.getByLabel('Forge the result').check();
  await page.getByLabel('Content of the cell').fill('9999');
  await page.getByLabel('Content of the cell').press('Enter');
  await expect(rail(page)).toContainText('value_forged');
  await expect(rail(page).locator('.reason > b')).toHaveText('C16');
});

test('the explanation follows the total and the person', async ({ page }) => {
  await page.goto('/');
  const explain = page.locator('#explain');
  await explain.getByRole('textbox', { name: 'Total received' }).fill('28,400');
  await expect(explain).toContainText('Maya must have received 4,464 since the beginning');
  await explain.getByRole('button', { name: 'Investors' }).click();
  await expect(explain).toContainText('Investors must have received 14,400');
  await explain.getByRole('slider').fill('8000');
  await expect(explain).toContainText('Investors must have received 7,200');
});

test('a shared link shows the contract, and its past', async ({ page }) => {
  await page.goto(`/#/${deployment.example.address}`);
  await expect(page.getByRole('heading', { level: 1 })).toHaveText('The Long Shore');
  await expect(rail(page)).toContainText('28,400 received so far');
  await expect(page.locator('#ledger')).toContainText('18,400');
  await picture(page, 'shared');
  await page.getByRole('tab', { name: 'Waiting for signatures' }).click();
  await expect(rail(page)).toContainText('Only these people can sign');
  await picture(page, 'shared-waiting');

  await page.goto(`/#/C${'A'.repeat(55)}`);
  await expect(rail(page)).toContainText('No schedule at this address');
});

test('one’s own file becomes a contract', async ({ page }) => {
  await page.goto('/#/new');
  await picture(page, 'new');
  await page.locator('input[type=file]').setInputFiles('templates/cheats/hidden-line.xlsx');
  await expect(rail(page)).toContainText('The contract would refuse this file');
  await picture(page, 'new-refused');
  await rail(page).getByRole('button', { name: 'Take another file' }).click();
  await page.getByRole('button', { name: 'Record label, several releases' }).click();
  await expect(rail(page)).toContainText('Everything is understood');
  await rail(page).getByLabel('Name of the project').fill('Small Hours Records');
  await picture(page, 'new-label');
  await rail(page).getByRole('button', { name: 'Try it alone, with test accounts' }).click();

  await expect(page.getByRole('heading', { level: 1 })).toHaveText('Small Hours Records');
  await rail(page)
    .getByRole('button', { name: /^Sign as/ })
    .click();
  await expect(rail(page)).toContainText('Version 1 is active');
  await rail(page).getByLabel('Amount').fill('5000');
  await rail(page).getByRole('button', { name: 'Pay 5,000' }).click();
  await expect(rail(page)).toContainText('5,000 shared');
  await expect(page.locator('.problem')).toHaveCount(0);
  await picture(page, 'label-paid');
});

test('without the network, the sheet still works', async ({ page }) => {
  await page.route(/stellar\.org|gateway\.fm/, (route) => route.abort());
  await page.goto('/');
  await rail(page).getByRole('button', { name: 'Forge a result' }).click();
  await expect(rail(page)).toContainText('value_forged');
  await rail(page).getByRole('button', { name: 'Back' }).click();
  await rail(page).getByRole('button', { name: 'Play with your own copy' }).click();
  await expect(rail(page)).toContainText('The test network did not answer');
  await picture(page, 'silent');
});

test('a wallet can be chosen', async ({ page }) => {
  await page.goto('/');
  await page.getByRole('button', { name: 'Connect a wallet' }).click();
  await expect(page.getByText('Albedo')).toBeVisible();
  await picture(page, 'wallets');
  await page.getByRole('button', { name: 'Close' }).click();
  await expect(page.getByRole('dialog')).toHaveCount(0);
});
