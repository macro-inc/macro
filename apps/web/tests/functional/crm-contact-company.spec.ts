import { expect, type Page, test } from '@playwright/test';

const fixture =
  '/tests/functional/crm-record-unavailable/index.html?record=contact&phase=loaded&company=refused&touch=0';

test.beforeEach(async ({ page }) => {
  await page.routeWebSocket('**', (socket) => socket.close());
  await page.route('https://**', (route) => route.abort());
  await page.route('**/__macro_dev/**', (route) => route.abort());
  await page.route('**/dss/**', (route) => route.abort());
});

function companySaves(page: Page) {
  return page.evaluate(
    () => (window as Window & { companySaves?: number }).companySaves ?? 0
  );
}

for (const input of ['keyboard', 'pointer'] as const) {
  test(`${input}: choosing the same company again after a refused save saves it again, as Retry does`, async ({
    page,
  }) => {
    await page.goto(fixture);
    await page
      .getByRole('button', { name: 'Add company' })
      .filter({ hasText: 'No company' })
      .click();
    const picker = page.getByRole('menu');
    const search = picker.getByRole('combobox', { name: 'Search companies…' });
    await expect(search).toBeFocused();
    const company = picker.getByText('Example Co', { exact: true });
    const choose = () =>
      input === 'keyboard' ? search.press('Enter') : company.click();

    await choose();
    await expect(picker.getByRole('alert')).toBeVisible();
    expect(await companySaves(page)).toBe(1);
    if (input === 'keyboard') await expect(search).toBeFocused();

    await choose();
    await expect.poll(() => companySaves(page)).toBe(2);
    await expect(picker.getByRole('alert')).toBeVisible();
  });
}
