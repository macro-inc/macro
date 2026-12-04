import { expect, type Page, test } from '@playwright/test';
import en from '../../../../lib/i18n/locales/en';
import { CALENDAR_HEADER_BROWSER_PORT } from './port';

const ORIGIN = `http://127.0.0.1:${CALENDAR_HEADER_BROWSER_PORT}`;

// A cold dev server takes most of a minute to serve the sidebar's first load.
test.describe.configure({ timeout: 120_000 });
test.use({ viewport: { width: 900, height: 900 } });

const words = en.calendar;
const SECTIONS = [
  words.bookingLinks,
  words.upcomingEvents,
  words.calendars,
] as const;
const ACCOUNT = 'viewer@example.com';

function sidebar(page: Page) {
  return page.getByRole('complementary', {
    name: words.navigation,
    exact: true,
  });
}

function heading(page: Page, name: string) {
  return sidebar(page).getByRole('button', { name, exact: true });
}

function account(page: Page) {
  return sidebar(page).locator(
    `button[aria-label="${words.collapseAccount.replace('{{email}}', ACCOUNT)}"], button[aria-label="${words.expandAccount.replace('{{email}}', ACCOUNT)}"]`
  );
}

async function reload(page: Page) {
  await page.reload();
  await expect(heading(page, words.upcomingEvents)).toBeVisible();
}

// Class web-cal-sidebar-collapse: when this fails, a sidebar section the
// person folded away (Upcoming events) opens again on the next load.
test('every folded calendar sidebar section stays folded after a reload, and open after reopening', async ({
  page,
}) => {
  await page.goto(`${ORIGIN}/sidebar.html?viewer`);
  await expect(heading(page, words.upcomingEvents)).toBeVisible();

  await expect(account(page)).toHaveAttribute('aria-expanded', 'true');
  await account(page).click();
  await expect(account(page)).toHaveAttribute('aria-expanded', 'false');
  for (const name of SECTIONS) {
    await expect(heading(page, name)).toHaveAttribute('aria-expanded', 'true');
    await heading(page, name).click();
    await expect(heading(page, name)).toHaveAttribute('aria-expanded', 'false');
  }

  await reload(page);
  for (const name of SECTIONS)
    await expect(heading(page, name), name).toHaveAttribute(
      'aria-expanded',
      'false'
    );

  for (const name of SECTIONS) {
    await heading(page, name).click();
    await expect(heading(page, name)).toHaveAttribute('aria-expanded', 'true');
  }
  await expect(account(page)).toHaveAttribute('aria-expanded', 'false');
  await account(page).click();
  await expect(account(page)).toHaveAttribute('aria-expanded', 'true');

  await reload(page);
  for (const name of SECTIONS)
    await expect(heading(page, name), name).toHaveAttribute(
      'aria-expanded',
      'true'
    );
  await expect(account(page)).toHaveAttribute('aria-expanded', 'true');
});
