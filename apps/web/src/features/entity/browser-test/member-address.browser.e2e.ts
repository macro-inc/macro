import { expect, type Locator, test } from '@playwright/test';

const ADDRESS = 'ana@example.com';
const CHANNELS = [
  'Launch',
  'Roadmap',
  'Quarterly planning and launch coordination',
];

test.beforeEach(async ({ page }) => {
  await page.route('**/*', async (route) => {
    const url = new URL(route.request().url());
    // The dev server proxies `/__macro_dev/` to the hosted backend.
    if (
      url.hostname === 'localhost' &&
      !url.pathname.startsWith('/__macro_dev/')
    )
      await route.continue();
    else await route.fulfill({ status: 401, body: '{}' });
  });
  await page.routeWebSocket('**/*', (socket) => socket.close());
  await page.goto('/src/features/entity/browser-test/member-address.html');
  // The first load pre-bundles the app's dependencies.
  await expect(page.getByTestId('list-wide').getByText('Roadmap')).toBeVisible({
    timeout: 60_000,
  });
});

/** The address on each of a list's rows, in row order. */
async function addresses(list: Locator) {
  const shown = list.getByText(ADDRESS, { exact: true });
  await expect(shown).toHaveCount(CHANNELS.length);
  return shown.all();
}

test('a wide list shows every channel member address in full in one column', async ({
  page,
}) => {
  const list = page.getByTestId('list-wide');
  // Launch shows its latest message; Roadmap and the long name don't.
  await expect(list.getByText('Shipping on Friday').first()).toBeVisible();
  const lefts: number[] = [];
  for (const address of await addresses(list)) {
    const box = await address.boundingBox();
    if (!box) throw new Error('Address is not laid out');
    lefts.push(Math.round(box.x));
    expect(
      await address.evaluate((el) => el.scrollWidth <= el.clientWidth)
    ).toBe(true);
  }
  expect(new Set(lefts).size).toBe(1);
});

test('a narrow list shows the address right after each channel name', async ({
  page,
}) => {
  const list = page.getByTestId('list-narrow');
  const shown = await addresses(list);
  for (const [i, name] of CHANNELS.entries()) {
    await expect(list.getByText(`${name} ${ADDRESS}`)).toBeVisible();
    await expect(shown[i]).toBeVisible();
  }
});
