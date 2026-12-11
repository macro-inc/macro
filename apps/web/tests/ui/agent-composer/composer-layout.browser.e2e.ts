import { mkdirSync } from 'node:fs';
import { expect, type Page, test } from '@playwright/test';

async function stubExternalNetwork(page: Page) {
  await page.route('https://**', (route) =>
    route.fulfill({
      status: 200,
      contentType: 'application/json',
      body: '{}',
    })
  );
}

async function measureComposer(page: Page) {
  const composer = page.locator('[data-composer-content]').first();
  await expect(composer).toBeVisible();
  const sendButton = page.getByRole('button', { name: 'Send' }).first();
  await expect(sendButton).toBeVisible();

  const viewport = page.viewportSize();
  expect(viewport).not.toBeNull();

  const paneBox = await page
    .locator('[data-session-host]')
    .first()
    .boundingBox();
  const composerBox = await composer.boundingBox();
  const sendBox = await sendButton.boundingBox();
  expect(paneBox).not.toBeNull();
  expect(composerBox).not.toBeNull();
  expect(sendBox).not.toBeNull();

  const paneBottom = paneBox!.y + paneBox!.height;
  const composerBottom = composerBox!.y + composerBox!.height;
  const sendBottom = sendBox!.y + sendBox!.height;

  return {
    viewportHeight: viewport!.height,
    paneBottom,
    composerBottom,
    sendBottom,
    bottomMargin: paneBottom - composerBottom,
    sendBottomMargin: paneBottom - sendBottom,
  };
}

const SCENARIOS = [
  {
    name: 'home preview with outage banner',
    query: 'host=home&banner=outage&transcript=empty',
    screenshotName: 'outage-dark',
  },
  {
    name: 'home preview with outage banner (light)',
    query: 'theme=light&host=home&banner=outage&transcript=long',
    screenshotName: 'outage-light',
  },
  {
    name: 'home preview with reconnect banner',
    query: 'host=home&banner=reconnect&transcript=empty',
  },
  {
    name: 'home preview with preview banner',
    query: 'host=home&banner=preview&transcript=empty',
  },
  {
    name: 'home preview with both preview and reconnect banners',
    query: 'host=home&banner=both&transcript=long',
  },
  {
    name: 'home preview with no banner',
    query: 'host=home&banner=none&transcript=empty',
  },
  {
    name: 'standalone split with reconnect banner and desktop titlebar',
    query: 'host=split&banner=reconnect&titlebar=1&transcript=long',
  },
];

for (const scenario of SCENARIOS) {
  test(`keeps full agent composer and action row inside pane: ${scenario.name}`, async ({
    page,
  }) => {
    await stubExternalNetwork(page);
    const pageErrors: string[] = [];
    page.on('pageerror', (error) => pageErrors.push(error.message));

    const query = scenario.query.includes('theme=')
      ? scenario.query
      : `theme=dark&${scenario.query}`;
    await page.goto(`/tests/ui/agent-composer/index.html?${query}`);
    const metrics = await measureComposer(page);

    const captureDir = process.env.CAPTURE_SCREENSHOT_DIR;
    if (captureDir && scenario.screenshotName) {
      mkdirSync(captureDir, { recursive: true });
      await page.screenshot({
        path: `${captureDir}/${scenario.screenshotName}.png`,
      });
    }

    expect(pageErrors).toEqual([]);
    expect(metrics.composerBottom).toBeLessThanOrEqual(metrics.paneBottom);
    expect(metrics.sendBottom).toBeLessThanOrEqual(metrics.paneBottom);
    expect(metrics.bottomMargin).toBeGreaterThanOrEqual(6);
    expect(metrics.sendBottomMargin).toBeGreaterThanOrEqual(10);
    expect(metrics.composerBottom).toBeLessThanOrEqual(metrics.viewportHeight);
  });
}

test('stays inside pane on a short desktop viewport (1280x600)', async ({
  page,
}) => {
  await stubExternalNetwork(page);
  const pageErrors: string[] = [];
  page.on('pageerror', (error) => pageErrors.push(error.message));

  await page.setViewportSize({ width: 1280, height: 600 });
  await page.goto(
    '/tests/ui/agent-composer/index.html?theme=light&host=home&banner=both&titlebar=1'
  );
  const metrics = await measureComposer(page);

  expect(pageErrors).toEqual([]);
  expect(metrics.composerBottom).toBeLessThanOrEqual(metrics.paneBottom);
  expect(metrics.sendBottom).toBeLessThanOrEqual(metrics.paneBottom);
  expect(metrics.bottomMargin).toBeGreaterThanOrEqual(6);
});

test('keeps composer anchored when dismissing the outage banner', async ({
  page,
}) => {
  await stubExternalNetwork(page);
  const pageErrors: string[] = [];
  page.on('pageerror', (error) => pageErrors.push(error.message));

  await page.goto(
    '/tests/ui/agent-composer/index.html?theme=dark&host=home&banner=outage&transcript=long'
  );
  const beforeDismiss = await measureComposer(page);
  expect(beforeDismiss.composerBottom).toBeLessThanOrEqual(
    beforeDismiss.paneBottom
  );
  expect(beforeDismiss.sendBottomMargin).toBeGreaterThanOrEqual(10);

  await page.getByRole('button', { name: 'Dismiss' }).click();
  await expect(
    page.getByText(/upstream issue with third party AI connections/)
  ).toHaveCount(0);

  const afterDismiss = await measureComposer(page);
  expect(pageErrors).toEqual([]);
  expect(afterDismiss.composerBottom).toBeLessThanOrEqual(
    afterDismiss.paneBottom
  );
  expect(afterDismiss.sendBottomMargin).toBeGreaterThanOrEqual(10);
});

const HEADER_OFFSET = 112;
const OUTAGE_UNDER_HEADER = `/tests/ui/agent-composer/index.html?theme=dark&host=split&banner=outage&transcript=long&offset=${HEADER_OFFSET}`;

async function boxOf(page: Page, selector: string) {
  const box = await page.locator(selector).first().boundingBox();
  expect(box).not.toBeNull();
  return box!;
}

test('leaves the header offset to the transcript on desktop', async ({
  page,
}) => {
  await stubExternalNetwork(page);
  await page.goto(OUTAGE_UNDER_HEADER);
  const host = await boxOf(page, '[data-session-host]');
  const notice = await boxOf(page, '[role="status"]');
  const start = await boxOf(page, '[data-transcript-start]');

  expect(notice.y - host.y).toBeLessThan(HEADER_OFFSET);
  expect(start.height).toBe(HEADER_OFFSET + 16);
});

test.describe('phone', () => {
  test.use({
    viewport: { width: 390, height: 844 },
    hasTouch: true,
    isMobile: true,
  });

  test('puts the outage notice below the floating header and starts the transcript below it', async ({
    page,
  }) => {
    await stubExternalNetwork(page);
    const pageErrors: string[] = [];
    page.on('pageerror', (error) => pageErrors.push(error.message));

    await page.goto(OUTAGE_UNDER_HEADER);
    const host = await boxOf(page, '[data-session-host]');
    const notice = await boxOf(page, '[role="status"]');
    const start = await boxOf(page, '[data-transcript-start]');

    expect(pageErrors).toEqual([]);
    expect(notice.y - host.y).toBeGreaterThanOrEqual(HEADER_OFFSET);
    // Below the notice the header is already cleared: the transcript only
    // keeps its own top padding.
    expect(start.y).toBeGreaterThanOrEqual(notice.y + notice.height);
    expect(start.height).toBe(16);

    const dismiss = page.getByRole('button', { name: 'Dismiss' });
    const button = await dismiss.boundingBox();
    expect(button).not.toBeNull();
    // A touch target of at least 44px: 4px outside each corner of the 36px
    // button still hits it.
    const corners = [
      { x: button!.x - 4, y: button!.y - 4 },
      { x: button!.x + button!.width + 4, y: button!.y - 4 },
      { x: button!.x - 4, y: button!.y + button!.height + 4 },
      { x: button!.x + button!.width + 4, y: button!.y + button!.height + 4 },
    ];
    const hits = await page.evaluate(
      (points) =>
        points.map((point) =>
          document
            .elementFromPoint(point.x, point.y)
            ?.closest('button')
            ?.getAttribute('aria-label')
        ),
      corners
    );
    expect(hits).toEqual(['Dismiss', 'Dismiss', 'Dismiss', 'Dismiss']);

    await dismiss.tap();
    await expect(page.locator('[role="status"]')).toHaveCount(0);
    await expect
      .poll(async () => (await boxOf(page, '[data-transcript-start]')).height)
      .toBe(HEADER_OFFSET + 16);
    const after = await boxOf(page, '[data-transcript-start]');
    expect(after.y).toBe(host.y);
  });
});

test.describe('tablet', () => {
  test.use({
    viewport: { width: 820, height: 1180 },
    hasTouch: true,
    isMobile: true,
  });

  for (const banner of ['outage', 'none']) {
    test(`keeps the Agents view session header in its reserved space: ${banner}`, async ({
      page,
    }) => {
      await stubExternalNetwork(page);
      await page.goto(
        `/tests/ui/agent-composer/index.html?theme=dark&host=agents&banner=${banner}`
      );
      await expect(page.locator('[data-view-shell-top-bar]')).toHaveCount(1);
      // The inset settles after the bar reports its height.
      await expect(async () => {
        const frame = await boxOf(page, '[data-view-shell-main]');
        const header = await boxOf(page, '[data-view-shell-top-bar]');
        const content = await boxOf(page, '[data-session-host="agents"]');

        expect(header.height).toBeGreaterThan(0);
        expect(header.y).toBe(frame.y);
        expect(content.y).toBeGreaterThanOrEqual(header.y + header.height);
        if (banner === 'outage') {
          const notice = await boxOf(page, '[role="status"]');
          expect(notice.y).toBeGreaterThanOrEqual(header.y + header.height);
        }
      }).toPass();
    });
  }
});
