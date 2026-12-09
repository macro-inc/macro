import { expect, type Page, test } from '@playwright/test';
import { MENTIONED_EVENTS, previewAnswer } from './event-mention-keys/data';

const fixture = '/tests/functional/event-mention-keys/index.html';

test.use({ locale: 'en-US', timezoneId: 'UTC' });

// Answers the services the card calls: nothing reaches a real one, and the
// preview API answers as the fixture's meetings stand.
test.beforeEach(async ({ page }) => {
  await page.routeWebSocket('**', (socket) => socket.close());
  await page.route('https://**', (route) => route.abort());
  await page.route('**/__macro_dev/**', (route) => route.abort());
  await page.route('**/dss/**', (route) => route.abort());
  await page.route('**/calendar-events/preview', (route) => {
    const body: { items: { eventId: string }[] } = route
      .request()
      .postDataJSON();
    return route.fulfill({
      json: { items: previewAnswer(body.items.map(({ eventId }) => eventId)) },
    });
  });
});

function chip(page: Page, label: string) {
  return page
    .getByRole('paragraph')
    .filter({ hasText: `${label}:` })
    .getByRole('link');
}

function titleOf(label: string) {
  const mentioned = MENTIONED_EVENTS.find((event) => event.label === label);
  if (!mentioned) throw new Error(`No meeting labelled ${label}`);
  return mentioned.event.title;
}

/**
 * Tabs onto the first chip from the channel header's Call button (with
 * nothing focused, Tab is the channel's tabs') and returns its card once
 * focus opens it.
 */
async function tabOntoSharedSeries(page: Page) {
  await page.goto(fixture);
  const shared = chip(page, 'Shared series');
  await expect(shared).toBeVisible();
  await page.getByRole('button', { name: 'Call' }).focus();
  await page.keyboard.press('Tab');
  await expect(shared).toBeFocused();
  const card = page.locator('[data-popper-positioner]');
  await expect(card).toBeVisible();
  return { shared, card };
}

// Class web-hover-card-keyboard: when this fails, Tab or Shift+Tab on a
// mention whose card is closed switches the channel's tabs (Messages to
// Attachments) instead of moving on from the mention.
test("Tab and Shift+Tab on a mention move on from it, leaving the channel's tabs", async ({
  page,
}) => {
  const { shared, card } = await tabOntoSharedSeries(page);
  const channelTab = page.getByTestId('channel-tab');

  await page.keyboard.press('Escape');
  await expect(card).toHaveCount(0);
  await expect(shared).toBeFocused();
  await page.keyboard.press('Tab');
  const offsite = chip(page, 'Unjoinable offsite');
  await expect(offsite).toBeFocused();
  await expect(channelTab).toHaveText('messages');

  await expect(card).toContainText(titleOf('Unjoinable offsite'));
  await page.keyboard.press('Escape');
  await expect(card).toHaveCount(0);
  await expect(offsite).toBeFocused();
  await page.keyboard.press('Shift+Tab');
  await expect(shared).toBeFocused();
  await expect(channelTab).toHaveText('messages');

  // On the message list itself, Tab is the channel's tabs'.
  await expect(card).toContainText(titleOf('Shared series'));
  await page.keyboard.press('Escape');
  await expect(card).toHaveCount(0);
  await page.keyboard.press('Escape');
  await expect(page.getByRole('main', { name: 'Messages' })).toBeFocused();
  await page.keyboard.press('Tab');
  await expect(channelTab).toHaveText('attachments');
});

// Class web-hover-card-keyboard: when this fails, a number key on a
// mention switches the channel's tabs.
test("number keys on a mention leave the channel's tabs", async ({ page }) => {
  const { shared, card } = await tabOntoSharedSeries(page);
  const channelTab = page.getByTestId('channel-tab');

  await page.keyboard.press('2');
  await expect(shared).toBeFocused();
  await expect(channelTab).toHaveText('messages');
  await page.keyboard.press('Escape');
  await expect(card).toHaveCount(0);
  await page.keyboard.press('3');
  await expect(shared).toBeFocused();
  await expect(channelTab).toHaveText('messages');

  // On the message list itself, the channel's tabs take them.
  await page.keyboard.press('Escape');
  await expect(page.getByRole('main', { name: 'Messages' })).toBeFocused();
  await page.keyboard.press('2');
  await expect(channelTab).toHaveText('attachments');
});
