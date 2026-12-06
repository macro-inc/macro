import { expect, type Page, test } from '@playwright/test';

const focused = (page: Page) =>
  page.evaluate(() => {
    const active = document.activeElement;
    const pageNumber = active?.getAttribute('data-page-number');
    if (pageNumber) return `page ${pageNumber}`;
    if (active?.classList.contains('pdfViewerContainer')) return 'viewer';
    return active?.tagName.toLowerCase();
  });

const scrollTop = (page: Page) =>
  page.locator('.pdfViewerContainer').evaluate((viewer) => viewer.scrollTop);

/** Scrolls page 2 out of view, as finding a word on a later page does. */
const scrollPastPage = async (page: Page) => {
  const viewer = page.locator('.pdfViewerContainer');
  await viewer.evaluate((scroller) => {
    scroller.scrollTop = 2300;
  });
  const top = await scrollTop(page);
  const pageBottom = await page
    .locator('[data-page-number="2"]')
    .evaluate(
      (pdfPage: HTMLElement) => pdfPage.offsetTop + pdfPage.offsetHeight
    );
  expect(top).toBeGreaterThan(pageBottom);
  return top;
};

const findFromPage = async (page: Page) => {
  await page.goto('/');
  await page.locator('[data-page-number="2"]').click();
  expect(await focused(page)).toBe('page 2');
  await page.keyboard.press('ControlOrMeta+f');
  await expect(page.getByPlaceholder('Find')).toBeFocused();
  await page.keyboard.type('agreement');
  await expect(page.getByPlaceholder('Find')).toHaveValue('agreement');
};

test('Escape in the find bar gives the page back, where the search left the PDF', async ({
  page,
}) => {
  await findFromPage(page);
  const before = await scrollPastPage(page);
  await page.keyboard.press('Escape');
  await expect(page.getByPlaceholder('Find')).toHaveCount(0);
  expect(await focused(page)).toBe('page 2');
  expect(await scrollTop(page)).toBe(before);
  await page.keyboard.press('PageDown');
  await expect.poll(() => scrollTop(page)).toBeGreaterThan(before);
});

test('the close button and the open shortcut give the page back too', async ({
  page,
}) => {
  await findFromPage(page);
  const before = await scrollPastPage(page);
  await page.getByRole('button', { name: 'Close find bar' }).click();
  await expect(page.getByPlaceholder('Find')).toHaveCount(0);
  expect(await focused(page)).toBe('page 2');
  expect(await scrollTop(page)).toBe(before);

  await page.keyboard.press('ControlOrMeta+f');
  await expect(page.getByPlaceholder('Find')).toBeFocused();
  await page.keyboard.press('ControlOrMeta+f');
  await expect(page.getByPlaceholder('Find')).toHaveCount(0);
  expect(await focused(page)).toBe('page 2');
  expect(await scrollTop(page)).toBe(before);
});

test('a page gone while the bar was open gives the focus to the viewer', async ({
  page,
}) => {
  await findFromPage(page);
  await page.locator('[data-page-number="2"]').evaluate((pdfPage) => {
    pdfPage.remove();
  });
  await page.keyboard.press('Escape');
  await expect(page.getByPlaceholder('Find')).toHaveCount(0);
  expect(await focused(page)).toBe('viewer');
});
