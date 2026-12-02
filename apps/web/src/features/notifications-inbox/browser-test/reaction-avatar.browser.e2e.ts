import { copyFile, mkdir } from 'node:fs/promises';
import { join } from 'node:path';
import { expect, type Page, test } from '@playwright/test';
import { stayLocal } from './stay-local';

declare global {
  interface Window {
    __reactFromOutsider: () => void;
  }
}

const PAGE =
  '/src/features/notifications-inbox/browser-test/notifications-view.html?reaction';

const SIZES = [
  { name: 'desktop', width: 1100, height: 600, touch: false },
  { name: 'phone', width: 390, height: 700, touch: true },
];

/** A picture for each person, in a color of their own. */
const PICTURES: Record<string, string> = {
  'macro|noor@example.test': '#2f855a',
  'macro|quinn@example.test': '#c05621',
};

const pictureOf = (id: string) => {
  const color = PICTURES[id] ?? '#718096';
  const letter = id.charAt(6).toUpperCase();
  const svg = `<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 40 40"><rect width="40" height="40" fill="${color}"/><text x="20" y="27" font-size="20" font-family="sans-serif" fill="white" text-anchor="middle">${letter}</text></svg>`;
  return `data:image/svg+xml,${encodeURIComponent(svg)}`;
};

/** Answer the profile picture lookups the avatars make, with no network. */
async function servePictures(page: Page) {
  await page.route('**/user/profile_pictures', async (route) => {
    const { user_id_list: ids } = route.request().postDataJSON() as {
      user_id_list: string[];
    };
    await route.fulfill({
      status: 200,
      contentType: 'application/json',
      body: JSON.stringify({
        pictures: ids.map((id) => ({ id, url: pictureOf(id) })),
      }),
    });
  });
}

/** Saves a screenshot for the proof page when `REACTION_AVATAR_SCREENSHOT_DIR` is set. */
async function snap(page: Page, name: string) {
  const path = test.info().outputPath(`${name}.png`);
  await page.locator('#reactions').screenshot({ path });
  const dir = process.env.REACTION_AVATAR_SCREENSHOT_DIR;
  if (!dir) return;
  await mkdir(dir, { recursive: true });
  await copyFile(path, join(dir, `${name}.png`));
}

for (const size of SIZES) {
  test.describe(size.name, () => {
    test.use({
      viewport: { width: size.width, height: size.height },
      hasTouch: size.touch,
      isMobile: size.touch,
    });

    test("a reaction row's avatar follows its newest reactor", async ({
      page,
    }) => {
      await stayLocal(page);
      await servePictures(page);
      await page.goto(PAGE);
      const row = page.locator('#reactions');
      // The first load pre-bundles the app's dependencies.
      await expect(row).toBeVisible({ timeout: 180_000 });
      const avatar = row.locator('img').first();
      await expect(row).toContainText('Noor');
      await expect(avatar).toHaveAttribute(
        'src',
        pictureOf('macro|noor@example.test')
      );
      await snap(page, `${size.name}-teammate`);

      // Someone who isn't the teammate reacts while the row is on screen.
      await page.evaluate(() => window.__reactFromOutsider());
      await expect(row).toContainText('Quinn');
      await expect(row).toContainText('Reacted ❤️ to');
      // Give a stale avatar the time to show before the screenshot.
      await page.waitForTimeout(300);
      await snap(page, `${size.name}-outsider`);

      await expect(avatar).toHaveAttribute(
        'src',
        pictureOf('macro|quinn@example.test')
      );
    });
  });
}
