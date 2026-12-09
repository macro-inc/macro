import { expect, type Page, test } from '@playwright/test';
import type { ThemeSnapshot } from '../../../../src/features/devtools/core/theme';
import { CAPTURE } from '../capture/saved-capture';

test.use({ colorScheme: 'dark' });

async function openTheme(page: Page) {
  await page.goto('/tests/ui/devtools/index.html');
  await page.getByRole('tab', { name: 'Theme' }).click();
  await expect(current(page)).toBeVisible();
}

const current = (page: Page) => page.getByTestId('theme-current');
const modeSentence = (page: Page) => page.getByTestId('theme-mode');

const mode = (page: Page, name: 'Light' | 'Dark' | 'System') =>
  page
    .getByRole('radiogroup', { name: 'Theme mode' })
    .getByRole('radio', { name, exact: true });

/** Clicks the option's label: it covers the radio input. */
const chooseMode = (page: Page, name: 'Light' | 'Dark' | 'System') =>
  page
    .getByRole('radiogroup', { name: 'Theme mode' })
    .getByText(name, { exact: true })
    .click();

const themes = (page: Page) => page.getByRole('radiogroup', { name: 'Themes' });
const theme = (page: Page, name: string) =>
  themes(page).getByRole('radio', { name, exact: true });

test('shows the theme on screen, the mode and every theme', async ({
  page,
}) => {
  await openTheme(page);

  await expect(current(page)).toHaveText('Fixture Dark');
  await expect(modeSentence(page)).toHaveText(
    'Follows the device, which is dark now.'
  );
  await expect(mode(page, 'System')).toBeChecked();
  await expect(themes(page).getByRole('radio')).toHaveCount(4);
  await expect(theme(page, 'Fixture Dark')).toBeChecked();
  await expect(themes(page)).toContainText('dark · dark mode shows it');
});

test('switches between light, dark and system mode', async ({ page }) => {
  await openTheme(page);

  await chooseMode(page, 'Light');
  await expect(current(page)).toHaveText('Fixture Light');
  await expect(modeSentence(page)).toHaveText('Fixed to light mode.');
  await expect(mode(page, 'Light')).toBeChecked();
  await expect(theme(page, 'Fixture Light')).toBeChecked();

  await chooseMode(page, 'System');
  await expect(current(page)).toHaveText('Fixture Dark');
  await expect(mode(page, 'System')).toBeChecked();
});

test('picks a theme, and the mode follows the theme', async ({ page }) => {
  await openTheme(page);

  // A click anywhere on a row picks its theme: here, far right of the name.
  const row = themes(page).getByRole('group').filter({ hasText: 'My paper' });
  const { width } = (await row.boundingBox()) ?? { width: 0 };
  await row.click({ position: { x: width - 20, y: 10 } });
  await expect(current(page)).toHaveText('My paper');
  await expect(theme(page, 'My paper')).toBeChecked();
  await expect(mode(page, 'Light')).toBeChecked();

  // The arrow keys pick the next theme each time: a picked row keeps the focus.
  await theme(page, 'My paper').focus();
  await page.keyboard.press('ArrowUp');
  await expect(current(page)).toHaveText('Fixture Light');
  await page.keyboard.press('ArrowUp');
  await expect(current(page)).toHaveText('Fixture Night');
  await expect(mode(page, 'Dark')).toBeChecked();
});

test('follows a change made outside devtools', async ({ page }) => {
  await openTheme(page);
  await expect(current(page)).toHaveText('Fixture Dark');

  // The device turns light, and the source reports the change.
  await page.emulateMedia({ colorScheme: 'light' });
  await page.evaluate(() =>
    window.devtoolsFixture.emit({
      seq: 1,
      at: 1_700_000_000_000,
      source: 'theme',
      level: 'info',
      name: 'changed',
    })
  );

  await expect(current(page)).toHaveText('Fixture Light');
  await expect(modeSentence(page)).toHaveText(
    'Follows the device, which is light now.'
  );
});

test('says so when the client has no theme', async ({ page }) => {
  await openTheme(page);

  await page.evaluate(() => window.devtoolsFixture.openCapture('a.capture'));
  await page.getByRole('tab', { name: 'Theme' }).click();

  await expect(
    page.getByText('This client has no theme to show.')
  ).toBeVisible();
});

test('shows the theme a capture file saved, with nothing to switch', async ({
  page,
}) => {
  const saved: ThemeSnapshot = {
    mode: 'light',
    system: 'dark',
    current: 'user-theme-1',
    light: 'user-theme-1',
    dark: 'Saved Dark',
    themes: [
      { id: 'Saved Dark', name: 'Saved Dark', mode: 'dark' },
      { id: 'user-theme-1', name: 'Saved paper', mode: 'light' },
    ],
  };
  const capture = {
    ...CAPTURE,
    sources: [
      ...CAPTURE.sources,
      { id: 'theme', title: 'Theme', snapshot: saved, events: [] },
    ],
  };
  await page.goto('/tests/ui/devtools/index.html');
  await page.getByRole('tab', { name: 'Capture', exact: true }).click();
  await page.getByLabel('Capture file').setInputFiles({
    name: 'saved.json',
    mimeType: 'application/json',
    buffer: Buffer.from(JSON.stringify(capture)),
  });
  await page.getByRole('tab', { name: 'Theme' }).click();

  // The file's theme, not the live page's "Fixture Dark".
  await expect(current(page)).toHaveText('Saved paper');
  await expect(modeSentence(page)).toHaveText('Fixed to light mode.');
  await expect(theme(page, 'Saved paper')).toBeChecked();
  await expect(theme(page, 'Saved Dark')).toBeDisabled();
  await expect(mode(page, 'Dark')).toBeDisabled();
  await expect(themes(page)).toContainText(
    'A capture file shows the theme the page had.'
  );
});
