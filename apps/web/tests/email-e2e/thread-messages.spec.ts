// The messages of a thread that was read before: the middle of a long thread
// hidden behind a chip, and a message opened and closed again. For a Gmail
// and an Outlook inbox. A saved reply stays under its message when the
// message is closed, and closes once when it is sent, in a Gmail inbox.

import { loadAppSteadily } from './harness/drafts';
import { expect, test } from './harness/fixtures';
import { anInbox, PROVIDERS } from './harness/providers';
import { notice, sentMessages } from './harness/send';
import { replyBody, savedDraft, savedReply } from './harness/states-send2';
import {
  deliverThread,
  messageCard,
  messageDate,
  threadMessages,
  watchElement,
} from './harness/thread';
import { textOf } from './harness/ways-compose2';
import { confirmed, did, saw } from './ledger/record';

const FIVE = [1, 2, 3, 4, 5].map((point) => ({
  text: `Point number ${point} of the plan.`,
}));

for (const provider of PROVIDERS) {
  test.describe(`the messages of a read thread in ${anInbox(provider)}`, () => {
    test.use({ provider });
    test.beforeEach(({ page }) => loadAppSteadily(page));

    // When this fails, a long thread read before shows every message again
    // (no chip), the chip does not bring the hidden messages back, or a
    // message cannot be opened from its collapsed row or closed from its
    // header.
    test('the chip shows the hidden middle messages, and a message opens and closes', async ({
      page,
      mailbox,
    }) => {
      const thread = await deliverThread(mailbox, 'Offsite plan', FIVE);
      await mailbox.open('/app/mail');
      // Which message a provider counts as the latest of five that arrive
      // together differs, so the steps go by what the thread shows.
      const row = page.locator(
        `[data-soup-entity] [data-entity-id="${thread.id}"]`
      );
      const cards = messageCard(page, 'Point number');
      await row.click();
      did('AL-050');
      await page.getByText('Reply...').waitFor();
      // Unread messages are open; read ones collapse on the next visit.
      await expect
        .poll(async () =>
          (await threadMessages(mailbox, thread.id)).every(
            (message) => message.is_read
          )
        )
        .toBe(true);
      // The next visit is made inside the app: a reload can cut off the
      // request that marked the thread seen.
      await page.keyboard.press('Escape');
      did('AL-123');
      await expect(page).toHaveURL(/\/app\/mail$/);
      await row.click();
      await page.getByText('Reply...').waitFor();

      // The first, the one before the last and the last are there, the last
      // one open; the two between are behind the chip.
      const chip = page.getByRole('button', { name: 'Show 2 hidden messages' });
      await expect(chip).toBeVisible();
      await expect(cards).toHaveCount(3);
      await expect(cards.getByText('to Me')).toHaveCount(1);
      saw('STL-069');
      await chip.click();
      did('AL-166');
      await expect(chip).toHaveCount(0);
      await expect(cards).toHaveCount(5);
      await expect(cards.getByText('to Me')).toHaveCount(1);

      // A read message is a collapsed row: its snippet, no recipients line.
      const collapsed = cards.filter({ hasNotText: 'to Me' }).nth(1);
      const text = /Point number \d of the plan\./.exec(
        await collapsed.innerText()
      )?.[0];
      expect(text).toBeDefined();
      const message = messageCard(page, text ?? '');
      await expect(message.getByText('to Me')).toHaveCount(0);
      await expect(message.getByText(text ?? '')).toBeVisible();
      saw('STL-501');
      await message.click();
      did('AL-505');
      await expect(message.getByText('to Me')).toBeVisible();
      await expect(
        message.getByRole('button', { name: 'Reply', exact: true })
      ).toBeVisible();
      await expect(cards.getByText('to Me')).toHaveCount(2);
      await message.getByText('to Me').click();
      did('AL-164');
      await expect(message.getByText('to Me')).toHaveCount(0);
      await expect(
        message.getByRole('button', { name: 'Reply', exact: true })
      ).toHaveCount(0);
      await expect(message.getByText(text ?? '')).toBeVisible();
      saw('STL-501');
    });
  });
}

test.describe('a saved reply under a closed message, a Gmail inbox', () => {
  test.use({ provider: 'GMAIL' });
  test.beforeEach(({ page }) => loadAppSteadily(page));

  // When this fails, closing a message by clicking its date takes the saved
  // reply under it away until the message is opened again, or typing in that
  // reply opens the message and loses the new line.
  test('a saved reply stays under its message, and takes typing, when the message is closed', async ({
    page,
    mailbox,
  }) => {
    const { thread } = await savedReply(page, mailbox, 'Venue options');
    // Opened again, the thread shows the reply only because it is saved.
    await mailbox.open(`/app/mail/${thread.id}`);
    const reply = replyBody(page);
    await expect(reply).toContainText('Noted.');
    const card = page.locator('[data-message-body-id]').filter({ has: reply });
    await messageDate(card).click();
    did('AL-164');
    await expect(card.getByText('to Me')).toHaveCount(0);
    await expect(reply).toBeVisible();
    await expect(reply).toContainText('Noted.');

    await reply.click();
    await page.keyboard.press('ControlOrMeta+End');
    await page.keyboard.press('Enter');
    await page.keyboard.type('Thanks.');
    await expect(reply).toHaveText(/Noted\.\s*\n\s*Thanks\./, {
      useInnerText: true,
    });
    await expect(card.getByText('to Me')).toHaveCount(0);
    await expect
      .poll(() => savedDraft(mailbox, { threadId: thread.id }, 'Thanks.'))
      .toBeTruthy();

    // Opening the message again shows the same one reply above nothing new.
    await card.getByText(textOf('Venue options')).click();
    did('AL-505');
    await expect(card.getByText('to Me')).toBeVisible();
    await expect(reply).toHaveCount(1);
    await expect(reply).toContainText('Thanks.');
  });
});

test.describe('sending a saved reply, a Gmail inbox', () => {
  test.use({ provider: 'GMAIL' });
  test.beforeEach(({ page }) => loadAppSteadily(page));

  // When this fails, a reply saved before the thread was opened and sent
  // without an edit leaves its box, and the box comes back with the reply's
  // text before it closes for good.
  for (const message of ['open', 'closed'] as const) {
    test(`a saved reply under an ${message} message closes once when it is sent`, async ({
      page,
      mailbox,
    }) => {
      const { thread } = await savedReply(
        page,
        mailbox,
        message === 'open' ? 'Seating chart' : 'Menu choices'
      );
      // Opened again, the box holds the saved reply and nothing typed since.
      await mailbox.open(`/app/mail/${thread.id}`);
      const reply = replyBody(page);
      await expect(reply).toContainText('Noted.');
      const card = page
        .locator('[data-message-body-id]')
        .filter({ has: reply });
      if (message === 'closed') {
        await messageDate(card).click();
        did('AL-164');
        await expect(card.getByText('to Me')).toHaveCount(0);
      }

      const box = await watchElement(
        page,
        '[role="textbox"][aria-label^="Reply — "]'
      );
      await card
        .getByRole('button', { name: 'Send email', exact: true })
        .click();
      did('AC-091');
      const cards = page.locator('[data-message-body-id]');
      await expect(cards).toHaveCount(2);
      await expect(cards.last()).toContainText('Noted.');
      saw('STC-957');
      await expect(notice(page, 'Email sent')).toBeVisible();
      await expect
        .poll(async () => (await sentMessages(mailbox)).length, {
          message: 'the provider never received the reply',
          timeout: 30_000,
        })
        .toBe(1);
      confirmed('F-132');
      expect(await box.stop()).toEqual([1, 0]);
    });
  }
});
