import { deflateSync } from 'node:zlib';
import { expect, type Page, type Route, test } from '@playwright/test';

// The dev server's first load of the app's modules is slow.
test.setTimeout(90_000);

// An agent attaches the images it makes as documents. The channel list
// measures a message's row as it mounts, so nothing those images do once
// they arrive may change the row's height.

function crc32(bytes: Buffer): number {
  let crc = 0xffffffff;
  for (const byte of bytes) {
    crc ^= byte;
    for (let bit = 0; bit < 8; bit++) {
      crc = crc & 1 ? (crc >>> 1) ^ 0xedb88320 : crc >>> 1;
    }
  }
  return (crc ^ 0xffffffff) >>> 0;
}

function chunk(type: string, data: Buffer): Buffer {
  const body = Buffer.concat([Buffer.from(type, 'ascii'), data]);
  const length = Buffer.alloc(4);
  length.writeUInt32BE(data.length);
  const sum = Buffer.alloc(4);
  sum.writeUInt32BE(crc32(body));
  return Buffer.concat([length, body, sum]);
}

/** A plain grey PNG of this size. */
function png(width: number, height: number): Buffer {
  const header = Buffer.alloc(13);
  header.writeUInt32BE(width, 0);
  header.writeUInt32BE(height, 4);
  header.set([8, 0, 0, 0, 0], 8);
  const row = Buffer.concat([Buffer.from([0]), Buffer.alloc(width, 160)]);
  return Buffer.concat([
    Buffer.from([0x89, 0x50, 0x4e, 0x47, 0x0d, 0x0a, 0x1a, 0x0a]),
    chunk('IHDR', header),
    chunk('IDAT', deflateSync(Buffer.concat(Array(height).fill(row)))),
    chunk('IEND', Buffer.alloc(0)),
  ]);
}

// An SVG with a viewBox and no width or height, as design tools export it.
const SVG =
  '<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 64 64"><rect x="8" y="8" width="48" height="48" rx="12" fill="#888"/></svg>';

function file(id: string): { body: Buffer; contentType: string } {
  if (id.endsWith('.svg')) {
    return { body: Buffer.from(SVG), contentType: 'image/svg+xml' };
  }
  const [width, height] = (
    id.match(/(\d+)x(\d+)/)?.slice(1) ?? ['256', '256']
  ).map(Number);
  return { body: png(width, height), contentType: 'image/png' };
}

/** Holds every signed image request until the test lets it through. */
async function holdImages(page: Page): Promise<() => Promise<void>> {
  const held: Route[] = [];
  await page.route('**/signed/**', (route) => {
    held.push(route);
  });
  return async () => {
    const route = held.shift();
    if (!route) throw new Error('No image request is waiting');
    const id = decodeURIComponent(
      new URL(route.request().url()).pathname.split('/').pop() ?? ''
    );
    const { body, contentType } = file(id);
    await route.fulfill({ body, contentType });
  };
}

/**
 * Opens the message; its images stay held, so the page never finishes
 * loading. `holdUrls` also holds their signed URLs until `releaseUrls`.
 */
async function openMessage(page: Page, holdUrls = false): Promise<void> {
  const hold = holdUrls ? '&holdUrls' : '';
  await page.goto(`/document-images.html?docs=${POST.join(',')}${hold}`, {
    waitUntil: 'domcontentloaded',
  });
}

async function attachmentsHeight(page: Page): Promise<number> {
  const box = await page.locator('[data-message-attachments]').boundingBox();
  if (!box) throw new Error('The attachments are not rendered');
  return box.height;
}

const images = (page: Page) =>
  page.getByRole('button', { name: 'Open image viewer' });

// The post this came from: the SVG, then each PNG size on a dark tile and in
// white, and one wide and one tall image besides.
const POST = [
  'mark.svg',
  ...[256, 512, 1024, 2048].flatMap((side) => [
    `mark-${side}x${side}-dark.png`,
    `mark-${side}x${side}-white.png`,
  ]),
  'banner-1600x400.png',
  'poster-400x1200.png',
];

for (const width of [1300, 390]) {
  test(`image documents keep the message's height as they load (${width}px)`, async ({
    page,
  }) => {
    await page.setViewportSize({ width, height: 900 });
    const release = await holdImages(page);
    await openMessage(page, true);
    // Before storage has signed their URLs, each image already holds its tile.
    await expect(page.locator('[data-media-placeholder]')).toHaveCount(
      POST.length
    );
    const before = await attachmentsHeight(page);
    await page.evaluate(() =>
      (window as { releaseUrls?: () => void }).releaseUrls?.()
    );
    await expect(images(page)).toHaveCount(POST.length);
    expect(await attachmentsHeight(page), 'once the URLs arrive').toBe(before);

    for (let loaded = 1; loaded <= POST.length; loaded++) {
      await release();
      await expect
        .poll(() =>
          page
            .locator('[data-message-attachments] img[alt="preview"]')
            .evaluateAll(
              (all) =>
                all.filter(
                  (image) => (image as HTMLImageElement).naturalWidth > 0
                ).length
            )
        )
        .toBe(loaded);
      expect(await attachmentsHeight(page), `after ${loaded} loaded`).toBe(
        before
      );
    }
  });
}

// Several images share one gallery of tiles, as images a person uploads do,
// rather than each taking a full-size row of its own.
test('several image documents share one gallery', async ({ page }) => {
  const release = await holdImages(page);
  await openMessage(page);
  await expect(images(page)).toHaveCount(POST.length);
  for (const _ of POST) await release();

  const boxes = await images(page).evaluateAll((all) =>
    all.map((tile) => tile.getBoundingClientRect().toJSON())
  );
  for (const box of boxes) {
    expect(box.width).toBeLessThanOrEqual(200);
    expect(box.height).toBeLessThanOrEqual(200);
  }
  // Tiles sit side by side where two fit (a phone has room for one, as it
  // does for uploaded images), not one under another.
  const width = await page
    .locator('[data-message-attachments]')
    .evaluate((block) => block.getBoundingClientRect().width);
  const perRow = Math.max(1, Math.floor((width + 8) / (200 + 8)));
  expect(new Set(boxes.map((box) => box.top)).size).toBe(
    Math.ceil(POST.length / perRow)
  );
});
