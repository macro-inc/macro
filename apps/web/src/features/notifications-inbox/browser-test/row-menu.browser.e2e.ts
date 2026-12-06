import { type CDPSession, expect, type Page, test } from '@playwright/test';
import { stayLocal } from './stay-local';

const PAGE =
  '/src/features/notifications-inbox/browser-test/notifications-view.html';

const STACK_ID = 'dm-stack';
const ROW_ID = 'dm-leo';
const DESKTOP_CHOICES = [
  /^Mark Done/,
  /^Mark Read/,
  /^Open in new split/,
  /^Open in new tab/,
  /^Copy Link/,
];

declare global {
  interface Window {
    __reactFromOutsider: () => void;
  }
}

async function openInbox(page: Page, query = '', firstRow = STACK_ID) {
  await stayLocal(page);
  await page.goto(`${PAGE}${query}`);
  // The first load pre-bundles the app's dependencies.
  await expect(page.locator(`#${firstRow}`)).toBeVisible({ timeout: 180_000 });
}

const choices = (page: Page) => page.getByRole('menu').getByRole('menuitem');

const choose = (page: Page, name: string) =>
  page
    .getByRole('menu')
    .getByRole('menuitem', { name: new RegExp(`^${name}`) });

const recorded = <T>(page: Page, key: string) =>
  page.evaluate((name) => (window as never)[name] as T, key);

test.describe('desktop', () => {
  test.use({ viewport: { width: 1100, height: 700 } });

  test('a right-click lists the row’s choices, and Escape gives the list the keyboard on that row', async ({
    page,
  }) => {
    await openInbox(page);
    await page.locator(`#${ROW_ID}`).click({ button: 'right' });
    await expect(choices(page)).toHaveText(DESKTOP_CHOICES);

    await page.keyboard.press('Escape');
    await expect(page.getByRole('menu')).toHaveCount(0);
    const list = page.getByRole('grid', { name: 'Notifications' });
    await expect(list).toBeFocused();
    await expect(list).toHaveAttribute('aria-activedescendant', ROW_ID);

    await page.keyboard.press('e');
    await expect(page.locator(`#${ROW_ID}`)).toHaveCount(0);
  });

  test('a stacked notification’s menu marks done and copies only that notification', async ({
    page,
  }) => {
    await openInbox(page);
    const stack = page.locator(`#${STACK_ID}`);
    await stack.getByRole('button', { name: /2 notifications/ }).click();
    const second = page.locator('[data-stack-item]').nth(1);

    await second.click({ button: 'right' });
    await expect(choices(page)).toHaveText(DESKTOP_CHOICES);
    await choose(page, 'Copy Link').click();
    await expect(page.getByRole('menu')).toHaveCount(0);
    expect(await recorded<string[]>(page, '__inboxCopied')).toEqual([
      `${STACK_ID}-2`,
    ]);

    await second.click({ button: 'right' });
    await choose(page, 'Mark Done').click();
    await expect
      .poll(() =>
        recorded<{ id: string }[]>(page, '__inboxDone').then((done) =>
          done.map(({ id }) => id)
        )
      )
      .toEqual([`${STACK_ID}-2`]);
    await expect(stack).toBeVisible();

    // The row itself copies its newest notification's link.
    await stack.click({ button: 'right' });
    await choose(page, 'Copy Link').click();
    expect(await recorded<string[]>(page, '__inboxCopied')).toEqual([
      `${STACK_ID}-2`,
      `${STACK_ID}-1`,
    ]);
  });

  test('the menu opens the row beside the list, and reads it', async ({
    page,
  }) => {
    await openInbox(page);
    const row = page.locator(`#${ROW_ID}`);

    await row.click({ button: 'right' });
    await choose(page, 'Open in new split').click();
    await row.click({ button: 'right' });
    await choose(page, 'Open in new tab').click();
    expect(await recorded<unknown[]>(page, '__inboxMenuOpened')).toEqual([
      { id: ROW_ID, newSplit: true, newTab: false },
      { id: ROW_ID, newSplit: false, newTab: true },
    ]);

    await page.locator('#dm-ana').click({ button: 'right' });
    await choose(page, 'Mark Read').click();
    expect(await recorded<string[]>(page, '__inboxSeen')).toContain('dm-ana');
  });

  test('Condensed rows have the same menu', async ({ page }) => {
    await openInbox(page);
    await page.getByRole('button', { name: 'Display options' }).click();
    await page.getByRole('menuitemcheckbox', { name: 'Condensed' }).click();
    await page.keyboard.press('Escape');

    await page.locator(`#${ROW_ID}`).click({ button: 'right' });
    await expect(choices(page)).toHaveText(DESKTOP_CHOICES);
    await choose(page, 'Mark Done').click();
    await expect(page.locator(`#${ROW_ID}`)).toHaveCount(0);
  });
});

const touch = (
  cdp: CDPSession,
  type: 'touchStart' | 'touchEnd',
  point?: { x: number; y: number }
) =>
  cdp.send('Input.dispatchTouchEvent', {
    type,
    touchPoints: point ? [point] : [],
  });

test.describe('phone', () => {
  test.use({
    viewport: { width: 390, height: 844 },
    hasTouch: true,
    isMobile: true,
  });

  test('a long press opens the row’s choices in a drawer, without opening beside the list', async ({
    page,
  }) => {
    await openInbox(page);
    const box = await page.locator(`#${ROW_ID}`).boundingBox();
    if (!box) throw new Error('row is not rendered');
    const cdp = await page.context().newCDPSession(page);
    const drawer = page.locator('[data-corvu-drawer-content]');

    await touch(cdp, 'touchStart', {
      x: box.x + box.width / 2,
      y: box.y + box.height / 2,
    });
    await expect(drawer).toBeVisible();
    await touch(cdp, 'touchEnd');

    await expect(drawer.getByRole('button')).toHaveText([
      /Mark Done/,
      /Mark Read/,
      /Copy Link/,
    ]);
    expect(await recorded<string[]>(page, '__inboxOpened')).toEqual([]);

    await drawer.getByRole('button', { name: /Mark Done/ }).click();
    await expect(page.locator(`#${ROW_ID}`)).toHaveCount(0);
  });

  test('the drawer keeps its choices in place while its row updates', async ({
    page,
  }) => {
    await openInbox(page, '?reaction', 'reactions');
    const row = page.locator('#reactions');
    const box = await row.boundingBox();
    if (!box) throw new Error('row is not rendered');
    const cdp = await page.context().newCDPSession(page);
    const drawer = page.locator('[data-corvu-drawer-content]');

    await touch(cdp, 'touchStart', {
      x: box.x + box.width / 2,
      y: box.y + box.height / 2,
    });
    await expect(drawer).toBeVisible();
    await touch(cdp, 'touchEnd');
    const markDone = drawer.getByRole('button', { name: /Mark Done/ });
    await markDone.evaluate((button) => {
      button.dataset.before = '';
    });

    await page.evaluate(() => window.__reactFromOutsider());
    await expect(row).toContainText('The fix ships tomorrow');

    await expect(markDone).toHaveAttribute('data-before', '');
    await markDone.click();
    await expect(row).toHaveCount(0);
  });
});
