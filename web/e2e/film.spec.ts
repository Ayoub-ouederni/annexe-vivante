import { expect, test, type Page } from '@playwright/test';

/** Kept in test-results, to look at them. */
async function picture(page: Page, name: string) {
  // Payments never stop in this story, and no message is left behind.
  await expect(page.locator('.problem')).toHaveCount(0);
  await page.waitForTimeout(2200);
  await page.screenshot({ path: test.info().outputPath(`${name}-seen.png`) });
  await page.screenshot({ path: test.info().outputPath(`${name}.png`), fullPage: true });
}

test.beforeEach(({ page }) => {
  page.on('pageerror', (error) => {
    throw error;
  });
});

test('the film, from the first signature to a refused cheat', async ({ page }) => {
  const rail = page.getByRole('complementary');
  const margin = page.locator('.grid td.margin');
  await page.goto('/');
  await expect(page.getByRole('heading', { level: 1 })).toHaveText('The spreadsheet pays everyone itself');

  await rail.getByRole('button', { name: 'Play with your own copy' }).click();
  await expect(rail).toContainText('Opening an account');
  await picture(page, '1-making');
  await expect(rail).toContainText('Everyone signs the same file');
  await expect(rail).toContainText('8 formulas');
  await picture(page, '2-to-sign');

  await rail.getByRole('button', { name: 'Sign as all 4' }).click();
  await expect(rail).toContainText('Version 1 is active');
  await picture(page, '3-signed');

  await rail.getByRole('button', { name: 'Pay 18,400' }).click();
  await expect(rail).toContainText('18,400 shared');
  await expect(rail).toContainText('Ines has no account in this currency yet');
  await expect(margin.filter({ hasText: '14,400 paid' })).toBeVisible();
  await expect(margin.filter({ hasText: '432 held' })).toBeVisible();
  await picture(page, '4-first-income');

  await rail.getByRole('button', { name: 'Pay 10,000' }).click();
  await expect(rail).toContainText('10,000 shared');
  await expect(rail).toContainText('The investors get nothing more');
  await expect(margin.filter({ hasText: '14,400 paid' })).toBeVisible();
  await expect(margin.filter({ hasText: '4,464 paid' })).toHaveCount(2);
  await picture(page, '5-second-income');

  await rail.getByRole('button', { name: 'Claim as Ines' }).click();
  await expect(margin.filter({ hasText: '2,232 paid' })).toBeVisible();

  await rail.getByRole('button', { name: 'Forge a result' }).click();
  await expect(rail).toContainText('The contract will refuse');
  await rail.getByRole('button', { name: 'Send it to the contract' }).click();
  await expect(rail.getByRole('heading', { name: 'Refused' })).toBeVisible();
  await expect(rail).toContainText('value_forged');
  await expect(rail.locator('.reason > b')).toHaveText('C14');
  await picture(page, '6-forged');
  await rail.getByRole('button', { name: 'Back to version 1' }).click();

  await rail.getByRole('button', { name: 'Raise one share' }).click();
  await expect(rail).toContainText('ask Tom and Ines to sign');
  await picture(page, '7-forecast');
  await rail.getByRole('button', { name: 'Send it to the contract' }).click();
  await expect(rail.getByRole('heading', { name: 'Waiting for Tom and Ines' })).toBeVisible();
  await expect(margin.filter({ hasText: '−372' })).toBeVisible();
  await expect(margin.filter({ hasText: '−186' })).toBeVisible();
  await picture(page, '8-waiting');

  await rail.getByRole('button', { name: 'Sign as all 2' }).click();
  await expect(page.getByRole('tab', { name: 'Version 2' })).toBeVisible();
  await expect(rail).toContainText('Tom and Ines already received more than version 2 gives');
  await picture(page, '9-version-2');

  // The session survives a reload.
  await page.reload();
  await expect(page.getByRole('tab', { name: 'Version 2' })).toBeVisible();
});
