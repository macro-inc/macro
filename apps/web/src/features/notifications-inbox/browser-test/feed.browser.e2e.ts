import { mkdirSync } from 'node:fs';
import { join } from 'node:path';
import { expect, type Page, test } from '@playwright/test';
import { stayLocal } from './stay-local';

const PAGE =
  '/src/features/notifications-inbox/browser-test/notifications-view.html';

// Set to keep the screenshots the tests take, for a look at the layout.
const SCREENSHOT_DIR = process.env.NOTIFICATIONS_FEED_SCREENSHOT_DIR;

async function openInbox(page: Page, search = '') {
  await stayLocal(page);
  await page.goto(`${PAGE}${search}`);
  // The first load pre-bundles the app's dependencies.
  await expect(page.locator('#dm-stack')).toBeVisible({ timeout: 180_000 });
}

async function screenshot(page: Page, name: string) {
  if (!SCREENSHOT_DIR) return;
  mkdirSync(SCREENSHOT_DIR, { recursive: true });
  await page.screenshot({ path: join(SCREENSHOT_DIR, `${name}.png`) });
}

const feed = (page: Page) => page.locator('[data-notifications-feed]');
const card = (page: Page, rowId: string) =>
  page.locator(`[data-feed-card="${rowId}"]`);
const mountedCards = (page: Page) =>
  page
    .locator('[data-feed-card]')
    .evaluateAll((cards) =>
      cards.map((element) => element.getAttribute('data-feed-card'))
    );
const seen = (page: Page) => page.evaluate(() => window.__inboxSeen);

test.describe('desktop', () => {
  test.use({ viewport: { width: 1440, height: 900 } });

  test('with the rollout off, the list keeps its single preview pane', async ({
    page,
  }) => {
    await openInbox(page);

    await expect(page.getByText('No notification selected')).toBeVisible();
    await expect(feed(page)).toHaveCount(0);
  });

  test('shows a card per row beside the list, mounting only the ones near view', async ({
    page,
  }) => {
    await openInbox(page, '?feed');

    await expect(feed(page)).toBeVisible();
    await expect(page.getByText('No notification selected')).toHaveCount(0);
    // The list's order: the stack, then one row per person.
    await expect
      .poll(async () => (await mountedCards(page)).slice(0, 3))
      .toEqual(['dm-stack', 'dm-ana', 'dm-leo']);
    // A stack is one card with both of its messages, oldest first.
    await expect(
      card(page, 'dm-stack').locator('[data-feed-message]')
    ).toHaveText([/Second of two/, /First of two/]);
    await expect(card(page, 'dm-stack')).toContainText(
      'Message · 2 notifications'
    );

    // Twelve rows are listed; the cards far below aren't mounted, so neither
    // are their reply boxes.
    const mounted = await mountedCards(page);
    expect(mounted.length).toBeLessThan(12);
    expect(mounted).not.toContain('access-request');
    await expect(page.locator('[data-feed-reply]')).toHaveCount(mounted.length);

    // Mounting a card reads nothing.
    expect(await seen(page)).toEqual([]);
    await screenshot(page, 'feed-desktop');
  });

  test('choosing a row brings its card into view, shows it and takes the keyboard to its reply', async ({
    page,
  }) => {
    await openInbox(page, '?feed');
    await expect(card(page, 'dm-vic')).toHaveCount(0);

    await page.locator('#dm-vic').click();

    const shown = card(page, 'dm-vic');
    await expect(shown).toBeInViewport({ ratio: 1 });
    await expect(shown).toHaveAttribute('aria-current', 'true');
    await expect(shown.locator('[contenteditable="true"]')).toBeFocused();
    // Showing a row marks it seen, as previewing it does.
    expect(await seen(page)).toEqual(['dm-vic']);

    await page.keyboard.type('On my way');
    await expect(shown.locator('[contenteditable="true"]')).toHaveText(
      'On my way'
    );
    await screenshot(page, 'feed-reply');

    // Esc hands the keyboard back to the list, whose keys go on from the row.
    await page.keyboard.press('Escape');
    await page.keyboard.press('ArrowUp');
    await expect(page.locator('#dm-uma')).toHaveAttribute(
      'aria-selected',
      'true'
    );
    await expect(card(page, 'dm-uma')).toHaveAttribute('aria-current', 'true');
  });

  test('a card’s X marks its row done, and the card leaves with the row', async ({
    page,
  }) => {
    await openInbox(page, '?feed');

    await card(page, 'dm-ana')
      .getByRole('button', { name: 'Mark done' })
      .first()
      .click();

    await expect(card(page, 'dm-ana')).toHaveCount(0);
    await expect(page.locator('#dm-ana')).toHaveCount(0);
    expect(
      await page.evaluate(() => window.__inboxDone.map((done) => done.id))
    ).toEqual(['dm-ana']);
    await expect
      .poll(async () => (await mountedCards(page)).slice(0, 2))
      .toEqual(['dm-stack', 'dm-leo']);
  });

  test('pressing a card chooses its row, and e then marks that row done', async ({
    page,
  }) => {
    await openInbox(page, '?feed');
    // The pointer last rested on another row of the list.
    await page.locator('#dm-ana').hover();

    await card(page, 'dm-leo').locator('[data-feed-message]').click();
    await expect(card(page, 'dm-leo')).toHaveAttribute('aria-current', 'true');
    expect(await seen(page)).toEqual(['dm-leo']);

    await page.keyboard.press('e');
    await expect(card(page, 'dm-leo')).toHaveCount(0);
    expect(
      await page.evaluate(() => window.__inboxDone.map((done) => done.id))
    ).toEqual(['dm-leo']);
  });

  test('other kinds of row show what they say, with their own answers', async ({
    page,
  }) => {
    await openInbox(page, '?feed');
    await feed(page).evaluate((element) => {
      element.scrollTop = element.scrollHeight;
    });

    const request = card(page, 'access-request');
    await expect(request).toBeVisible();
    await expect(
      request.getByRole('button', { name: 'Approve' })
    ).toBeVisible();
    await expect(request.getByRole('button', { name: 'Deny' })).toBeVisible();
    // Nothing to reply to.
    await expect(request.locator('[data-feed-reply]')).toHaveCount(0);

    // A thread's replies are answered in the thread.
    await expect(
      card(page, 'thread-support').getByText('Reply in thread')
    ).toBeVisible();
    await screenshot(page, 'feed-kinds');
  });

  test('a project’s comment opens the project inside its card', async ({
    page,
  }) => {
    await openInbox(page, '?feed&project');

    await page.locator('#project-comment').click();

    const project = card(page, 'project-comment');
    await expect(project).toHaveAttribute('aria-current', 'true');
    await expect(project.locator('[data-feed-embed]')).toBeVisible();
    // Only the shown row's card embeds its preview.
    await expect(page.locator('[data-feed-embed]')).toHaveCount(1);
    expect(await seen(page)).toEqual(['project-comment']);
    await screenshot(page, 'feed-embed');
  });
});

test.describe('narrow split', () => {
  test.use({ viewport: { width: 700, height: 800 } });

  test('keeps the list alone, with the rollout on', async ({ page }) => {
    await openInbox(page, '?feed');

    await expect(page.locator('#dm-stack')).toBeVisible();
    await expect(feed(page)).toHaveCount(0);
  });
});

test.describe('phone', () => {
  test.use({
    viewport: { width: 390, height: 844 },
    hasTouch: true,
    isMobile: true,
  });

  test('has no feed', async ({ page }) => {
    await openInbox(page, '?feed');

    await expect(feed(page)).toHaveCount(0);
  });
});
