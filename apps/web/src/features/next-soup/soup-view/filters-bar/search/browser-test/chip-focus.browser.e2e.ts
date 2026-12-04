import { expect, type Page, test } from '@playwright/test';

const PAGE =
  '/src/features/next-soup/soup-view/filters-bar/search/browser-test/chip-focus.html';

const TYPE = '[role="group"][aria-label="Type"] button';
const TAGS = 'button[aria-label="Change Tags filter"]';

const background = (page: Page, selector: string) =>
  page.locator(selector).evaluate((el) => getComputedStyle(el).backgroundColor);

// Any colour with no alpha: rgba(…, 0), oklab(… / 0) or transparent.
const transparent = (color: string) =>
  color === 'transparent' || /[,/]\s*0\)$/.test(color);

for (const theme of ['light', 'dark']) {
  test(`a chip reached with Tab shows its hover tint (${theme})`, async ({
    page,
  }) => {
    await page.goto(`${PAGE}?theme=${theme}`);
    await page.getByRole('textbox', { name: 'Search' }).focus();
    const resting = await background(page, TAGS);
    expect(transparent(resting)).toBe(true);

    await page.keyboard.press('Tab');
    await expect(page.locator(TYPE)).toBeFocused();
    const typeFocused = await background(page, TYPE);
    expect(transparent(typeFocused)).toBe(false);
    expect(await background(page, TAGS)).toBe(resting);

    await page.keyboard.press('Tab');
    await expect(page.locator(TAGS)).toBeFocused();
    expect(await background(page, TAGS)).toBe(typeFocused);
    expect(transparent(await background(page, TYPE))).toBe(true);

    // The focus tint is the chip's hover tint.
    await page.getByRole('textbox', { name: 'Search' }).focus();
    await page.locator(TAGS).hover();
    expect(await background(page, TAGS)).toBe(typeFocused);
  });
}
