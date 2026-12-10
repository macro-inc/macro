import { expect, type Page, test } from '@playwright/test';

const fixture = '/tests/functional/database-board-move-tap/index.html';

test.use({
  viewport: { width: 390, height: 844 },
  hasTouch: true,
  isMobile: true,
});

async function open(page: Page) {
  await page.routeWebSocket('**', (socket) => socket.close());
  await page.route('https://**', (route) => route.abort());
  await page.route('**/__macro_dev/**', (route) => route.abort());
  await page.addInitScript(() => {
    window.clicks = 0;
    window.addEventListener('click', () => window.clicks++, true);
  });
  await page.goto(fixture);
}

const clicks = (page: Page) => page.evaluate(() => window.clicks);

/** Taps Acme's Move choice where Globex's notes land once Acme has left the lane. */
async function tapWonOverGlobexNotes(page: Page) {
  const acme = await page.locator('article', { hasText: 'Acme' }).boundingBox();
  const globex = await page
    .locator('article', { hasText: 'Globex' })
    .boundingBox();
  const notes = await page
    .getByRole('button', { name: /^Notes: Globex/ })
    .boundingBox();
  await page.getByRole('button', { name: 'Move Acme' }).tap();
  const won = page.getByRole('menuitem', { name: 'Won' });
  await expect(won).toBeVisible();
  const item = await won.boundingBox();
  if (!acme || !globex || !notes || !item) throw new Error('missing layout');
  const landed = { ...notes, y: acme.y + (notes.y - globex.y) };
  const left = Math.max(item.x, landed.x);
  const right = Math.min(item.x + item.width, landed.x + landed.width);
  const top = Math.max(item.y, landed.y);
  const bottom = Math.min(item.y + item.height, landed.y + landed.height);
  expect(right - left).toBeGreaterThan(4);
  expect(bottom - top).toBeGreaterThan(4);
  const before = await clicks(page);
  await page.touchscreen.tap((left + right) / 2, (top + bottom) / 2);
  await expect.poll(() => clicks(page)).toBeGreaterThan(before);
}

test('a tapped Move choice moves the card and opens nothing on the card that takes its place', async ({
  page,
}) => {
  await open(page);
  await tapWonOverGlobexNotes(page);
  await expect(
    page
      .locator('[aria-label="Won lane records"]')
      .getByRole('button', { name: 'Move Acme' })
  ).toBeAttached();
  await expect(page.getByRole('textbox')).toHaveCount(0);
  await expect(
    page.getByRole('button', { name: /^Notes: Globex/ })
  ).toBeVisible();
  expect(await page.evaluate(() => window.writes)).toEqual([]);
});

test('the tap after a Move choice presses what it lands on', async ({
  page,
}) => {
  await open(page);
  await tapWonOverGlobexNotes(page);
  await page.getByRole('button', { name: /^Notes: Globex/ }).tap();
  await expect(page.getByRole('textbox', { name: 'Edit Notes' })).toBeFocused();
});
