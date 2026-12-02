import { expect, type Page, type Route, test } from '@playwright/test';
import { file } from './fixture-files';

// The dev server's first load of the app's modules is slow.
test.setTimeout(90_000);

// The channel list measures a message's row as it mounts. Media that loads
// later must already hold its final box then: an image or video stored
// without a size, a video's metadata, a mentioned image's preview, its
// signed URL and its bytes may each arrive after, and none may change the
// height of what holds it.

/** Holds every file the page asks for until the test releases it. */
async function holdFiles(page: Page) {
  const released = new Set<string>();
  const held: { route: Route; name: string }[] = [];
  const serve = async (route: Route, name: string) => {
    const { body, contentType } = file(name);
    await route.fulfill({ body, contentType });
  };
  const handle = async (route: Route) => {
    const name = decodeURIComponent(
      new URL(route.request().url()).pathname.split('/').pop() ?? ''
    );
    if (released.has(name)) return serve(route, name);
    held.push({ route, name });
  };
  await page.route('**/held/**', handle);
  await page.route('**/signed/**', handle);
  return {
    /** Lets every request for `name` through, now and from then on. */
    async release(name: string) {
      released.add(name);
      for (const waiting of held.filter((each) => each.name === name)) {
        held.splice(held.indexOf(waiting), 1);
        await serve(waiting.route, name);
      }
    },
  };
}

async function height(page: Page, section: string): Promise<number> {
  const box = await page.locator(`[data-section="${section}"]`).boundingBox();
  if (!box) throw new Error(`${section} is not rendered`);
  return box.height;
}

/** How far the section's widest box reaches past its right edge, in px. */
const overflow = (page: Page, section: string) =>
  page.locator(`[data-section="${section}"]`).evaluate((root) => {
    const edge = root.getBoundingClientRect().right;
    let right = edge;
    for (const each of root.querySelectorAll('*')) {
      right = Math.max(right, each.getBoundingClientRect().right);
    }
    return right - edge;
  });

const loadedImages = (page: Page, section: string) =>
  page
    .locator(`[data-section="${section}"] img`)
    .evaluateAll(
      (all) =>
        all.filter((image) => (image as HTMLImageElement).naturalWidth > 0)
          .length
    );

const videosWithMetadata = (page: Page, section: string) =>
  page
    .locator(`[data-section="${section}"] video`)
    .evaluateAll(
      (all) =>
        all.filter((video) => (video as HTMLVideoElement).readyState >= 1)
          .length
    );

async function open(page: Page, query = ''): Promise<void> {
  await page.goto(`/media-boxes.html${query}`, {
    waitUntil: 'domcontentloaded',
  });
  await expect(page.locator('[data-section]')).toHaveCount(5);
}

for (const width of [1300, 390]) {
  test.describe(`at ${width}px`, () => {
    test.beforeEach(async ({ page }) => {
      await page.setViewportSize({ width, height: 900 });
    });

    test('images without a size keep their height as they load', async ({
      page,
    }) => {
      const files = await holdFiles(page);
      await open(page);
      for (const section of ['unsized-image', 'unsized-gallery']) {
        await expect(
          page.locator(`[data-section="${section}"] img`).first()
        ).toBeAttached();
      }
      const single = await height(page, 'unsized-image');
      const gallery = await height(page, 'unsized-gallery');

      await files.release('banner-1600x400.png');
      await files.release('poster-400x1200.png');
      await files.release('square-300x300.png');
      await expect.poll(() => loadedImages(page, 'unsized-image')).toBe(1);
      await expect.poll(() => loadedImages(page, 'unsized-gallery')).toBe(2);

      expect(await height(page, 'unsized-image')).toBe(single);
      expect(await height(page, 'unsized-gallery')).toBe(gallery);
      expect(await overflow(page, 'unsized-image')).toBe(0);
      expect(await overflow(page, 'unsized-gallery')).toBe(0);
    });

    test('videos keep their height when their metadata loads', async ({
      page,
    }) => {
      const files = await holdFiles(page);
      await open(page);
      for (const section of ['unsized-video', 'sized-video']) {
        await expect(
          page.locator(`[data-section="${section}"] video`)
        ).toBeAttached();
      }
      const unsized = await height(page, 'unsized-video');
      const sized = await height(page, 'sized-video');

      await files.release('clip-640x360.webm');
      await expect
        .poll(() => videosWithMetadata(page, 'unsized-video'))
        .toBe(1);
      await expect.poll(() => videosWithMetadata(page, 'sized-video')).toBe(1);

      expect(await height(page, 'unsized-video')).toBe(unsized);
      expect(await height(page, 'sized-video')).toBe(sized);
      expect(await overflow(page, 'unsized-video')).toBe(0);
      expect(await overflow(page, 'sized-video')).toBe(0);
      // A video stored with its size takes that shape; 640x360 is 16:9.
      const frame = await page
        .locator('[data-section="sized-video"] video')
        .boundingBox();
      expect(frame && Math.round((frame.width / frame.height) * 9)).toBe(16);
    });

    test('a mentioned image keeps its card from the first frame to its image', async ({
      page,
    }) => {
      const files = await holdFiles(page);
      await open(page, '?holdPreviews&holdUrls');
      // Before its preview says what it is, the mention names an image, so
      // its card is already there.
      await expect
        .poll(() => height(page, 'mentioned-image'), { timeout: 30_000 })
        .toBeGreaterThan(0);
      const before = await height(page, 'mentioned-image');

      await page.evaluate(() =>
        (window as { releasePreviews?: () => void }).releasePreviews?.()
      );
      expect(await height(page, 'mentioned-image'), 'preview').toBe(before);

      await page.evaluate(() =>
        (window as { releaseUrls?: () => void }).releaseUrls?.()
      );
      await expect(
        page.locator('[data-section="mentioned-image"] img')
      ).toBeAttached();
      expect(await height(page, 'mentioned-image'), 'signed URL').toBe(before);

      await files.release('photo-1200x800.png');
      await expect.poll(() => loadedImages(page, 'mentioned-image')).toBe(1);
      expect(await height(page, 'mentioned-image'), 'image').toBe(before);
      expect(await overflow(page, 'mentioned-image')).toBe(0);
    });
  });
}
