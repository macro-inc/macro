import { expect, type Page, test } from '@playwright/test';

const FIXTURE = '/src/lib/core/email-link/browser-test/account-chooser.html';

// A bearer token the client reads as unexpired; the fake auth service accepts it.
const TOKEN = [
  'e30',
  Buffer.from(JSON.stringify({ exp: 4_102_444_800 })).toString('base64'),
  'signature',
].join('.');

/**
 * Opens the fixture over a fake auth service that offers Gmail and Outlook,
 * and returns the consent starts the page asked for.
 */
async function open(page: Page) {
  const consentStarts: string[] = [];
  await page.routeWebSocket('**', (socket) => socket.close());
  await page.route('**/*', async (route) => {
    const url = new URL(route.request().url());
    const cors = {
      'access-control-allow-origin': route.request().headers().origin ?? '*',
      'access-control-allow-credentials': 'true',
      'access-control-allow-headers': 'authorization, content-type',
    };
    if (route.request().method() === 'OPTIONS') {
      await route.fulfill({ status: 204, headers: cors });
      return;
    }
    if (url.pathname.endsWith('/jwt/macro_api_token')) {
      await route.fulfill({ headers: cors, json: { macro_api_token: TOKEN } });
      return;
    }
    if (url.pathname.endsWith('/link/email/providers')) {
      await route.fulfill({
        headers: cors,
        json: { gmail: true, outlook: true },
      });
      return;
    }
    if (/\/link\/(gmail|outlook)$/.test(url.pathname))
      consentStarts.push(url.pathname);
    // The dev server proxies this prefix to the hosted dev backend.
    if (
      url.hostname !== 'localhost' ||
      url.pathname.startsWith('/__macro_dev/')
    ) {
      await route.abort();
      return;
    }
    await route.fulfill({ response: await route.fetch() });
  });
  await page.goto(FIXTURE);
  await expect(page.getByRole('button', { name: 'From Calendar' })).toBeVisible(
    { timeout: 180_000 }
  );
  return consentStarts;
}

test('titles the chooser for the calendar when a calendar entry point opens it', async ({
  page,
}) => {
  const consentStarts = await open(page);
  await page.getByRole('button', { name: 'From Calendar' }).click();
  const chooser = page.getByRole('dialog');
  await expect(chooser.getByRole('heading')).toHaveText('Connect calendar');
  await expect(chooser.getByRole('button', { name: /Outlook/ })).toBeVisible();

  await page.keyboard.press('Escape');
  await expect(chooser).toBeHidden();
  await expect(page.getByTestId('ended')).toHaveText('1');
  expect(new URL(page.url()).pathname).toBe(FIXTURE);
  expect(consentStarts).toEqual([]);
});

test("keeps the composer's Connect Google titled for email, though it asks for the calendar too", async ({
  page,
}) => {
  const consentStarts = await open(page);
  await page.getByRole('button', { name: 'From the composer' }).click();
  const chooser = page.getByRole('dialog');
  await expect(chooser.getByRole('heading')).toHaveText('Connect email');

  await chooser.getByRole('button', { name: 'Cancel' }).click();
  await expect(chooser).toBeHidden();
  await expect(page.getByTestId('ended')).toHaveText('1');
  expect(new URL(page.url()).pathname).toBe(FIXTURE);
  expect(consentStarts).toEqual([]);
});
