import { expect, type Page, test } from '@playwright/test';

const ALLOWED = 'A1b2C3d4E5f6G7h8I9j0Kl';
const DENIED = 'Z9y8X7w6V5u4T3s2R1q0Pp';
const ITEM_ID = '0198a4cc-e138-7670-a308-a6b766602701';
const ITEM_TITLE = 'Q3 acquisition plan';

/** Where to also copy every screenshot, for a PR; unset keeps them in test-results. */
const screenshotDirectory = process.env.PRIVATE_LINK_SCREENSHOT_DIR;

/**
 * A scripted storage service: the viewer has access to the item behind
 * ALLOWED, and none to the item behind DENIED, which answers 404 as an
 * unknown token does.
 */
async function serve(page: Page) {
  const resolved: string[] = [];
  await page.route(/\/private-links\/[A-Za-z0-9]{22}$/, (route, request) => {
    const headers = {
      'access-control-allow-origin': new URL(page.url()).origin,
      'access-control-allow-credentials': 'true',
      'access-control-allow-headers': '*',
      'access-control-allow-methods': 'GET,POST,OPTIONS',
    };
    if (request.method() === 'OPTIONS')
      return route.fulfill({ status: 204, headers });
    const token = new URL(request.url()).pathname.split('/').at(-1) ?? '';
    resolved.push(token);
    if (token === ALLOWED)
      return route.fulfill({ json: { path: `/md/${ITEM_ID}` }, headers });
    return route.fulfill({ status: 404, body: '', headers });
  });
  return { resolved };
}

async function shoot(page: Page, name: string) {
  const file = `${name}-${test.info().project.name}.png`;
  await page.screenshot({ path: test.info().outputPath(file) });
  if (screenshotDirectory)
    await page.screenshot({ path: `${screenshotDirectory}/${file}` });
}

test('a viewer with access lands on the item', async ({ page }) => {
  const net = await serve(page);
  await page.goto(`/?token=${ALLOWED}`);

  await expect(page.getByTestId('opened-item')).toHaveText(`/md/${ITEM_ID}`);
  expect(net.resolved).toEqual([ALLOWED]);
});

test('a viewer without access sees nothing about the item', async ({
  page,
}) => {
  await serve(page);
  await page.goto(`/?token=${DENIED}`);

  await expect(
    page.getByRole('heading', { name: "You don't have access to this link" })
  ).toBeVisible();
  await expect(
    page.getByText('Ask the person who shared it to give you access in Macro.')
  ).toBeVisible();
  await expect(page.getByText('Signed in as viewer@example.com')).toBeVisible();
  const text = (await page.locator('body').textContent()) ?? '';
  expect(text).not.toContain(ITEM_TITLE);
  expect(text).not.toContain(ITEM_ID);
  expect(text).not.toContain(DENIED);
  await expect(page.getByTestId('opened-item')).toHaveCount(0);
  await shoot(page, 'no-access');
});

test('a signed-out visitor is asked to sign in, and nothing resolves', async ({
  page,
}) => {
  const net = await serve(page);
  await page.goto(`/?token=${ALLOWED}&signedOut`);

  await expect(
    page.getByRole('heading', { name: 'Sign in to open this link' })
  ).toBeVisible();
  await shoot(page, 'signed-out');
  await page.getByRole('button', { name: 'Sign in' }).click();
  await expect(page.getByTestId('sign-in-asked')).toBeVisible();
  expect(net.resolved).toEqual([]);
});
