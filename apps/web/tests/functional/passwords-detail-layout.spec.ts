import { expect, type Page, test } from '@playwright/test';

const FIXTURE = '/tests/functional/passwords-detail-layout/index.html';
const PRIMARY_ITEM_ID = '019a0000-0000-7000-8000-000000000001';

async function openFixture(
  page: Page,
  options: {
    theme?: 'dark' | 'light';
    width?: number;
    select?: string;
  } = {}
) {
  await page.routeWebSocket('**', (socket) => socket.close());
  await page.route('https://**', (route) => route.abort());
  await page.route('**/__macro_dev/**', (route) => route.abort());
  const params = new URLSearchParams();
  if (options.theme) params.set('theme', options.theme);
  if (options.width !== undefined) params.set('width', String(options.width));
  if (options.select) params.set('select', options.select);
  await page.goto(`${FIXTURE}?${params.toString()}`);
  await page.evaluate(() => document.fonts.ready);
}

async function expectOpaqueDetailBackground(page: Page) {
  const alpha = await page
    .locator('[data-view-shell-detail]')
    .evaluate((element) => {
      const bg = getComputedStyle(element).backgroundColor;
      const rgbaMatch = bg.match(
        /rgba?\(\s*[\d.]+\s*,\s*[\d.]+\s*,\s*[\d.]+(?:\s*,\s*([\d.]+))?\s*\)/
      );
      if (rgbaMatch)
        return rgbaMatch[1] === undefined ? 1 : Number(rgbaMatch[1]);
      // Modern CSS Color 4 (oklch/srgb): check trailing "/ <alpha>"
      const slashMatch = bg.match(/\/\s*([\d.]+)\s*\)$/);
      if (slashMatch) return Number(slashMatch[1]);
      return bg === 'transparent' ? 0 : 1;
    });
  expect(alpha).toBe(1);
}

for (const theme of ['dark', 'light'] as const) {
  test(`mid-width split pane (820px, ${theme}) replaces the list beside the docked sidebar with zero overlap`, async ({
    page,
  }) => {
    await page.setViewportSize({ width: 1280, height: 800 });
    await openFixture(page, {
      theme,
      width: 820,
      select: PRIMARY_ITEM_ID,
    });

    const aside = page.locator('[data-view-shell-aside]');
    const detail = page.locator('[data-view-shell-detail]');
    const main = page.locator('[data-view-shell-main]');

    await expect(aside).toBeVisible();
    await expect(detail).toBeVisible();
    await expect(detail).toHaveAttribute(
      'data-view-shell-detail-placement',
      'replace'
    );
    await expect(main).toBeHidden();
    await expect(
      page.getByRole('heading', { name: 'example.com' })
    ).toBeVisible();
    await expect(page.getByText('user@example.com')).toBeVisible();
    // List header toolbar must not bleed through behind the detail header.
    await expect(
      page.getByRole('button', { name: 'Search passwords' })
    ).toBeHidden();

    await expectOpaqueDetailBackground(page);

    const asideBox = await aside.boundingBox();
    const detailBox = await detail.boundingBox();
    expect(asideBox).not.toBeNull();
    expect(detailBox).not.toBeNull();
    if (!asideBox || !detailBox) return;

    // Detail sits strictly to the right of the docked sidebar without overlapping it.
    expect(asideBox.x + asideBox.width).toBeLessThanOrEqual(detailBox.x);
    expect(detailBox.width).toBeGreaterThanOrEqual(500);

    // Clicking Back returns to the All items list beside the sidebar.
    await page.getByRole('button', { name: 'Back', exact: true }).click();
    await expect(detail).toHaveCount(0);
    await expect(main).toBeVisible();
    await expect(
      page.getByRole('button', { name: 'Search passwords' })
    ).toBeVisible();

    // Selecting the item again and clicking Favorites in the docked sidebar leaves detail for that list.
    await page.getByRole('button', { name: /^example\.com/ }).click();
    await expect(detail).toBeVisible();
    await aside.getByRole('button', { name: 'Favorites' }).click();
    await expect(detail).toHaveCount(0);
    await expect(main).toBeVisible();
    await expect(page.getByText('Billing Portal')).toBeVisible();
  });
}

test('collapsing the sidebar at 820px switches from replace to side-by-side inline with Main left of Detail', async ({
  page,
}) => {
  await page.setViewportSize({ width: 1280, height: 800 });
  await openFixture(page, {
    theme: 'dark',
    width: 820,
    select: PRIMARY_ITEM_ID,
  });

  const detail = page.locator('[data-view-shell-detail]');
  await expect(detail).toHaveAttribute(
    'data-view-shell-detail-placement',
    'replace'
  );

  await page.getByRole('button', { name: 'Hide navigation' }).click();
  await expect(detail).toHaveAttribute(
    'data-view-shell-detail-placement',
    'inline'
  );

  await expect
    .poll(async () => {
      const mainBox = await page
        .locator('[data-view-shell-main]')
        .boundingBox();
      const detailBox = await detail.boundingBox();
      if (!mainBox || !detailBox) return false;
      return mainBox.x + mainBox.width <= detailBox.x;
    })
    .toBe(true);
});

test('narrow split pane (600px) fills the pane with the detail and widens cleanly into 3-column inline order', async ({
  page,
}) => {
  await page.setViewportSize({ width: 1280, height: 800 });
  await openFixture(page, {
    theme: 'dark',
    width: 600,
    select: PRIMARY_ITEM_ID,
  });

  const detail = page.locator('[data-view-shell-detail]');
  const main = page.locator('[data-view-shell-main]');
  await expect(detail).toBeVisible();
  await expect(detail).toHaveAttribute(
    'data-view-shell-detail-placement',
    'replace'
  );
  await expect(main).toBeHidden();
  await expectOpaqueDetailBackground(page);

  const narrowBox = await detail.boundingBox();
  expect(narrowBox).not.toBeNull();
  if (!narrowBox) return;
  expect(narrowBox.x).toBeLessThanOrEqual(1);
  expect(narrowBox.width).toBeGreaterThanOrEqual(598);

  // Widening directly from 600px to 1280px must place Aside, Main, Detail left-to-right
  // once the 140ms sidebar transition settles.
  await page.evaluate(() => window.__setPaneWidth?.(1280));
  await expect(detail).toHaveAttribute(
    'data-view-shell-detail-placement',
    'inline'
  );
  await expect
    .poll(async () => {
      const asideBox = await page
        .locator('[data-view-shell-aside]')
        .boundingBox();
      const mainBox = await main.boundingBox();
      const wideDetailBox = await detail.boundingBox();
      if (!asideBox || !mainBox || !wideDetailBox) return false;
      return (
        asideBox.x + asideBox.width <= mainBox.x &&
        mainBox.x + mainBox.width <= wideDetailBox.x
      );
    })
    .toBe(true);
});

test('wide desktop (1280px) renders Aside, List, and Detail inline with no Back button', async ({
  page,
}) => {
  await page.setViewportSize({ width: 1280, height: 800 });
  await openFixture(page, {
    theme: 'light',
    width: 1280,
    select: PRIMARY_ITEM_ID,
  });

  const detail = page.locator('[data-view-shell-detail]');
  await expect(detail).toHaveAttribute(
    'data-view-shell-detail-placement',
    'inline'
  );
  await expect(
    page.getByRole('button', { name: 'Back', exact: true })
  ).toHaveCount(0);

  const asideBox = await page.locator('[data-view-shell-aside]').boundingBox();
  const mainBox = await page.locator('[data-view-shell-main]').boundingBox();
  const detailBox = await detail.boundingBox();
  expect(asideBox).not.toBeNull();
  expect(mainBox).not.toBeNull();
  expect(detailBox).not.toBeNull();
  if (!asideBox || !mainBox || !detailBox) return;

  expect(asideBox.x + asideBox.width).toBeLessThanOrEqual(mainBox.x);
  expect(mainBox.x + mainBox.width).toBeLessThanOrEqual(detailBox.x);
});

test.describe('mobile viewport (390x844)', () => {
  test.use({
    viewport: { width: 390, height: 844 },
    hasTouch: true,
    isMobile: true,
  });

  for (const theme of ['dark', 'light'] as const) {
    test(`replaces the list cleanly with opaque detail surface (${theme})`, async ({
      page,
    }) => {
      await openFixture(page, {
        theme,
        select: PRIMARY_ITEM_ID,
      });

      const detail = page.locator('[data-view-shell-detail]');
      const main = page.locator('[data-view-shell-main]');
      await expect(detail).toBeVisible();
      await expect(detail).toHaveAttribute(
        'data-view-shell-detail-placement',
        'replace'
      );
      await expect(main).toBeHidden();
      await expectOpaqueDetailBackground(page);

      const detailBox = await detail.boundingBox();
      expect(detailBox).not.toBeNull();
      if (!detailBox) return;
      expect(detailBox.x).toBeLessThanOrEqual(1);
      expect(detailBox.width).toBeGreaterThanOrEqual(388);

      await page.getByRole('button', { name: 'Back', exact: true }).click();
      await expect(detail).toHaveCount(0);
      await expect(main).toBeVisible();
    });
  }
});
