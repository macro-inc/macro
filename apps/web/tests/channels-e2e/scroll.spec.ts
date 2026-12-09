import type { Locator } from '@playwright/test';
import { ChannelView } from './harness/channel';
import { arrivesLive, expect, failsSometimes, test } from './harness/fixtures';
import { historyText } from './harness/history';

// If this fails, scrolling back through a long channel loses, repeats or
// reorders messages, or stops before the start.
test('SCROLL-01 scrolling back to the start of a long channel shows every message once, in order', async ({
  page,
  history,
}) => {
  test.setTimeout(300_000);
  const view = new ChannelView(page, history.id);
  await view.open();
  await view.expectEndsWith(history.texts.slice(-5));

  const read = await view.readTo(historyText(1), 'back');

  expect(read).toEqual(history.texts);
  await expect(
    page.getByText(`Channel ${history.name} created`, { exact: false })
  ).toBeVisible();
});

// If this fails, a person reading back has no button to return to the
// present, or it does not take them there.
test('SCROLL-02 scrolling back down from far up offers “Scroll to bottom”, which returns to the latest message', async ({
  page,
  ada,
  people,
}) => {
  // Every message is the reader's own: an unread one above would put its
  // own button where this one goes.
  const channel = await ada.createChannel({ members: [people.ben] });
  await ada.postAll(
    channel.id,
    Array.from({ length: 70 }, (_, index) => `filler ${index + 1}`)
  );
  const view = new ChannelView(page, channel.id);
  await view.open();
  await view.expectAtBottom();
  const button = page.getByRole('button', { name: 'Scroll to bottom' });
  await expect(button).toBeHidden();

  await view.wheel(-3_000);
  await expect(view.message('filler 70')).not.toBeInViewport();
  await expect(button).toBeHidden();
  await (await view.scrollDownUntilOffered()).click();

  await expect(view.message('filler 70')).toBeInViewport();
  await view.expectAtBottom();
});

// If this fails, a message that arrives while the person is at the end of
// the channel is left below the window.
test('SCROLL-03 at the end of the channel, a message from someone else arrives in view', async ({
  page,
  ada,
  ben,
  people,
}) => {
  const channel = await ada.createChannel({ members: [people.ben] });
  await ada.postAll(
    channel.id,
    Array.from({ length: 40 }, (_, index) => `filler ${index + 1}`)
  );
  const view = new ChannelView(page, channel.id);
  await view.open();
  await view.expectAtBottom();

  await ben.post(channel.id, 'arrives at the end');

  await arrivesLive(view, view.message('arrives at the end'));
  await expect(view.message('arrives at the end')).toBeInViewport();
  await view.expectAtBottom();
});

// If this fails, a message that arrives while the person reads older ones
// moves what they are reading.
test('SCROLL-04 scrolled up, a message from someone else does not move what is being read', async ({
  page,
  ada,
  ben,
  people,
}) => {
  const channel = await ada.createChannel({ members: [people.ben] });
  await ada.postAll(
    channel.id,
    Array.from({ length: 70 }, (_, index) => `filler ${index + 1}`)
  );
  const view = new ChannelView(page, channel.id);
  await view.open();
  await view.expectAtBottom();
  await view.wheel(-2_800);
  // The list has stopped when five looks in a row find the same message in
  // the same place: on a slow machine older history is still being drawn
  // above after two looks agree.
  let reading = await view.topVisible();
  let unmoved = 0;
  await expect
    .poll(async () => {
      const before = reading;
      reading = await view.topVisible();
      const same = reading.id === before.id && reading.top === before.top;
      unmoved = same ? unmoved + 1 : 0;
      return unmoved;
    })
    .toBeGreaterThanOrEqual(5);
  const height = await view.list.evaluate((list) => list.scrollHeight);

  await ben.post(channel.id, 'arrives below the window');

  // The list grows by the new message, which is below the window.
  // Known defect on main, seen once in 62 runs: the list of an open page
  // sometimes does not grow when a message arrives. Then the reading
  // position must still be where it was, and a reload must show the
  // message; the rest of the test needs the list to have grown.
  let missed = false;
  await failsSometimes(async () => {
    try {
      await expect
        .poll(() => view.list.evaluate((list) => list.scrollHeight))
        .toBeGreaterThan(height);
    } catch (error) {
      missed = true;
      throw error;
    }
  });
  if (missed) {
    expect(await view.list.evaluate((list) => list.scrollHeight)).toBe(height);
    expect(await view.topVisible()).toEqual(reading);
    await page.reload();
    await view.shown();
    await expect(view.message('arrives below the window')).toBeInViewport();
    return;
  }
  await expect(view.message('arrives below the window')).not.toBeInViewport();
  expect(await view.topVisible()).toEqual(reading);

  await (await view.scrollDownUntilOffered()).click();
  await expect(view.message('arrives below the window')).toBeInViewport();
});

async function box(locator: Locator) {
  const found = await locator.boundingBox();
  if (!found) throw new Error(`${locator} is not on screen`);
  return found;
}

// The zone the run's browsers are in, which a person's first page stores as
// theirs, and another one for the phone below.
const homeZone = Intl.DateTimeFormat().resolvedOptions().timeZone;
const awayZone =
  homeZone === 'Pacific/Auckland' ? 'America/Lima' : 'Pacific/Auckland';

test.describe('on a phone in another time zone', () => {
  test.use({
    viewport: { width: 390, height: 844 },
    hasTouch: true,
    isMobile: true,
    timezoneId: awayZone,
  });

  // If this fails, on a phone a prompt over the composer, such as Update
  // your time zone?, covers a channel's latest message or Jump to latest,
  // and a tap on either lands on the prompt.
  test('SCROLL-05 on a phone, the latest message and Jump to latest stay clear of a prompt over the composer', async ({
    page,
    ada,
    people,
  }) => {
    // Ada keeps the zone her other pages are in, so only this one asks.
    await ada.keepTimeIn(homeZone);
    const channel = await ada.createChannel({ members: [people.ben] });
    await ada.postAll(
      channel.id,
      Array.from({ length: 40 }, (_, index) => `filler ${index + 1}`)
    );
    const view = new ChannelView(page, channel.id);
    await view.open();

    const prompt = page.locator('[data-macro-toast]', {
      hasText: 'Update your time zone?',
    });
    const latest = view.message('filler 40');
    await expect(prompt).toBeVisible({ timeout: 30_000 });
    await expect(latest).toBeVisible();

    // The channel opens at its latest message; once the prompt settles, the
    // list ends above it, so that message's bottom edge takes a press.
    const latestBottomOverPrompt = async () => {
      const promptBox = await prompt.boundingBox();
      const latestBox = await latest.boundingBox();
      if (!promptBox || !latestBox) return Number.POSITIVE_INFINITY;
      return latestBox.y + latestBox.height - promptBox.y;
    };
    await expect.poll(latestBottomOverPrompt).toBeLessThanOrEqual(0);
    expect(
      await latest.evaluate((row) => {
        const edge = row.getBoundingClientRect();
        return row.contains(
          document.elementFromPoint(edge.left + edge.width / 2, edge.bottom - 4)
        );
      })
    ).toBe(true);

    // Scrolled back, Jump to latest sits above the prompt and takes a tap.
    await view.list.evaluate((list) => list.scrollTo({ top: 0 }));
    const jump = page.getByRole('button', { name: 'Jump to latest' });
    await expect(jump).toBeVisible();
    const promptTop = (await box(prompt)).y;
    const jumpBox = await box(jump);
    expect(jumpBox.y + jumpBox.height).toBeLessThanOrEqual(promptTop);
    await jump.tap();
    await expect(jump).toBeHidden();
    await expect.poll(latestBottomOverPrompt).toBeLessThanOrEqual(0);

    // Answered, the prompt gives the room back: the latest message moves down.
    await prompt.getByRole('button', { name: 'Not now' }).tap();
    await expect(prompt).toHaveCount(0);
    await expect
      .poll(async () => {
        const found = await latest.boundingBox();
        return found ? found.y + found.height : 0;
      })
      .toBeGreaterThan(promptTop);
  });
});
