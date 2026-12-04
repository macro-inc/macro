import { expect, type Page, test } from '@playwright/test';
import { stayLocal } from './stay-local';

/**
 * On wide touch (an unfolded foldable, a tablet) a row shows beside the list,
 * as on desktop; a phone opens it in place.
 */

const PAGE =
  '/src/features/notifications-inbox/browser-test/notifications-view.html?links';
const ROW_ID = 'dm-links';

async function openInbox(page: Page) {
  await stayLocal(page);
  await page.goto(PAGE);
  // The first load pre-bundles the app's dependencies.
  const row = page.locator(`#${ROW_ID}`);
  await row.scrollIntoViewIfNeeded({ timeout: 180_000 });
  await expect(row).toBeVisible();
  return row;
}

test.describe('wide touch', () => {
  test.use({
    viewport: { width: 1000, height: 800 },
    hasTouch: true,
    isMobile: true,
  });

  test('a tapped row shows beside the list, which can then be hidden', async ({
    page,
  }) => {
    test.setTimeout(240_000);
    const row = await openInbox(page);
    const list = page.locator('[data-view-shell-aside]');
    await expect(list.locator('[data-view-shell-pane-title]')).toHaveText(
      'Notifications'
    );
    // Nothing is shown yet, so the list holds the only next step.
    await expect(
      page.getByRole('button', { name: 'Hide side pane' })
    ).toHaveCount(0);

    await row.tap({ position: { x: 24, y: 24 } });
    await expect
      .poll(() => page.evaluate(() => window.__inboxShown.at(-1)?.row))
      .toBe(ROW_ID);
    expect(await page.evaluate(() => window.__inboxOpened)).toEqual([]);
    await expect(page.locator('[data-preview-stand-in]')).toBeVisible();

    await page.getByRole('button', { name: 'Hide side pane' }).tap();
    await expect(list.getByRole('grid')).toBeHidden();
    await expect(
      page.getByRole('button', { name: 'Show side pane' })
    ).toBeVisible();
  });
});
