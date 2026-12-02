import { mkdirSync } from 'node:fs';
import { join } from 'node:path';
import { expect, type Page, test } from '@playwright/test';
import { stayLocal } from './stay-local';

const PAGE =
  '/src/features/notifications-inbox/browser-test/notifications-view.html';

// Set to keep the screenshots the tests take, for a look at the layout.
const SCREENSHOT_DIR = process.env.NOTIFICATIONS_FEED_SCREENSHOT_DIR;

/** Open the inbox as a list of rows: the rollout off, or a touch device. */
async function openInbox(page: Page, search = '') {
  await stayLocal(page);
  await page.goto(`${PAGE}${search}`);
  // The first load pre-bundles the app's dependencies.
  await expect(page.locator('#dm-stack')).toBeVisible({ timeout: 180_000 });
}

/** Open the inbox as the feed, which lists no rows beside its cards. */
async function openFeed(page: Page, search = '') {
  await stayLocal(page);
  await page.goto(`${PAGE}?feed${search}`);
  await expect(card(page, 'dm-stack')).toBeVisible({ timeout: 180_000 });
}

async function screenshot(page: Page, name: string) {
  if (!SCREENSHOT_DIR) return;
  mkdirSync(SCREENSHOT_DIR, { recursive: true });
  await page.screenshot({ path: join(SCREENSHOT_DIR, `${name}.png`) });
}

const feed = (page: Page) => page.locator('[data-notifications-feed]');
const rows = (page: Page) => page.locator('[data-notification-row]');
function card(page: Page, rowId: string) {
  return page.locator(`[data-feed-card="${rowId}"]`);
}
/** The card the list's keys are on. */
const focusedCard = (page: Page) =>
  page
    .locator('[data-feed-focused]')
    .evaluateAll((cards) =>
      cards.map((element) => element.getAttribute('data-feed-card'))
    );
const mountedCards = (page: Page) =>
  page
    .locator('[data-feed-card]')
    .evaluateAll((cards) =>
      cards.map((element) => element.getAttribute('data-feed-card'))
    );
const seen = (page: Page) => page.evaluate(() => window.__inboxSeen);

test.describe('desktop', () => {
  // Wider than the feed's column, so its margins show.
  test.use({ viewport: { width: 1600, height: 900 } });

  test('with the rollout off, the list keeps its single preview pane', async ({
    page,
  }) => {
    await openInbox(page);

    await expect(page.getByText('No notification selected')).toBeVisible();
    await expect(feed(page)).toHaveCount(0);
  });

  test('shows one centered column of cards with no list beside it, mounting only the ones near view', async ({
    page,
  }) => {
    await openFeed(page);

    await expect(feed(page)).toBeVisible();
    await expect(rows(page)).toHaveCount(0);
    await expect(page.getByText('No notification selected')).toHaveCount(0);
    // The inbox's controls head the feed.
    await expect(
      page.getByRole('radiogroup', { name: 'Status' }).getByRole('radio')
    ).toHaveCount(2);
    await expect(
      page.getByRole('button', { name: 'Filter notifications' })
    ).toBeVisible();
    // The inbox's order: the stack, then one row per person.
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

    // The column sits in the middle of the view.
    const box = await card(page, 'dm-stack').boundingBox();
    const width = page.viewportSize()?.width ?? 0;
    if (!box) throw new Error('The first card has no box');
    expect(Math.abs(box.x + box.width / 2 - width / 2)).toBeLessThan(2);
    // 76.8rem at most, less its gutters.
    expect(box.width).toBeLessThanOrEqual(1229 - 48);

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

  test('the arrows move through the cards, and Enter shows one with the keyboard in its reply', async ({
    page,
  }) => {
    await openFeed(page);
    await expect(card(page, 'dm-vic')).toHaveCount(0);

    await feed(page).focus();
    await page.keyboard.press('ArrowDown');
    await expect.poll(() => focusedCard(page)).toEqual(['dm-stack']);
    for (let press = 0; press < 8; press += 1) {
      await page.keyboard.press('ArrowDown');
    }

    // Moving reads nothing; the card the keys reached is brought into view.
    const reached = card(page, 'dm-vic');
    await expect.poll(() => focusedCard(page)).toEqual(['dm-vic']);
    await expect(reached).toBeInViewport({ ratio: 1 });
    expect(await seen(page)).toEqual([]);

    await page.keyboard.press('Enter');
    await expect(reached).toHaveAttribute('aria-current', 'true');
    await expect(reached.locator('[contenteditable="true"]')).toBeFocused();
    // Showing a row marks it seen, as previewing it does.
    expect(await seen(page)).toEqual(['dm-vic']);

    await page.keyboard.type('On my way');
    await expect(reached.locator('[contenteditable="true"]')).toHaveText(
      'On my way'
    );
    await screenshot(page, 'feed-reply');

    // Esc hands the keyboard back to the feed, whose keys go on from the card.
    await page.keyboard.press('Escape');
    await expect(feed(page)).toBeFocused();
    await page.keyboard.press('ArrowUp');
    await expect.poll(() => focusedCard(page)).toEqual(['dm-uma']);
    await expect(card(page, 'dm-uma')).toHaveAttribute('aria-current', 'true');

    // The header's tabs take their number keys from the feed.
    await page.keyboard.press('2');
    await expect(page.getByRole('radio', { name: 'Unread' })).toBeChecked();
  });

  test('a card’s X marks its row done, and the card leaves with the row', async ({
    page,
  }) => {
    await openFeed(page);

    await card(page, 'dm-ana')
      .getByRole('button', { name: 'Mark done' })
      .first()
      .click();

    await expect(card(page, 'dm-ana')).toHaveCount(0);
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
    await openFeed(page);
    // The keys were last on another card.
    await feed(page).focus();
    await page.keyboard.press('ArrowDown');
    await expect.poll(() => focusedCard(page)).toEqual(['dm-stack']);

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
    await openFeed(page);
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
    await openFeed(page, '&project');
    await feed(page).evaluate((element) => {
      element.scrollTop = element.scrollHeight;
    });

    const project = card(page, 'project-comment');
    await project.locator('[data-feed-message]').first().click();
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

  test('is the same feed, as wide as the split', async ({ page }) => {
    await openFeed(page);

    await expect(rows(page)).toHaveCount(0);
    const box = await card(page, 'dm-stack').boundingBox();
    if (!box) throw new Error('The first card has no box');
    expect(box.x).toBeGreaterThanOrEqual(0);
    expect(box.x + box.width).toBeLessThanOrEqual(700);
    await screenshot(page, 'feed-narrow');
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
