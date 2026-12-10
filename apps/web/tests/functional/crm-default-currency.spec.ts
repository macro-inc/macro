import { mkdir } from 'node:fs/promises';
import { join } from 'node:path';
import { expect, type Page, test } from '@playwright/test';

const fixture = '/tests/functional/crm-default-currency/index.html';
const evidenceDir = process.env.MACRO_EVIDENCE_DIR;

async function saveEvidence(page: Page, filename: string) {
  if (!evidenceDir) return;
  await mkdir(evidenceDir, { recursive: true });
  await page.screenshot({ path: join(evidenceDir, filename) });
}

const measureSettingsPageOverflow = async (page: Page) => {
  const settingsPage = page.locator('[data-settings-page]');
  await expect(settingsPage).toHaveCount(1);
  return settingsPage.evaluate((root) => {
    let maxOverflow = root.scrollWidth - root.clientWidth;
    for (const el of root.querySelectorAll<HTMLElement>('*')) {
      if (el.clientWidth === 0 || el.closest('.sr-only')) continue;
      if (getComputedStyle(el).overflowX === 'visible') continue;
      maxOverflow = Math.max(maxOverflow, el.scrollWidth - el.clientWidth);
    }
    return maxOverflow;
  });
};

test.beforeEach(async ({ page }) => {
  await page.routeWebSocket('**', (socket) => socket.close());
  await page.route('https://**', (route) => route.abort());
  await page.route('**/__macro_dev/**', (route) => route.abort());
});

test('team admin sets CAD via keyboard, new deals default to CAD, and existing deals keep USD', async ({
  page,
}) => {
  await page.setViewportSize({ width: 1280, height: 800 });
  await page.goto(fixture);

  await expect(
    page.getByRole('heading', { name: 'Deals', exact: true })
  ).toBeVisible();
  const currencyTrigger = page.getByRole('button', {
    name: /^Default currency /,
  });
  await expect(currencyTrigger).toBeVisible();
  await expect(currencyTrigger).toContainText('USD · US Dollar');
  await expect(
    page.getByText('Existing deals keep their currency.', { exact: true })
  ).toBeVisible();

  // Keyboard check: Tab focuses Default currency, Enter opens listbox, Escape closes without saving.
  await page.keyboard.press('Tab');
  await expect(currencyTrigger).toBeFocused();
  await page.keyboard.press('Enter');
  await expect(page.getByRole('listbox')).toBeVisible();
  await page.keyboard.press('ArrowDown');
  await page.keyboard.press('Escape');
  await expect(page.getByRole('listbox')).toHaveCount(0);
  await expect(currencyTrigger).toContainText('USD · US Dollar');
  await expect(page.locator('[data-saved-currencies]')).toHaveAttribute(
    'data-saved-currencies',
    ''
  );

  // Reopen with keyboard and select CAD · Canadian Dollar (USD -> EUR -> GBP -> CAD).
  await page.keyboard.press('Enter');
  await expect(page.getByRole('listbox')).toBeVisible();
  await page.keyboard.press('ArrowDown');
  await page.keyboard.press('ArrowDown');
  await page.keyboard.press('ArrowDown');
  await page.keyboard.press('Enter');
  await expect(page.getByRole('listbox')).toHaveCount(0);
  await expect(currencyTrigger).toContainText('CAD · Canadian Dollar');
  await expect(page.locator('[data-saved-currencies]')).toHaveAttribute(
    'data-saved-currencies',
    'CAD'
  );
  await saveEvidence(page, 'desktop-settings-cad.png');

  // Open Add deal and verify Revenue currency pre-fills with CAD while existing deal keeps USD.
  await page.getByRole('button', { name: 'New deal', exact: true }).click();
  const dialog = page.getByRole('dialog');
  await expect(dialog).toBeVisible();
  await expect(dialog).toContainText('Revenue currency');
  await expect(dialog).toContainText('CAD');
  await saveEvidence(page, 'desktop-add-deal-cad.png');

  await dialog.getByRole('button', { name: 'Add deal', exact: true }).click();
  await expect(dialog).toHaveCount(0);

  await expect(
    page.locator('[data-deal-row="Northwind Traders"] [data-deal-money]')
  ).toHaveText('USD 12,000');
  await expect(
    page.locator('[data-deal-row="Maple Robotics"] [data-deal-money]')
  ).toHaveText('CAD 25,000');
  await saveEvidence(page, 'desktop-existing-usd-and-new-cad.png');
});

test('non-admin members see read-only Default currency control', async ({
  page,
}) => {
  await page.setViewportSize({ width: 1280, height: 800 });
  await page.goto(`${fixture}?admin=0&currency=CAD`);

  const currencyTrigger = page.getByRole('button', {
    name: /^Default currency /,
  });
  await expect(currencyTrigger).toBeVisible();
  await expect(currencyTrigger).toBeDisabled();
  await expect(currencyTrigger).toContainText('CAD · Canadian Dollar');
  await expect(
    page.getByText(
      'Existing deals keep their currency. Only team admins can change this.',
      { exact: true }
    )
  ).toBeVisible();
});

test.describe('phone sheet (390x844)', () => {
  test.use({
    hasTouch: true,
    isMobile: true,
    viewport: { width: 390, height: 844 },
  });

  test('phone sheet at 390x844 renders Default currency and Add deal in CAD without horizontal overflow', async ({
    page,
  }) => {
    await page.goto(`${fixture}?sheet=1&currency=CAD`);
    expect(await page.evaluate(() => window.innerWidth)).toBe(390);
    await expect(page.locator('html')).toHaveAttribute(
      'data-touch-device',
      'true'
    );

    const currencyTrigger = page.getByRole('button', {
      name: /^Default currency /,
    });
    await expect(currencyTrigger).toBeVisible();
    await expect(currencyTrigger).toContainText('CAD · Canadian Dollar');
    expect(await measureSettingsPageOverflow(page)).toBeLessThanOrEqual(1);
    await saveEvidence(page, 'phone-390x844-settings-cad.png');

    await page.getByRole('button', { name: 'New deal', exact: true }).click();
    const dialog = page.getByRole('dialog');
    await expect(dialog).toBeVisible();
    await dialog.evaluate((el) =>
      Promise.all(el.getAnimations({ subtree: true }).map((a) => a.finished))
    );
    const revenueCurrencyLabel = dialog.getByText('Revenue currency', {
      exact: true,
    });
    await revenueCurrencyLabel.scrollIntoViewIfNeeded();
    await expect(revenueCurrencyLabel).toBeVisible();
    await expect(dialog).toContainText('CAD');
    await saveEvidence(page, 'phone-390x844-add-deal-cad.png');
  });
});
