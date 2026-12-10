import { expect, type Page, test } from '@playwright/test';

async function open(page: Page) {
  await page.goto('/tests/ui/devtools/index.html');
  await expect(page.getByTestId('floating-window')).toBeVisible();
}

const row = (page: Page) => page.getByRole('group', { name: 'Quick controls' });

const control = (page: Page, name: string) =>
  row(page).getByRole('button', { name, exact: true });

/** Opens Customize and returns its popover. */
async function customize(page: Page) {
  await row(page)
    .getByRole('button', { name: 'Customize quick controls' })
    .click();
  return page.getByRole('dialog', { name: 'Customize quick controls' });
}

test('starts and stops the recording from the row', async ({ page }) => {
  await open(page);
  await expect(control(page, 'Record')).toHaveAttribute(
    'aria-pressed',
    'false'
  );

  await control(page, 'Record').click();
  await expect(control(page, 'Record')).toHaveAttribute('aria-pressed', 'true');
  // The Capture tab's own mark reads the same source.
  await expect(page.getByTestId('capture-recording-mark')).toBeVisible();

  await control(page, 'Record').click();
  await expect(control(page, 'Record')).toHaveAttribute(
    'aria-pressed',
    'false'
  );
  await expect(page.getByTestId('capture-recording-mark')).toBeHidden();
});

test('toggles a chosen flag, and offers the reload that applies it', async ({
  page,
}) => {
  await open(page);
  await expect(control(page, 'enable-fixture-remote')).toBeHidden();

  const popover = await customize(page);
  await popover.getByLabel('Search quick controls').fill('fixture-remote');
  await popover.getByText('enable-fixture-remote', { exact: true }).click();
  await page.keyboard.press('Escape');

  const flag = control(page, 'enable-fixture-remote');
  await expect(flag).toHaveAttribute('aria-pressed', 'true');
  await expect(control(page, 'Reload to apply')).toBeHidden();

  await flag.click();
  await expect(flag).toHaveAttribute('aria-pressed', 'false');

  // The fixture's reload loads the page with the stored override.
  await control(page, 'Reload to apply').click();
  await expect(control(page, 'Reload to apply')).toBeHidden();
  await page.getByRole('tab', { name: 'Flags' }).click();
  await expect(
    page.getByTestId('flag-row').filter({ hasText: 'enable-fixture-remote' })
  ).toContainText('Off from local override');
});

test('keeps the chosen controls and their order across a reload, also on the pill', async ({
  page,
}) => {
  await open(page);
  await expect(row(page).getByRole('button')).toHaveText(['Record', '']);

  const popover = await customize(page);
  await popover.getByText('enable-fixture-forced', { exact: true }).click();
  await popover.getByText('ENABLE_FIXTURE_ENV', { exact: true }).click();
  await popover
    .getByRole('button', { name: 'Move ENABLE_FIXTURE_ENV up' })
    .click();
  await popover
    .getByRole('button', { name: 'Move ENABLE_FIXTURE_ENV up' })
    .click();
  await popover.getByText('Record', { exact: true }).click();
  await page.keyboard.press('Escape');

  const chosen = ['ENABLE_FIXTURE_ENV', 'enable-fixture-forced', ''];
  await expect(row(page).getByRole('button')).toHaveText(chosen);

  await page.reload();
  await expect(row(page).getByRole('button')).toHaveText(chosen);

  await page.getByRole('button', { name: 'Minimize' }).click();
  await expect(page.getByTestId('floating-window')).toBeHidden();
  await expect(row(page).getByRole('button')).toHaveText(chosen);

  // The same row comes back with the window.
  await page.getByTestId('floating-window-pill').click();
  await expect(page.getByTestId('floating-window')).toBeVisible();
  await expect(row(page).getByRole('button')).toHaveText(chosen);

  // Reset brings the defaults back.
  await (await customize(page)).getByRole('button', { name: 'Reset' }).click();
  await expect(row(page).getByRole('button')).toHaveText(['Record', '']);
});
