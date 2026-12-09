import { expect, type Page, test } from '@playwright/test';

const fixture = '/tests/functional/crm-email-privacy/index.html';

test.beforeEach(async ({ page }) => {
  await page.routeWebSocket('**', (socket) => socket.close());
  await page.route('https://**', (route) => route.abort());
  await page.route('**/__macro_dev/**', (route) => route.abort());
});

test('all-mail mode hides Sharing rules on overview and marks All eligible email Current on Change', async ({
  page,
}) => {
  await page.goto(`${fixture}?mode=all`);

  await expect(
    page.getByText('Primary mailbox · All eligible mail', { exact: true })
  ).toBeVisible();
  await expect(
    page.getByRole('heading', { name: 'Sharing rules', exact: true })
  ).toHaveCount(0);
  await expect(
    page.getByRole('button', { name: 'Set up rules', exact: true })
  ).toHaveCount(0);
  await expect(
    page.getByRole('button', { name: 'Preview counts', exact: true })
  ).toHaveCount(0);
  await expect(
    page.getByRole('button', { name: 'History', exact: true })
  ).toBeVisible();

  await page.getByRole('button', { name: 'Change', exact: true }).click();
  await expect(
    page.getByRole('heading', { name: 'Change email sharing', exact: true })
  ).toBeVisible();
  await expect(page.getByText('Current', { exact: true })).toHaveCount(1);
  await expect(
    page.getByRole('button', { name: 'Review and opt in', exact: true })
  ).toHaveCount(0);
  await expect(
    page.getByRole('button', { name: 'Set up rules', exact: true })
  ).toBeVisible();
  await expect(
    page.getByRole('button', { name: 'Stop sharing my emails', exact: true })
  ).toBeVisible();
});

test('all-mail mode omits History when there is no history', async ({
  page,
}) => {
  await page.goto(`${fixture}?mode=all&history=0`);

  await expect(
    page.getByText('Primary mailbox · All eligible mail', { exact: true })
  ).toBeVisible();
  await expect(
    page.getByRole('button', { name: 'History', exact: true })
  ).toHaveCount(0);
});

test('rules mode shows Sharing rules on overview and marks Selected by rules Current on Change', async ({
  page,
}) => {
  await page.goto(`${fixture}?mode=rules`);

  await expect(
    page.getByText('Primary mailbox · Selected by rules', { exact: true })
  ).toBeVisible();
  await expect(
    page.getByRole('heading', { name: 'Sharing rules', exact: true })
  ).toBeVisible();
  await expect(
    page.getByRole('button', { name: 'Edit JSON', exact: true })
  ).toBeVisible();
  await expect(
    page.getByRole('button', { name: 'Preview counts', exact: true })
  ).toBeVisible();
  await expect(
    page.getByRole('button', { name: 'History', exact: true })
  ).toBeVisible();

  await page.getByRole('button', { name: 'Change', exact: true }).click();
  await expect(page.getByText('Current', { exact: true })).toHaveCount(1);
  await expect(
    page.getByRole('button', { name: 'Set up rules', exact: true })
  ).toHaveCount(0);
  await expect(
    page.getByRole('button', { name: 'Review and opt in', exact: true })
  ).toBeVisible();
  await page
    .getByRole('button', { name: 'Review and opt in', exact: true })
    .click();
  await expect(
    page.getByRole('heading', { name: 'Share all eligible email', exact: true })
  ).toBeVisible();
});

test('off mode hides Sharing rules on overview and marks Sharing off Current on Change', async ({
  page,
}) => {
  await page.goto(`${fixture}?mode=off`);

  await expect(
    page.getByText('Primary mailbox · Sharing off', { exact: true })
  ).toBeVisible();
  await expect(
    page.getByRole('heading', { name: 'Sharing rules', exact: true })
  ).toHaveCount(0);
  await expect(
    page.getByRole('button', { name: 'Stop sharing my emails', exact: true })
  ).toHaveCount(0);

  await page.getByRole('button', { name: 'Change', exact: true }).click();
  await expect(page.getByText('Current', { exact: true })).toHaveCount(1);
  await expect(
    page.getByRole('button', { name: 'Stop sharing my emails', exact: true })
  ).toHaveCount(0);
  await expect(
    page.getByRole('button', { name: 'Review and opt in', exact: true })
  ).toBeVisible();
  await expect(
    page.getByRole('button', { name: 'Set up rules', exact: true })
  ).toBeVisible();
});

test('Blocked domains states the archived-company note once above grouped rows and keeps Open company on each row', async ({
  page,
}) => {
  await page.goto(`${fixture}?mode=all`);

  const note = page.getByText(
    'Archived companies — restore a company to remove its domain.',
    { exact: true }
  );
  await expect(note).toHaveCount(1);
  await expect(
    page.getByText(
      'Its company is archived. Restore the company first to remove this domain.'
    )
  ).toHaveCount(0);

  const openButtons = page.getByRole('button', {
    name: /^Open the archived company for /,
  });
  await expect(openButtons).toHaveCount(3);
  await expect(
    page.getByRole('button', { name: 'Remove blocked-manual.example.net' })
  ).toBeVisible();

  await page
    .getByRole('button', {
      name: 'Open the archived company for archived-acme.example',
    })
    .click();
  await expect(page.locator('[data-opened-companies]')).toHaveAttribute(
    'data-opened-companies',
    'company-acme:same'
  );
});

test('non-admin members see no archived-company note or Open company actions', async ({
  page,
}) => {
  await page.goto(`${fixture}?mode=all&admin=0`);

  await expect(
    page.getByText(
      'Archived companies — restore a company to remove its domain.'
    )
  ).toHaveCount(0);
  await expect(
    page.getByRole('button', { name: /^Open the archived company for / })
  ).toHaveCount(0);
  await expect(
    page.getByText('archived-acme.example', { exact: true })
  ).toBeVisible();
});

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

test.describe('phone sheet', () => {
  test.use({
    hasTouch: true,
    isMobile: true,
    viewport: { width: 390, height: 844 },
  });

  test('phone sheet at 390x844 fits all modes and blocked domains without horizontal overflow', async ({
    page,
  }) => {
    for (const mode of ['all', 'rules', 'off'] as const) {
      await page.goto(`${fixture}?mode=${mode}&sheet=1`);
      expect(await page.evaluate(() => window.innerWidth)).toBe(390);
      await expect(page.locator('html')).toHaveAttribute(
        'data-touch-device',
        'true'
      );
      await expect(
        page.getByRole('button', { name: 'Change', exact: true })
      ).toBeVisible();
      expect(await measureSettingsPageOverflow(page)).toBeLessThanOrEqual(1);

      await page.getByRole('button', { name: 'Change', exact: true }).click();
      await expect(page.getByText('Current', { exact: true })).toHaveCount(1);
      expect(await measureSettingsPageOverflow(page)).toBeLessThanOrEqual(1);
    }
  });
});
