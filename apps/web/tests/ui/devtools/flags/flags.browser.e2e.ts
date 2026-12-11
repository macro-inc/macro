import { expect, type Page, test } from '@playwright/test';

async function openFlags(page: Page) {
  await page.goto('/tests/ui/devtools/index.html');
  await page.getByRole('tab', { name: 'Flags' }).click();
  await expect(page.getByTestId('flag-row')).toHaveCount(4);
}

const row = (page: Page, id: string) =>
  page.getByTestId('flag-row').filter({ hasText: id });

const override = (page: Page, id: string, choice: 'On' | 'Off' | 'None') =>
  page
    .getByRole('radiogroup', { name: `Override ${id}` })
    .getByRole('radio', { name: choice, exact: true });

/** Clicks the option's label: it covers the radio input. */
const choose = (page: Page, id: string, choice: 'On' | 'Off' | 'None') =>
  page
    .getByRole('radiogroup', { name: `Override ${id}` })
    .getByText(choice, { exact: true })
    .click();

test("lists flagPig's flags with what decided each", async ({ page }) => {
  await openFlags(page);

  await expect(row(page, 'enable-fixture-remote')).toContainText(
    'On from feature-flags.json'
  );
  await expect(row(page, 'enable-fixture-forced')).toContainText(
    'Off from flagPig override · declared on'
  );
  await expect(row(page, 'ENABLE_FIXTURE_ENV')).toContainText(
    'On from default · build setting'
  );
  await expect(override(page, 'enable-fixture-forced', 'Off')).toBeChecked();
  await expect(override(page, 'enable-fixture-remote', 'None')).toBeChecked();
  await expect(override(page, 'ENABLE_FIXTURE_ENV', 'On')).toBeDisabled();
  await expect(page.getByTestId('flags-unsaved-bar')).toBeHidden();
});

test('filters by search text and by overridden', async ({ page }) => {
  await openFlags(page);

  await page
    .getByRole('searchbox', { name: 'Search flags' })
    .fill('fixture_env');
  await expect(page.getByTestId('flag-row')).toHaveCount(1);
  await expect(row(page, 'ENABLE_FIXTURE_ENV')).toBeVisible();

  await page.getByRole('searchbox', { name: 'Search flags' }).fill('');
  await page.getByRole('button', { name: 'Overridden (1)' }).click();
  await expect(page.getByTestId('flag-row')).toHaveCount(1);
  await expect(row(page, 'enable-fixture-forced')).toBeVisible();
});

test('flips a flag at once, and Save overrides keeps it', async ({ page }) => {
  await openFlags(page);

  await choose(page, 'enable-fixture-off', 'On');
  await expect(row(page, 'enable-fixture-off')).toContainText(
    'On from flagPig override · declared off · unsaved'
  );
  await expect(page.getByTestId('flags-unsaved-bar')).toBeVisible();

  await page
    .getByTestId('flags-unsaved-bar')
    .getByRole('button', { name: 'Save overrides' })
    .click();
  await expect(page.getByTestId('flags-unsaved-bar')).toBeHidden();
  await expect(row(page, 'enable-fixture-off')).not.toContainText('unsaved');
});

test('Clear drops every override until saved', async ({ page }) => {
  await openFlags(page);

  await page.getByRole('button', { name: 'Clear', exact: true }).click();
  await expect(
    page.getByRole('button', { name: 'Overridden (0)' })
  ).toBeVisible();
  await expect(row(page, 'enable-fixture-forced')).toContainText(
    'On from feature-flags.json · unsaved (saved off)'
  );
  await expect(override(page, 'enable-fixture-forced', 'None')).toBeChecked();
  await expect(page.getByTestId('flags-unsaved-bar')).toBeVisible();
});
