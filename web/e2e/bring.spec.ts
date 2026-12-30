// From a sheet that nobody made for us to the first payment, without reading any documentation.

import { readFile } from 'node:fs/promises';
import { expect, test, type Browser, type Page } from '@playwright/test';
import { PDFDocument } from 'pdf-lib';

const rail = (page: Page) => page.getByRole('complementary');
const next = (page: Page) => rail(page).getByRole('button', { name: 'Next' }).click();
/** By its row and column, as on the screen. */
const cell = (page: Page, row: number, column: number) =>
  page
    .locator('.grid tbody tr', { has: page.locator(`th:text-is("${row}")`) })
    .locator('td')
    .nth(column - 1);

async function visitor(browser: Browser): Promise<Page> {
  const page = await (await browser.newContext({ ...test.info().project.use })).newPage();
  page.on('pageerror', (error) => {
    throw error;
  });
  return page;
}

async function picture(page: Page, name: string) {
  await page.waitForTimeout(500);
  await page.screenshot({ path: test.info().outputPath(`${name}.png`), fullPage: true });
}

/** Clicks what a label manager would click, until the names need an address. */
async function bring(page: Page) {
  await page.goto('/#/new');
  await page.locator('input[type=file]').setInputFiles('templates/old-label.xlsx');
  await cell(page, 7, 2).click();
  await expect(rail(page)).toContainText('B7 is calculated from other cells');
  await rail(page)
    .getByRole('button', { name: /Received from the distributor/ })
    .click();
  await next(page);
  await cell(page, 16, 1).click();
  await cell(page, 16, 3).click();
  await expect(rail(page).getByRole('checkbox', { checked: true })).toHaveCount(3);
  await next(page);
  await rail(page).getByLabel('I type it over the last one').check();
  await expect(rail(page)).toContainText('the next payment would pay it back again');
  await cell(page, 11, 2).click();
  await rail(page).getByRole('button', { name: 'The contract’s column is right' }).click();
  await rail(page)
    .getByLabel(/^Yes\. The contract/)
    .check();
  await next(page);
  await expect(rail(page)).toContainText('and it pays the same');
  await expect(rail(page)).toContainText('1,500 would go to nobody');
  await rail(page).getByLabel('Name of the project').fill('Paper Lanterns');
  await picture(page, 'result');
  await rail(page)
    .getByLabel(/^I have read this/)
    .check();
  await next(page);
}

const pay = async (page: Page) => {
  await rail(page).getByRole('button', { name: 'Pay 18,400' }).click();
  await expect(rail(page)).toContainText('18,400 shared');
  await expect(rail(page)).toContainText('2,760 stay in the contract');
};

test('an old sheet, alone, to the first payment and a statement', async ({ browser }) => {
  const page = await visitor(browser);
  await bring(page);
  await rail(page).getByRole('button', { name: 'Try it alone first, with test accounts' }).click();
  await rail(page).getByRole('button', { name: 'Try it alone, with test accounts' }).click();
  await expect(page.getByRole('heading', { level: 1 })).toHaveText('Paper Lanterns');
  await rail(page)
    .getByRole('button', { name: /^Sign as/ })
    .click();
  await expect(rail(page)).toContainText('Version 1 is active');
  await pay(page);
  await picture(page, 'paid');

  await page.locator('#links').getByRole('link', { name: 'Idris Bello' }).click();
  await expect(page.getByRole('heading', { level: 1 })).toHaveText('Idris Bello, this is what you get');
  await expect(page.getByRole('main')).toContainText('If 50,000 arrive, you get 6,375');
  await expect(page.getByRole('list', { name: 'Payments' })).toContainText('2,346');
  await picture(page, 'person');
  const [statement] = await Promise.all([
    page.waitForEvent('download'),
    page.getByRole('button', { name: 'Download my statement (PDF)' }).click(),
  ]);
  expect(statement.suggestedFilename()).toMatch(/^statement-idris-bello-.*\.pdf$/);
  const pdf = await PDFDocument.load(await readFile(await statement.path()));
  expect(pdf.getTitle()).toBe('Paper Lanterns: statement for Idris Bello');
});

test('everybody answers, signs and is paid from their own phone', async ({ browser }) => {
  const owner = await visitor(browser);
  await bring(owner);
  const wallet = async (page: Page) =>
    page
      .getByRole('dialog')
      .getByRole('button', { name: /^A test wallet/ })
      .click();

  // The links are read in the page: a browser under test may have no clipboard.
  const copied: string[] = [];
  await owner.exposeFunction('keepCopy', (text: string) => void copied.push(text));
  await owner.evaluate(() => {
    const writeText = async (text: string) => (window as any).keepCopy(text);
    Object.defineProperty(navigator, 'clipboard', { value: { writeText }, configurable: true });
  });
  const names = ['Zoé Marchetti', 'Idris Bello'];
  const phones: { page: Page; address: string }[] = [];
  for (const [i, name] of names.entries()) {
    await owner.getByRole('button', { name: `Copy the invitation for ${name}` }).click();
    await expect.poll(() => copied.length).toBe(i + 1);
    const page = await visitor(browser);
    await page.goto(copied[i]);
    await page.getByRole('button', { name: 'Choose my wallet' }).click();
    await wallet(page);
    await expect(page.getByRole('heading', { level: 1 })).toHaveText('Send this answer back');
    const address = (await page.locator('.tail').innerText()).replace(/\s/g, '');
    await owner.getByLabel(`Answer of ${name}`).fill(address);
    phones.push({ page, address });
  }
  await owner.getByRole('button', { name: 'It is me' }).click();
  await wallet(owner);
  await rail(owner).getByRole('button', { name: 'Go on with these addresses' }).click();
  await rail(owner).getByRole('button', { name: 'Create it with my wallet' }).click();
  await expect(rail(owner)).toContainText('Zoé Marchetti and Idris Bello still have to sign');

  // In the same seconds: the second signature meets a contract that has changed.
  await Promise.all(
    phones.map(async ({ page, address }) => {
      await page.goto(`${owner.url()}/${address}`);
      await page.getByRole('button', { name: 'Sign', exact: true }).click();
      await expect(page.locator('.good')).toContainText('Signed.');
    }),
  );
  await expect(rail(owner)).toContainText('Version 1 is active');
  await pay(owner);
  await phones[0].page.reload();
  await expect(phones[0].page.getByRole('list', { name: 'Payments' })).toContainText('5,474');
  await expect(phones[0].page.locator('.problem')).toHaveCount(0);
});
