import { expect, type Page, test } from '@playwright/test';
import './fixture-api';

const CHANNEL = '11111111-1111-4111-8111-111111111111';
const PDF = '22222222-2222-4222-8222-222222222222';
const STACK = `/home/~/channel/${CHANNEL}/~/pdf/${PDF}`;
const OPENED_PDF = `opened=${encodeURIComponent(`/pdf/${PDF}`)}`;

test.beforeEach(async ({ page }) => {
  // Backend-free: nothing may reach a real service.
  await page.route(
    (url) => url.hostname !== '127.0.0.1',
    (route) => route.abort()
  );
});

const pdfHeading = (page: Page) => page.getByRole('heading', { name: 'PDF' });

/** A finger dragged in from the screen's left edge, as iOS's back swipe. */
async function swipeBack(page: Page) {
  const width = page.viewportSize()?.width ?? 390;
  const y = 400;
  const cdp = await page.context().newCDPSession(page);
  const touch = (type: 'touchStart' | 'touchMove' | 'touchEnd', x?: number) =>
    cdp.send('Input.dispatchTouchEvent', {
      type,
      touchPoints: x === undefined ? [] : [{ x, y }],
    });
  await touch('touchStart', 4);
  for (let x = 24; x <= width * 0.8; x += 24) await touch('touchMove', x);
  await touch('touchEnd');
  await cdp.detach();
}

const OPENERS = [
  {
    from: 'a channel attachment',
    start: `/channel/${CHANNEL}`,
    heading: 'Channel',
  },
  { from: 'a document mention', start: '/md/doc-one', heading: 'Document' },
];

for (const opener of OPENERS) {
  test(`Back leaves a PDF opened from ${opener.from}`, async ({ page }) => {
    await page.goto(`/#${opener.start}`);
    const behind = page.getByRole('heading', { name: opener.heading });
    await expect(behind).toBeVisible();

    await page.evaluate((id) => window.navigationFixture.openPdf(id), PDF);
    await expect(pdfHeading(page)).toBeInViewport();
    await page.getByRole('button', { name: 'Back' }).tap();
    await expect(pdfHeading(page)).toHaveCount(0);
    await expect(behind).toBeInViewport();

    await page.evaluate((id) => window.navigationFixture.openPdf(id), PDF);
    await expect(pdfHeading(page)).toBeInViewport();
    // The pane behind hides once the PDF has slid in; a swipe starts then.
    await expect(behind).toBeHidden();
    await swipeBack(page);
    await expect(pdfHeading(page)).toHaveCount(0);
    await expect(behind).toBeInViewport();
  });
}

test('a reload after iOS killed the app opening a PDF starts without it', async ({
  page,
}) => {
  await page.goto(`/?killed&${OPENED_PDF}#${STACK}`);

  await expect(page.getByRole('heading', { name: 'Channel' })).toBeInViewport();
  await expect(pdfHeading(page)).toHaveCount(0);
  // Back goes on from the pane that was behind the PDF.
  await page.getByRole('button', { name: 'Back' }).tap();
  await expect(page.getByText('List view')).toBeInViewport();
});

test('a reload after a kill in the background keeps the PDF open', async ({
  page,
}) => {
  await page.goto(`/?killed=background&${OPENED_PDF}#${STACK}`);

  await expect(pdfHeading(page)).toBeInViewport();
  await page.getByRole('button', { name: 'Back' }).tap();
  await expect(page.getByRole('heading', { name: 'Channel' })).toBeInViewport();
});

test('a reload after a kill keeps a pane the person had gone back to', async ({
  page,
}) => {
  // The PDF was opened, then closed with Back, before the kill.
  await page.goto(`/?killed&${OPENED_PDF}#/home/~/channel/${CHANNEL}`);

  await expect(page.getByRole('heading', { name: 'Channel' })).toBeInViewport();
  await page.getByRole('button', { name: 'Back' }).tap();
  await expect(page.getByText('List view')).toBeInViewport();
});
