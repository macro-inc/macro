import { expect, type Page, test } from '@playwright/test';

type ParkedWork = { renders: number; measures: number; ticks: number };

const PAGE = '/tests/functional/desktop-tabs/index.html';

const call = <T>(page: Page, run: string) =>
  page.evaluate(`window.tabsFixture.${run}`) as Promise<T>;

const layer = (page: Page, name: 'a' | 'b') =>
  page.locator(`[data-layer="${name}"]`);

test('a parked tab holds its render work and catches up at once when shown', async ({
  page,
}) => {
  const errors: string[] = [];
  page.on('pageerror', (error) => errors.push(error.message));
  await page.goto(PAGE);
  await expect(layer(page, 'a').locator('[data-held]')).toHaveText('0');

  // Tab a is live; park it by showing b, then the source changes 50 times.
  await call(page, "show('b')");
  await call(page, 'stream(50)');
  await expect(layer(page, 'b').locator('[data-held]')).toHaveText('50');
  // Long enough for many ticks of the 20 ms clock.
  await page.waitForTimeout(300);
  expect(await call<ParkedWork>(page, 'parkedWork()')).toEqual({
    renders: 0,
    measures: 0,
    ticks: 0,
  });
  await expect(layer(page, 'a').locator('[data-held]')).toHaveText('0');

  await call(page, "show('a')");
  await expect(layer(page, 'a').locator('[data-held]')).toHaveText('50', {
    timeout: 500,
  });
  expect(errors).toEqual([]);
});

test('a draft and a scroll position survive parking and showing a tab', async ({
  page,
}) => {
  await page.goto(PAGE);
  const draft = layer(page, 'a').getByRole('textbox', { name: 'Draft' });
  const scroller = layer(page, 'a').locator('[data-scroller]');
  await draft.fill('first tab draft');
  await scroller.evaluate((element) => {
    element.scrollTop = 640;
  });

  await call(page, "show('b')");
  await call(page, 'stream(10)');
  await call(page, "show('a')");

  await expect(draft).toHaveValue('first tab draft');
  await expect
    .poll(() => scroller.evaluate((element) => element.scrollTop))
    .toBe(640);
});

test('a reply on screen in a parked tab is not read until the tab shows', async ({
  page,
}) => {
  await page.goto(PAGE);
  const reply = page.locator('[data-reply]');
  await expect(reply).toHaveAttribute('data-read-visible', 'yes');

  await call(page, 'parkReply(true)');
  await expect(reply).toHaveAttribute('data-read-visible', 'no');
  // Still in view and painted, yet its tab is in the background.
  await reply.scrollIntoViewIfNeeded();
  await page.waitForTimeout(200);
  await expect(reply).toHaveAttribute('data-read-visible', 'no');

  await call(page, 'parkReply(false)');
  await expect(reply).toHaveAttribute('data-read-visible', 'yes');
});
