import { devices, expect, test } from '@playwright/test';

const fixture = '/src/features/drive-view/browser-test/pdf-detail-frame.html';

// An iPhone's keyboard finds with Cmd+F, whatever the machine running the test.
test.use({ ...devices['iPhone 13'], defaultBrowserType: 'chromium' });

let pageErrors: string[] = [];

test.afterEach(() => {
  expect(pageErrors).toEqual([]);
});

test('on a phone a PDF in Drive starts its toolbar below the floating header, its buttons take taps, and the find bar opens just under it', async ({
  page,
}) => {
  pageErrors = [];
  page.on('pageerror', (error) => pageErrors.push(error.message));
  await page.goto(fixture);
  await expect(page.locator('html')).toHaveAttribute(
    'data-touch-device',
    'true'
  );

  const header = await page.getByTestId('touch-header').boundingBox();
  const toolbar = await page
    .getByRole('button', { name: 'Text Box' })
    .locator('..')
    .boundingBox();
  expect(header).not.toBeNull();
  expect(toolbar).not.toBeNull();
  if (!header || !toolbar) return;
  const toolbarBottom = toolbar.y + toolbar.height;
  expect(toolbar.y).toBeGreaterThanOrEqual(header.y + header.height);

  for (const name of ['Text Box', 'Signature', 'Comment', 'Show Tabs']) {
    const button = page.getByRole('button', { name });
    await button.tap({ timeout: 5_000 });
    await expect(button).toHaveAttribute('aria-pressed', 'true');
  }

  // The header is already cleared, so the viewer doesn't pad for it again:
  // the first page sits only its own 16px margin below the toolbar.
  const firstPage = page.locator('[data-page-number="1"]');
  const pageBox = await firstPage.boundingBox();
  expect(pageBox).not.toBeNull();
  if (!pageBox) return;
  expect(pageBox.y - toolbarBottom).toBeCloseTo(16, 0);

  await firstPage.tap();
  await page.keyboard.press('Meta+f');
  await expect(page.getByPlaceholder('Find')).toBeFocused();
  const bar = await page.locator('[data-find-bar]').boundingBox();
  expect(bar).not.toBeNull();
  if (!bar) return;
  expect(bar.y - toolbarBottom).toBeCloseTo(8, 0);

  await page
    .getByRole('button', { name: 'Close find bar' })
    .tap({ timeout: 5_000 });
  await expect(page.getByPlaceholder('Find')).toHaveCount(0);
});
