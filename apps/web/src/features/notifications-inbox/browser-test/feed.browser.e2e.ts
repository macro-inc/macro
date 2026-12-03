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
/** What mounted cards still show placeholders for: a thread, a document. */
const loadingCards = (page: Page) =>
  feed(page).locator('[data-feed-card] [role="status"]');
function rail(page: Page, rowId: string) {
  return page.locator(`[data-feed-rail="${rowId}"]`);
}
/** Each notification a mounted message marked read. */
const notificationsRead = (page: Page) =>
  page.evaluate(() => window.__notificationsRead);
/**
 * What the page asked a service to change. Lookups that are sent as a POST (a
 * GraphQL query, people's names and pictures) change nothing and are left out.
 */
const writes = async (page: Page) => {
  const all = await page.evaluate(() => window.__fixtureWrites);
  return all.filter(
    (write) =>
      !write.includes('"query":"query ') &&
      !/\/auth\/user\/(profile_pictures|get_names_with_email) /.test(write)
  );
};
/** Each parent a mounted view told the gateway it has open. */
const tracked = (page: Page) => page.evaluate(() => window.__tracked);
/**
 * Watch the images the page asks for, and return the ones that would tell a
 * mail's sender it was opened: Macro's read-receipt pixel, and the image the
 * fixture's mail carries on its sender's server (asked for directly, or
 * through the image proxy, which names it in its query). Call before the page
 * loads; the requests are blocked, and seen all the same.
 */
function watchOpenSignals(page: Page) {
  const asked: string[] = [];
  page.on('request', (request) => {
    if (request.resourceType() !== 'image') return;
    const url = decodeURIComponent(request.url());
    if (url.includes('/opens/') || url.includes('images.example.test')) {
      asked.push(url);
    }
  });
  return asked;
}
/**
 * Scroll the feed until a row's card is mounted, then bring it into view. A
 * card above can grow as its messages land and move the target out of the
 * mounted range again, so each step is tried until the card is in view.
 */
async function reach(page: Page, rowId: string) {
  const target = card(page, rowId);
  await expect(async () => {
    if ((await target.count()) === 0) {
      await feed(page).evaluate((element) => {
        element.scrollTop += 300;
      });
    }
    await expect(target).toHaveCount(1, { timeout: 250 });
    // A card still loading above would push this one away as it draws.
    await expect(loadingCards(page)).toHaveCount(0, { timeout: 2_000 });
    await target.scrollIntoViewIfNeeded({ timeout: 1_000 });
    await expect(target).toBeInViewport({ timeout: 500 });
  }).toPass();
  return target;
}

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

  test('Display options switch between the list and the feed', async ({
    page,
  }) => {
    // The rollout is on and the reader keeps the list.
    await openInbox(page, '?feed=list');
    await expect(feed(page)).toHaveCount(0);
    await expect(rows(page).first()).toBeVisible();

    await page.getByRole('button', { name: 'Display options' }).click();
    await expect(
      page.getByRole('menuitemcheckbox', { name: 'Condensed' })
    ).toBeVisible();
    await page.getByRole('menuitemradio', { name: 'Feed' }).click();
    await expect(card(page, 'dm-stack')).toBeVisible();
    await expect(rows(page)).toHaveCount(0);
    // The keyboard stays with the inbox, whose keys go on in the feed.
    await expect(feed(page)).toBeFocused();
    await page.keyboard.press('ArrowDown');
    await expect.poll(() => focusedCard(page)).toEqual(['dm-stack']);

    // The feed's header keeps the menu, without Condensed, which is the
    // list's.
    await page.getByRole('button', { name: 'Display options' }).click();
    await expect(
      page.getByRole('menuitemradio', { name: 'Feed' })
    ).toHaveAttribute('aria-checked', 'true');
    await expect(
      page.getByRole('menuitemcheckbox', { name: 'Condensed' })
    ).toHaveCount(0);
    await page.getByRole('menuitemradio', { name: 'List' }).click();
    await expect(feed(page)).toHaveCount(0);
    await expect(rows(page).first()).toBeVisible();
    await expect(page.getByText('No notification selected')).toBeVisible();
  });

  test('with the rollout off, Display options offer no layout', async ({
    page,
  }) => {
    await openInbox(page);
    await page.getByRole('button', { name: 'Display options' }).click();
    await expect(
      page.getByRole('menuitemcheckbox', { name: 'Condensed' })
    ).toBeVisible();
    await expect(page.getByRole('menuitemradio')).toHaveCount(0);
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
    // A stack is one card with both of its messages as the channel shows
    // them, oldest first, and no text copy of them.
    await expect(
      card(page, 'dm-stack').locator('[data-feed-thread]')
    ).toHaveText([/Second of two/, /First of two/]);
    await expect(page.locator('[data-feed-message]')).toHaveCount(0);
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
    // The row's actions are on a rail outside the card, on its right.
    const railBox = await rail(page, 'dm-stack').boundingBox();
    if (!railBox) throw new Error('The first card has no rail');
    expect(railBox.x).toBeGreaterThanOrEqual(box.x + box.width);
    expect(railBox.x + railBox.width).toBeLessThanOrEqual(width);
    await expect(rail(page, 'dm-stack').getByRole('button')).toHaveCount(3);
    // The card has no X and no row of buttons under its content.
    await expect(
      card(page, 'dm-stack').getByRole('button', { name: 'Mark done' })
    ).toHaveCount(0);
    await expect(
      card(page, 'dm-stack').locator('[data-slot="card-footer"]')
    ).toHaveCount(0);

    // The cards far below aren’t mounted, so neither
    // are their reply boxes.
    const mounted = await mountedCards(page);
    expect(mounted.length).toBeLessThan(12);
    expect(mounted).not.toContain('access-request');
    await expect(page.locator('[data-feed-reply]')).toHaveCount(mounted.length);

    // Mounting a card reads nothing.
    expect(await seen(page)).toEqual([]);
    expect(await notificationsRead(page)).toEqual([]);
    expect(await writes(page)).toEqual([]);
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

  test('a rail’s Mark done marks its row done, and the card leaves with the row', async ({
    page,
  }) => {
    await openFeed(page);

    await rail(page, 'dm-ana')
      .getByRole('button', { name: 'Mark done' })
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

    await card(page, 'dm-leo').getByText('Hello from Leo').click();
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

    const request = await reach(page, 'access-request');
    await expect(request).toBeVisible();
    await expect(
      request.getByRole('button', { name: 'Approve' })
    ).toBeVisible();
    await expect(request.getByRole('button', { name: 'Deny' })).toBeVisible();
    // Its answers are the card's footer; what it says stays text.
    await expect(
      request.locator('[data-slot="card-footer"]').getByRole('button')
    ).toHaveText(['Approve', 'Deny']);
    await expect(request.locator('[data-feed-message]')).toHaveCount(1);
    // Nothing to reply to.
    await expect(request.locator('[data-feed-reply]')).toHaveCount(0);
    await screenshot(page, 'feed-kinds');
  });

  test('showing a project’s row keeps its card as it is, with no page inside it', async ({
    page,
  }) => {
    await openFeed(page, '&project');

    const project = await reach(page, 'project-comment');
    const height = (await project.boundingBox())?.height;
    await project.locator('[data-feed-message]').first().click();
    await expect(project).toHaveAttribute('aria-current', 'true');
    expect(await seen(page)).toEqual(['project-comment']);
    // Nothing opens inside the card: it stays the height it was.
    expect((await project.boundingBox())?.height).toBe(height);
    await expect(project.locator('[data-preview-stand-in]')).toHaveCount(0);
  });

  test('a pull request’s card expands in place to the whole PR', async ({
    page,
  }) => {
    await openFeed(page);
    const pr = await reach(page, 'pr-review');
    const details = pr.locator('[data-fixture-pull-request]');

    // Its status and size under what the notification says, then Expand.
    await expect(pr.locator('[data-feed-message]')).toHaveCount(1);
    await expect(details).not.toHaveAttribute('data-expanded');
    expect(await seen(page)).toEqual([]);

    await pr.getByRole('button', { name: 'Expand' }).click();
    await expect(details).toHaveAttribute('data-expanded', '');
    // Expanding is the reader at work in the card: the row is shown.
    await expect(pr).toHaveAttribute('aria-current', 'true');
    expect(await seen(page)).toEqual(['pr-review']);

    await pr.getByRole('button', { name: 'Collapse' }).click();
    await expect(details).not.toHaveAttribute('data-expanded');
  });

  test('an agent session’s card shows the session without joining it', async ({
    page,
  }) => {
    await openFeed(page);
    const session = await reach(page, 'agent-migration');

    await expect(session.locator('[data-fixture-agent-session]')).toContainText(
      'The agent finished the migration.'
    );
    // The session's view asks to follow it live; on a card that stays home.
    expect(await tracked(page)).toEqual([]);
    expect(await seen(page)).toEqual([]);

    // Shown, the session is followed live, as its own view follows it.
    await session.locator('[data-fixture-agent-session]').click();
    await expect(session).toHaveAttribute('aria-current', 'true');
    expect(await seen(page)).toEqual(['agent-migration']);
    await expect
      .poll(() => tracked(page))
      .toEqual(['open agent_session:0195c0de-0000-7000-8000-0000000000a1']);
  });

  test('a task’s card shows a picture of the task, and its editor at the same height once shown', async ({
    page,
  }) => {
    await openFeed(page);
    const task = await reach(page, 'task-ship');
    const picture = task.locator('[data-feed-document-picture]');

    await expect(picture).toContainText('Run the migration in dev first.');
    // A picture reads the body, which marks nothing and opens nothing.
    expect(await seen(page)).toEqual([]);
    expect(await notificationsRead(page)).toEqual([]);
    expect(await writes(page)).toEqual([]);
    expect(await tracked(page)).toEqual([]);
    await expect(page.locator('[data-fixture-document]')).toHaveCount(0);
    const pictureHeight = (await picture.boundingBox())?.height ?? 0;
    const cardHeight = (await task.boundingBox())?.height ?? 0;

    // Pressing the picture shows the row: the editor takes its place, in a
    // frame as tall as the picture was, so the card doesn't move.
    await picture.click();
    await expect(task).toHaveAttribute('aria-current', 'true');
    expect(await seen(page)).toEqual(['task-ship']);
    const editor = task.locator('[data-feed-document-editor]');
    await expect(editor.locator('[data-fixture-document]')).toBeVisible();
    await expect(editor).toContainText('Run the migration in dev first.');
    expect(
      Math.abs(((await editor.boundingBox())?.height ?? 0) - pictureHeight)
    ).toBeLessThan(2);
    expect(
      Math.abs(((await task.boundingBox())?.height ?? 0) - cardHeight)
    ).toBeLessThan(2);
    // The shown document is open, as in the pane: only its card's editor.
    await expect(page.locator('[data-fixture-document]')).toHaveCount(1);
    await expect
      .poll(() => tracked(page))
      .toContain('open document:0195c0de-0000-7000-8000-0000000000e1');

    // Choosing another card puts the picture back.
    const other = card(page, 'access-request');
    await other.locator('#feed-card-title-access-request').click();
    await expect(page.locator('[data-fixture-document]')).toHaveCount(0);
    await expect(picture).toBeVisible();
  });

  test('a thread no one opened draws once, with all its replies', async ({
    page,
  }) => {
    await stayLocal(page);
    // Note what the thread shows every time the page changes: its messages,
    // the notification's text in their place, a placeholder, or nothing.
    await page.addInitScript(() => {
      const shown: string[] = [];
      Object.assign(window, { __designShown: shown });
      new MutationObserver(() => {
        const thread = document.querySelector(
          '[data-feed-card="thread-design"] [data-feed-thread]'
        );
        if (!thread) return;
        const messages = thread.querySelectorAll('[data-message-id]').length;
        let state = 'empty';
        if (messages > 0) state = `messages:${messages}`;
        else if (thread.querySelector('[data-feed-message]')) state = 'text';
        else if (thread.querySelector('[role="status"]')) state = 'loading';
        if (state !== shown.at(-1)) shown.push(state);
      }).observe(document, { childList: true, subtree: true });
    });
    await openFeed(page);
    const design = await reach(page, 'thread-design');
    await expect(design).toContainText('Darker it is, then?');

    // A placeholder until the message and its five replies are in, then all
    // of them at once: never the notification's text first, nor an empty
    // thread while its replies load.
    const shown = await page.evaluate(
      () => (window as unknown as { __designShown: string[] }).__designShown
    );
    const firstShown = shown.findIndex((state) => state !== 'empty');
    expect(shown.slice(firstShown)).toEqual(['loading', 'messages:6']);
  });

  test('the rail’s More menu copies the link, opens a new split, mutes, and marks a read email unread', async ({
    page,
  }) => {
    await openFeed(page);
    const launch = await reach(page, 'channel-launch');

    await rail(page, 'channel-launch')
      .getByRole('button', { name: 'More actions' })
      .click();
    const menu = page.getByRole('menu');
    await expect(menu.getByRole('menuitem')).toHaveText([
      'Copy Link',
      'Open in new split',
      'Mute notifications',
    ]);
    await screenshot(page, 'feed-more-menu');

    // Copy Link copies and closes the menu, as every menu's copy does.
    await menu.getByRole('menuitem', { name: 'Copy Link' }).click();
    await expect(menu).toHaveCount(0);
    expect(await page.evaluate(() => window.__inboxCopied)).toEqual([
      'channel:launch',
    ]);

    // The app's shared mute menu, as a submenu.
    await rail(page, 'channel-launch')
      .getByRole('button', { name: 'More actions' })
      .click();
    await menu.getByRole('menuitem', { name: 'Mute notifications' }).hover();
    await expect(page.locator('[data-mute-option="mute"]')).toBeVisible();
    await expect(page.locator('[data-mute-option="custom"]')).toBeVisible();

    await menu.getByRole('menuitem', { name: 'Open in new split' }).click();
    await expect(menu).toHaveCount(0);
    expect(await page.evaluate(() => window.__inboxOpened)).toEqual([
      'channel-launch',
    ]);
    // Opening a row marks it seen, as its rail's Open does; the menu's other
    // items read nothing.
    expect(await seen(page)).toEqual(['channel-launch']);
    await expect(launch).toHaveAttribute('aria-current', 'false');

    // Mark Unread shows only where the app's action applies: a read email.
    await reach(page, 'email-visit');
    await rail(page, 'email-visit')
      .getByRole('button', { name: 'More actions' })
      .click();
    await page.getByRole('menuitem', { name: 'Mark Unread' }).click();
    expect(await page.evaluate(() => window.__inboxMarkedUnread)).toEqual([
      'office-visit',
    ]);
  });

  test('a conversation’s card shows its messages as the channel does, and answers a thread in place', async ({
    page,
  }) => {
    await openFeed(page);
    const launch = await reach(page, 'channel-launch');

    // One message per top-level message, oldest first, each with what the
    // channel shows on it: reactions and its thread's replies.
    await expect(launch.locator('[data-feed-thread]')).toHaveText([
      /The vault covers billing too/,
      /This is the plan, yes/,
    ]);
    const mara = launch.locator('[data-feed-thread="channel-launch-2"]');
    await expect(mara).toContainText('Does that include the invoice export?');
    await expect(mara).toContainText('Yes, exports sit behind the same vault');
    await expect(mara.getByRole('button', { name: /👍/ })).toContainText('2');
    // The channel input for a new message stays under the messages.
    await expect(launch.locator('[data-feed-reply]')).toContainText(
      'Reply to #launch'
    );
    expect(await seen(page)).toEqual([]);

    // Hovering a message brings up the channel's own action menu. A message
    // answers the pointer only once the feed has stopped scrolling under it,
    // so the pointer leaves and comes back until it does.
    await expect(async () => {
      await page.mouse.move(5, 300);
      await mara.getByText('The vault covers billing too').hover();
      await expect(mara.getByRole('button', { name: 'React 👍' })).toBeVisible({
        timeout: 1_000,
      });
    }).toPass();
    await expect(mara.getByRole('button', { name: 'Copy Link' })).toBeVisible();
    await screenshot(page, 'feed-conversation');

    // Reply from that menu answers in the thread, in the thread's own input.
    await mara.getByRole('button', { name: 'Reply' }).first().click();
    const reply = mara.locator('[data-reply-input] [contenteditable="true"]');
    await expect(reply).toBeFocused();
    // The reader is at work in the card: its row is shown, and so seen.
    await expect(launch).toHaveAttribute('aria-current', 'true');
    expect(await seen(page)).toEqual(['channel-launch']);
    await page.keyboard.type('Thursday works');
    await expect(reply).toHaveText('Thursday works');
    await screenshot(page, 'feed-thread-reply');

    // Esc closes the thread's input, and the feed takes the keyboard back.
    await page.keyboard.press('Escape');
    await expect(mara.locator('[data-reply-input]')).toHaveCount(0);
    await expect(feed(page)).toBeFocused();

    // A thread's row shows the thread from its first message, with every
    // reply open: folded, a thread shows its oldest replies and would hide
    // the newest, which is the one the row is about.
    const support = await reach(page, 'thread-support');
    await expect(support.locator('[data-feed-thread]')).toHaveText([
      /Questions about the team plan.*Does the team plan keep.*the difference is prorated.*Can I keep the same workspace/s,
    ]);
    await expect(
      support.getByText('Can I keep the same workspace')
    ).toBeInViewport();
    await screenshot(page, 'feed-thread');
    await expect(support.locator('[data-feed-reply]')).toContainText(
      'Reply to #support'
    );
  });

  test('an email’s card shows its thread, unread until the reader works in it', async ({
    page,
  }) => {
    const openSignals = watchOpenSignals(page);
    await openFeed(page);
    const email = await reach(page, 'email-visit');
    const thread = email.locator('[data-feed-email]');

    // The thread view's own list: the first message and the one before the
    // last collapsed around the hidden ones, the latest open.
    await expect(thread.getByText('Show 2 hidden messages')).toBeVisible();
    await expect(
      thread.getByText('I am in town the week of the 16th')
    ).toBeVisible();
    await expect(
      thread.getByText('Circling back one more time.')
    ).toBeVisible();
    await expect(
      thread.getByRole('button', { name: /^Reply all/ }).first()
    ).toBeVisible();
    // The reply being written is in the thread's own composer.
    const draft = thread.locator('[contenteditable="true"]').first();
    await expect(draft).toContainText('Happy to hop on a quick call');
    // The card's header names the thread: the view's subject is left out.
    await expect(email.getByText('Office visit')).toHaveCount(1);
    await expect(email.locator('[data-feed-reply]')).toHaveCount(0);
    await expect(email.locator('[data-feed-message]')).toHaveCount(0);

    // In view, nothing is read: not the row, not the mailbox. And the open
    // mail's sender is told nothing: neither Macro's read-receipt pixel nor
    // the image on the sender's server was asked for.
    expect(await seen(page)).toEqual([]);
    expect(await writes(page)).toEqual([]);
    expect(openSignals).toEqual([]);
    await screenshot(page, 'feed-email');

    // Opening the hidden messages is the reader at work in the card.
    await thread.getByText('Show 2 hidden messages').click();
    await expect(thread.getByText('Following up on my note')).toBeVisible();
    await expect(email).toHaveAttribute('aria-current', 'true');
    expect(await seen(page)).toEqual(['email-visit']);
    // The thread is read as opening it reads it, and no preview is mounted.
    await expect
      .poll(async () => (await writes(page)).join('\n'))
      .toContain('MarkEmailThreadSeen');
    await expect(page.locator('[data-fixture-document]')).toHaveCount(0);
    // Opened, the mail loads what it carries, as in the thread view.
    await expect
      .poll(() => openSignals.some((url) => url.includes('/opens/')))
      .toBe(true);
    await expect
      .poll(() =>
        openSignals.some((url) => url.includes('images.example.test'))
      )
      .toBe(true);

    // Choosing another card leaves the opened mail as it is: its images
    // stay, and nothing is asked for again.
    const asked = openSignals.length;
    // The card below, near enough for both to stay mounted.
    const other = card(page, 'doc-comment');
    await other.locator('[data-slot="item-title"]').click();
    await expect(other).toHaveAttribute('aria-current', 'true');
    await expect(email).toHaveAttribute('aria-current', 'false');
    await expect(thread.getByText('Following up on my note')).toBeVisible();
    expect(openSignals).toHaveLength(asked);
    await email.locator('[data-slot="item-title"]').click();
    await expect(email).toHaveAttribute('aria-current', 'true');

    // Esc from the reply returns the keyboard to the feed. The card is still
    // growing around the messages just opened, so the press is repeated until
    // it lands in the reply.
    await expect(async () => {
      await draft.click();
      await expect(draft).toBeFocused({ timeout: 1_000 });
    }).toPass();
    await page.keyboard.press('Escape');
    await expect(feed(page)).toBeFocused();
  });

  test('a comment’s card shows its thread to answer, and no document', async ({
    page,
  }) => {
    await openFeed(page);
    const comment = await reach(page, 'doc-comment');
    const thread = comment.locator('[data-feed-comment-thread]');

    // The document's own comment thread, with its reply input open.
    await expect(thread).toHaveCount(1);
    await expect(thread).toContainText('Do we want a day between the two');
    const reply = thread.locator('[contenteditable="true"]');
    await expect(reply).toBeVisible();
    await expect(thread).toContainText('Send a reply');
    await expect(comment.locator('[data-feed-message]')).toHaveCount(0);
    // The document itself is not mounted, and the visible comment is unread.
    await expect(page.locator('[data-fixture-document]')).toHaveCount(0);
    expect(await seen(page)).toEqual([]);
    expect(await notificationsRead(page)).toEqual([]);
    expect(await writes(page)).toEqual([]);
    // Nor does the card tell the gateway the reader has the document open.
    expect(await tracked(page)).toEqual([]);

    // Answering shows the row, as working in any card does; no document
    // mounts under the reply being written.
    await reply.click();
    await expect(reply).toBeFocused();
    await page.keyboard.type('A day sounds right');
    expect(await seen(page)).toEqual(['doc-comment']);
    await expect(comment).toHaveAttribute('aria-current', 'true');
    await expect(page.locator('[data-fixture-document]')).toHaveCount(0);
    // The reader is at work in the thread: the comment they answer is read.
    await expect.poll(() => notificationsRead(page)).toContain('doc-comment-1');
    expect(await tracked(page)).toEqual([]);
    await screenshot(page, 'feed-comment');
  });

  test('mounting every card and scrolling through the feed reads nothing, opens no mail and joins no live viewers', async ({
    page,
  }) => {
    const openSignals = watchOpenSignals(page);
    await openFeed(page);
    const mounted = new Set(await mountedCards(page));

    // Down through every card, then back up: each is mounted and in view.
    const scrollBy = async (step: number) => {
      const moved = await feed(page).evaluate((element, by) => {
        const before = element.scrollTop;
        element.scrollTop += by;
        return element.scrollTop !== before;
      }, step);
      // What a card embeds mounts and settles before the next step: a
      // thread or document still loading would show nothing to read yet.
      await expect(page.locator('[data-feed-card]').first()).toBeVisible();
      await expect(loadingCards(page)).toHaveCount(0);
      for (const id of await mountedCards(page)) {
        if (id) mounted.add(id);
      }
      return moved;
    };
    while (await scrollBy(350)) {
      // Each step keeps the cards it reaches in view for a moment.
      await page.evaluate(
        () =>
          new Promise((resolve) =>
            requestAnimationFrame(() => requestAnimationFrame(resolve))
          )
      );
    }
    await expect(card(page, 'agent-migration')).toBeVisible();
    while (await scrollBy(-350)) {
      await page.evaluate(
        () =>
          new Promise((resolve) =>
            requestAnimationFrame(() => requestAnimationFrame(resolve))
          )
      );
    }
    await expect(card(page, 'dm-stack')).toBeVisible();

    // Every kind of card was mounted on the way: conversations, threads, an
    // email, a comment, a request, a task, a pull request and a session.
    for (const id of [
      'dm-stack',
      'dm-vic',
      'channel-launch',
      'thread-support',
      'thread-design',
      'email-visit',
      'doc-comment',
      'access-request',
      'task-ship',
      'pr-review',
      'agent-migration',
    ]) {
      expect(mounted).toContain(id);
    }

    // No row was marked seen, no message marked its notifications read, and
    // no service was asked to change anything: no channel, email thread or
    // document read.
    expect(await seen(page)).toEqual([]);
    expect(await notificationsRead(page)).toEqual([]);
    expect(await writes(page)).toEqual([]);
    // No mail's sender was told it was opened: the unread mail's open message
    // was in view without its read-receipt pixel or its remote image.
    expect(openSignals).toEqual([]);
    // And no channel or document was told the reader has it open, which is
    // what would list them among its live viewers.
    expect(await tracked(page)).toEqual([]);
    await expect(
      page.locator('[data-feed-card][aria-current="true"]')
    ).toHaveCount(0);
  });

  test('the feed in the dark theme', async ({ page }) => {
    await openFeed(page, '&dark');

    await expect(card(page, 'dm-stack')).toBeVisible();
    await screenshot(page, 'feed-dark');
    const launch = await reach(page, 'channel-launch');
    await expect(async () => {
      await page.mouse.move(5, 300);
      await launch.getByText('The vault covers billing too').hover();
      await expect(
        launch.getByRole('button', { name: 'React 👍' })
      ).toBeVisible({ timeout: 1_000 });
    }).toPass();
    await screenshot(page, 'feed-dark-conversation');
    await reach(page, 'email-visit');
    await screenshot(page, 'feed-dark-email');
    await reach(page, 'doc-comment');
    await screenshot(page, 'feed-dark-comment');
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
