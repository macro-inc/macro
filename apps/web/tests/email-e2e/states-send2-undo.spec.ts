// What Undo of a reply says about a newer reply to the same message: kept,
// and the earlier one not reopened over it, only when there is a newer
// reply. And that the reply Undo leaves on screen stays as the user uses it
// while the thread reloads.
//
// Gmail only: the reply composer decides this itself, the same for either
// provider.

import type { Page, Request } from '@playwright/test';
import { graphqlOperation, loadAppSteadily } from './harness/drafts';
import { expect, type Mailbox, test } from './harness/fixtures';
import { notice, threadMessages } from './harness/send';
import { holdOperation, replyBody } from './harness/states-send2';
import { recipientInput } from './harness/ways-compose1';
import { replyTo, textOf } from './harness/ways-compose2';
import {
  clock,
  openPicker,
  preset,
  scheduled,
  scheduledClock,
  scheduledNotice,
} from './harness/ways-send';
import { did, saw } from './ledger/record';

const KEPT = 'Your newer reply was kept. The earlier message was not reopened.';

test.use({ provider: 'GMAIL' });
// The service holds a send this long before it delivers it, so Undo is on
// offer for as long as the test needs.
test.use({ stackEnv: { SENT_UNDO_DELAY_SECS: '45' } });
test.beforeEach(({ page }) => loadAppSteadily(page));

// When this fails, Undo of a reply fails to acknowledge the newer reply, or
// the newer reply fails to save once the service has restored the first one.
test('undo of a reply keeps a newer reply being written and says so', async ({
  page,
  mailbox,
}) => {
  const subject = 'Lunch plan';
  const thread = await replyTo(page, mailbox, subject);
  await replyBody(page).click();
  await page.keyboard.type('Noted.');
  const accepted = page.waitForResponse(
    (response) => graphqlOperation(response.request()) === 'SendEmailMessage'
  );
  await page.getByRole('button', { name: 'Send email' }).click();
  expect(await (await accepted).json()).toMatchObject({
    data: { sendEmailMessage: { attempt: { status: 'ACCEPTED' } } },
  });
  const sending = notice(page, 'Sending…');
  await expect(sending).toBeVisible();

  // A second reply to the same message, written while the first waits.
  // The message folds once the sent reply is in the thread; it is opened
  // again.
  const message = page
    .locator('main [data-message-body-id]')
    .filter({ hasText: textOf(subject) })
    .first();
  const replyToIt = message.getByRole('button', {
    name: 'Reply',
    exact: true,
  });
  await expect(replyToIt).toHaveCount(0);
  await message.click();
  await message.getByText(textOf(subject)).first().hover();
  await replyToIt.click();
  await replyBody(page).click();
  const saving = await holdOperation(page, 'SaveEmailDraft');
  await page.keyboard.type('Newer.');
  // Hold the first save until Undo has restored "Noted." on both sides.
  const cancelled = page.waitForResponse(
    (response) => graphqlOperation(response.request()) === 'CancelEmailSend'
  );
  await sending.getByRole('button', { name: 'Undo' }).click();
  did('AC-059');
  expect(await (await cancelled).json()).toMatchObject({
    data: { cancelEmailSend: { attempt: { status: 'CANCELLED' } } },
  });
  await expect(notice(page, 'Send cancelled')).toBeVisible();
  await saving.arrived;
  await saving.release();

  await expect(notice(page, KEPT)).toBeVisible({ timeout: 6_000 });
  saw('STC-077');
  await expect(replyBody(page)).toHaveText('Newer.');
  await expect
    .poll(async () =>
      (await threadMessages(mailbox, thread.id))
        .filter((message) => message.is_draft)
        .map(
          (message) =>
            message.body_html_sanitized?.match(/Newer\.|Noted\./)?.[0]
        )
        .sort()
    )
    .toEqual(['Newer.', 'Noted.']);
  await page.reload();
  await expect(replyBody(page)).toHaveText('Newer.');
});

test('undo of a scheduled reply reopens it without claiming a newer reply', async ({
  page,
  mailbox,
}) => {
  const subject = 'Dinner plan';
  await replyTo(page, mailbox, subject);
  await replyBody(page).click();
  await page.keyboard.type('Noted.');
  await openPicker(page, clock(page));
  await preset(page, 'Tomorrow').click();
  await page
    .getByRole('button', { name: 'Schedule send', exact: true })
    .click();
  await expect(scheduledNotice(page)).toBeVisible();
  // Reply again to the same message: it goes to the scheduled reply,
  // which is locked, so what is typed is not written anywhere.
  const message = page
    .locator('main [data-message-body-id]')
    .filter({ hasText: textOf(subject) })
    .first();
  await message.getByText(textOf(subject)).first().hover();
  await message.getByRole('button', { name: 'Reply', exact: true }).click();
  await replyBody(page).click();
  await page.keyboard.type('Newer.');
  await expect(replyBody(page)).toHaveText('Noted.');
  await expect(replyBody(page)).not.toBeEditable();
  await scheduledNotice(page).getByRole('button', { name: 'Undo' }).click();
  did('AC-055');
  await expect(replyBody(page)).toBeEditable();
  await expect(replyBody(page)).toHaveText('Noted.');
  saw('STC-065');
  // The restore has run once the reply is editable again. Check for the
  // false claim while it would still be visible.
  expect(await notice(page, KEPT).count()).toBe(0);
});

/**
 * The reads of the open thread the page sends from now on, which bring the
 * thread's view the newer copies of its draft: how many were sent, and
 * whether one is in flight or was answered less than half a second ago.
 */
function threadReads(page: Page) {
  const isRead = (request: Request) =>
    graphqlOperation(request) === 'EmailThreadPage';
  const inFlight = new Set<Request>();
  let sent = 0;
  let last = 0;
  const done = (request: Request) => {
    if (inFlight.delete(request)) last = Date.now();
  };
  page.on('request', (request) => {
    if (!isRead(request)) return;
    inFlight.add(request);
    sent += 1;
  });
  page.on('requestfinished', done);
  page.on('requestfailed', done);
  return {
    sent: () => sent,
    busy: () => inFlight.size > 0 || Date.now() - last < 500,
  };
}

/** Marks the reply's note, so that a remount shows as a note without it. */
async function markNote(page: Page): Promise<void> {
  await replyBody(page).evaluate((note) => {
    note.setAttribute('data-e2e-undo-box', '');
  });
}

async function sameNote(page: Page): Promise<boolean> {
  return replyBody(page).evaluate((note) =>
    note.hasAttribute('data-e2e-undo-box')
  );
}

/**
 * Writes a reply, waits until the service holds it, and opens the thread
 * again: the reply is then a saved draft the user has not edited.
 */
async function savedReply(page: Page, mailbox: Mailbox, subject: string) {
  const thread = await replyTo(page, mailbox, subject);
  await replyBody(page).click();
  await page.keyboard.type('Noted.');
  await expect
    .poll(
      async () =>
        (await threadMessages(mailbox, thread.id))
          .filter((message) => message.is_draft)
          .map((message) => message.body_html_sanitized ?? ''),
      { timeout: 30_000 }
    )
    .toEqual([expect.stringContaining('Noted.')]);
  await mailbox.open(`/app/mail/${thread.id}`);
  await expect(replyBody(page)).toHaveText('Noted.');
  return thread;
}

async function scheduleForTomorrow(page: Page): Promise<void> {
  await openPicker(page, clock(page));
  await preset(page, 'Tomorrow').click();
  await page
    .getByRole('button', { name: 'Schedule send', exact: true })
    .click();
  await expect(scheduledNotice(page)).toBeVisible();
}

// When this fails, a saved reply scheduled without an edit stays locked after
// Undo: the box on screen is not the one the notice's Undo unlocks.
test('undo of a scheduled saved reply gives it back to edit', async ({
  page,
  mailbox,
}) => {
  await savedReply(page, mailbox, 'Dinner time');
  const reads = threadReads(page);
  await scheduleForTomorrow(page);
  await expect.poll(async () => (await scheduled(mailbox)).length).toBe(1);
  // The thread reads the schedule back before Undo.
  await expect.poll(reads.sent).toBeGreaterThan(0);
  await expect.poll(reads.busy).toBe(false);
  await scheduledNotice(page).getByRole('button', { name: 'Undo' }).click();
  did('AC-055');
  await expect(replyBody(page)).toBeEditable();
  await expect(replyBody(page)).toHaveText('Noted.');
  await expect.poll(() => scheduled(mailbox)).toEqual([]);
});

// When this fails, a saved reply scheduled without an edit reloads under the
// user when the thread's next read lands after Undo: the send-time menu they
// opened since closes, or the keyboard leaves To for the end of the note.
// The service is slow here, as dev can be: the thread's reads wait from the
// schedule until the user has used the box, and the save that gives the reply
// back waits after them.
for (const opened of ['the send-time menu', 'To'] as const) {
  test(`undo of a scheduled saved reply leaves ${opened} open while the thread reloads`, async ({
    page,
    mailbox,
  }) => {
    await savedReply(page, mailbox, 'Dinner place');
    const reads = threadReads(page);
    const threadRead = await holdOperation(page, 'EmailThreadPage');
    await markNote(page);
    await scheduleForTomorrow(page);
    await expect(scheduledClock(page)).toBeVisible();
    await expect.poll(async () => (await scheduled(mailbox)).length).toBe(1);

    const restore = await holdOperation(page, 'SaveEmailDraft');
    await scheduledNotice(page).getByRole('button', { name: 'Undo' }).click();
    did('AC-055');
    await expect(replyBody(page)).toBeEditable();
    expect(await sameNote(page)).toBe(true);

    const to = recipientInput(page, 'To');
    if (opened === 'To') {
      await page.getByRole('button', { name: /^Replying to / }).click();
      await to.click();
      await expect(to).toBeFocused();
    } else {
      await openPicker(page, clock(page));
    }
    const stillOpen = () =>
      opened === 'To'
        ? expect(to).toBeFocused()
        : expect(page.getByRole('option').first()).toBeVisible();

    await threadRead.arrived;
    await threadRead.release();
    await expect.poll(reads.busy).toBe(false);
    expect(await sameNote(page)).toBe(true);
    await stillOpen();

    await restore.release();
    await expect.poll(() => scheduled(mailbox)).toEqual([]);
    await expect.poll(reads.busy).toBe(false);
    expect(await sameNote(page)).toBe(true);
    await stillOpen();
    await expect(replyBody(page)).toHaveText('Noted.');
  });
}
