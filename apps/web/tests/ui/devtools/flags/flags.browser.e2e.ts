import { expect, type Page, test } from '@playwright/test';

async function openFlags(page: Page) {
  await page.goto('/tests/ui/devtools/index.html');
  await page.getByRole('tab', { name: 'Flags' }).click();
  await expect(page.getByTestId('flag-row')).toHaveCount(5);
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

test('lists each flag with what decided it', async ({ page }) => {
  await openFlags(page);

  await expect(row(page, 'enable-fixture-remote')).toContainText(
    'On from PostHog'
  );
  await expect(row(page, 'enable-fixture-forced')).toContainText(
    'Off from local override · PostHog says on'
  );
  await expect(row(page, 'enable-fixture-unanswered')).toContainText(
    'Off from no PostHog answer'
  );
  await expect(row(page, 'ENABLE_FIXTURE_ENV')).toContainText(
    'On from default'
  );
  await expect(override(page, 'enable-fixture-forced', 'Off')).toBeChecked();
  await expect(override(page, 'enable-fixture-remote', 'None')).toBeChecked();
  await expect(row(page, 'enable-fixture-gate')).toContainText(
    'On from default · takes no override'
  );
  await expect(override(page, 'enable-fixture-gate', 'On')).toBeDisabled();
  await expect(page.getByTestId('flags-reload-bar')).toBeHidden();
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

test('stores an override and applies it after a reload', async ({ page }) => {
  await openFlags(page);

  await choose(page, 'enable-fixture-remote', 'Off');
  await choose(page, 'ENABLE_FIXTURE_ENV', 'Off');

  // The page still runs with the values it loaded.
  await expect(row(page, 'enable-fixture-remote')).toContainText(
    'On from PostHog · changes after a reload'
  );
  await expect(
    page.getByRole('button', { name: 'Overridden (3)' })
  ).toBeVisible();

  await page.getByRole('button', { name: 'Reload to apply' }).click();
  await expect(page.getByTestId('flags-reload-bar')).toBeHidden();
  await expect(row(page, 'enable-fixture-remote')).toContainText(
    'Off from local override'
  );
  await expect(row(page, 'ENABLE_FIXTURE_ENV')).toContainText(
    'Off from local override'
  );
});

test('Reset all removes every override', async ({ page }) => {
  await openFlags(page);
  await choose(page, 'ENABLE_FIXTURE_ENV', 'Off');

  await page.getByRole('button', { name: 'Reset all' }).click();
  await expect(
    page.getByRole('button', { name: 'Overridden (0)' })
  ).toBeVisible();
  await expect(override(page, 'enable-fixture-forced', 'None')).toBeChecked();

  await page.getByRole('button', { name: 'Reload to apply' }).click();
  await expect(page.getByTestId('flags-reload-bar')).toBeHidden();
  await expect(row(page, 'enable-fixture-forced')).toContainText(
    'On from PostHog'
  );
  await expect(row(page, 'ENABLE_FIXTURE_ENV')).toContainText(
    'On from default'
  );
});
