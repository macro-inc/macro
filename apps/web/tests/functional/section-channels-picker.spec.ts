import { expect, type Page, test } from '@playwright/test';
import type {} from './section-channels-picker/fixture';

const FIXTURE = '/tests/functional/section-channels-picker/index.html';

/** Opens the picker from a section's `+` on an account with this many joined
 * channels, half of them DMs. */
async function openPicker(page: Page, channels: number) {
  await page.route('https://**', (route) => route.abort());
  await page.goto(`${FIXTURE}?channels=${channels}`);
  await page.getByRole('button', { name: 'Add channels to Customers' }).click();
  return page.getByRole('dialog');
}

test('opens with only the rows on screen for a 21,700-channel account', async ({
  page,
}) => {
  const picker = await openPicker(page, 21_700);
  await expect(picker.getByPlaceholder('Search channels')).toBeVisible();
  await expect(picker.getByRole('checkbox').first()).toBeVisible();

  // 10,849 channels can go in the section; a window of them is mounted.
  expect(await picker.getByRole('checkbox').count()).toBeLessThan(60);

  // The last one is still reachable by scrolling.
  const list = picker.locator('[aria-busy]').last();
  await list.evaluate((element) => {
    element.scrollTop = element.scrollHeight;
  });
  await expect(picker.getByText('customer 21699')).toBeVisible();
  expect(await picker.getByRole('checkbox').count()).toBeLessThan(60);
});

test('adds a channel found by search from a large account', async ({
  page,
}) => {
  const picker = await openPicker(page, 21_700);
  await picker.getByPlaceholder('Search channels').fill('customer 20001');
  await picker.getByText('customer 20001').click();
  await picker.getByRole('button', { name: 'Add 1 channel' }).click();

  await expect(picker).toBeHidden();
  expect(await page.evaluate(() => window.addedChannelIds)).toEqual([
    'channel-20001',
  ]);
});

test('keeps the focused row when the list scrolls past it', async ({
  page,
}) => {
  const picker = await openPicker(page, 21_700);
  await picker.getByRole('checkbox', { name: 'customer 00003' }).focus();

  const list = picker.locator('[aria-busy]').last();
  await list.evaluate((element) => {
    element.scrollTop = element.scrollHeight;
  });
  await expect(picker.getByText('customer 21699')).toBeVisible();

  // Focus stayed on the row, so Space still chooses it.
  await page.keyboard.press('Space');
  await picker.getByRole('button', { name: 'Add 1 channel' }).click();
  await expect(picker).toBeHidden();
  expect(await page.evaluate(() => window.addedChannelIds)).toEqual([
    'channel-00003',
  ]);
});

test('leaves out DMs and channels already in the section', async ({ page }) => {
  const picker = await openPicker(page, 10);
  // channel-00001 is in the section; the even ones are DMs.
  await expect(picker.getByRole('checkbox')).toHaveCount(4);
  await expect(picker.getByText('customer 00001')).toHaveCount(0);
  await expect(picker.getByText('customer 00003')).toBeVisible();
});
