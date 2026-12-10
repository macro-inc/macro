import type { Page } from '@playwright/test';
import {
  body,
  composeNew,
  loadAppSteadily,
  routeDraftId,
} from './harness/drafts';
import { expect, type Mailbox, test } from './harness/fixtures';
import {
  messageAction,
  notice,
  replyEditor,
  sentMessages,
  syncedIn,
  threadMessages,
} from './harness/send';
import type { Provider } from './harness/stack';
import { backfilled } from './harness/states-send2';
import { openSendAttempts } from './harness/ways-send-more';
import { phone } from './harness/ways-thread';
import { confirmed, did, saw } from './ledger/record';

const UNDO_WINDOW_SECS = 8;
const PROVIDERS: Provider[] = ['GMAIL', 'OUTLOOK'];

for (const provider of PROVIDERS) {
  test.describe(`undoing a send from ${provider === 'GMAIL' ? 'a Gmail' : 'an Outlook'} inbox`, () => {
    test.use({ provider });
    test.use({ stackEnv: { SENT_UNDO_DELAY_SECS: String(UNDO_WINDOW_SECS) } });

    // Class undo-send-restores-wrong-state: when this fails Undo gives back
    // something other than the reply as written: the quoted thread baked into
    // its text, a second draft, a draft in the signed-in inbox instead of the
    // one that replied, or the message goes out anyway.
    test('gives back the reply as written, in the inbox that wrote it, and sends nothing', async ({
      page,
      mailbox,
    }) => {
      const side = await mailbox.stack.link(
        mailbox.user,
        provider,
        'ada.side@example.com'
      );
      await mailbox.stack.deliver(side.email, {
        from: 'Grace <grace@example.com>',
        to: side.email,
        subject: 'Lunch?',
        text: 'Noon at the usual place?',
      });
      const thread = await syncedIn(mailbox, side, 'Lunch?');

      await mailbox.open(`/app/mail/${thread.id}`);
      did('AL-910');
      await page.getByText('Reply...').click();
      did('AL-171');
      await replyEditor(page).pressSequentially('hello');
      did('AC-081');
      await page.getByRole('button', { name: 'Send email' }).click();
      did('AC-091');
      const sendPressed = Date.now();
      await notice(page, 'Sending…')
        .getByRole('button', { name: 'Undo' })
        .click();
      did('AC-059');
      // By the toast's name: the Drafts panel can say the same for a moment
      // before the cancelled send leaves it.
      await expect(
        page.getByRole('status', { name: 'Send cancelled' })
      ).toBeVisible();
      saw('STC-028');

      // The composer is back with what was typed, and only that.
      await expect(replyEditor(page)).toHaveText('hello');
      saw('STC-970');
      await expect(
        page.getByRole('button', { name: 'Replying to Grace' })
      ).toBeVisible();
      saw('STC-094', 'F-109');

      // The saved draft is the one draft of the thread, as written, in the second inbox.
      const drafts = async () =>
        (await threadMessages(mailbox, thread.id, side)).filter(
          (message) => message.is_draft
        );
      await expect.poll(async () => (await drafts()).length).toBe(1);
      const [draft] = await drafts();
      expect(draft.link_id).toBe(side.linkId);
      expect(draft.from).toMatchObject({ email: side.email });
      expect(draft.body_html_sanitized).toContain('hello');
      expect(draft.body_html_sanitized).not.toContain(
        'Noon at the usual place?'
      );
      expect(draft.body_html_sanitized).not.toContain('macro_quote');

      // Past the time the send was due, with the queue swept and later mail
      // synced, neither inbox has sent anything.
      await expect
        .poll(() => Date.now() - sendPressed, { timeout: 30_000 })
        .toBeGreaterThan((UNDO_WINDOW_SECS + 2) * 1000);
      await mailbox.stack.runScheduledSweep();
      await mailbox.stack.deliver(side.email, {
        from: 'Grace <grace@example.com>',
        to: side.email,
        subject: 'Later',
        text: 'Still there?',
      });
      await syncedIn(mailbox, side, 'Later');
      expect(await sentMessages(mailbox, side)).toEqual([]);
      expect(await sentMessages(mailbox)).toEqual([]);
      confirmed('F-134');
      expect((await drafts()).length).toBe(1);
    });
  });
}

test.describe('picking up after Undo on desktop, Gmail inbox', () => {
  test.use({
    provider: 'GMAIL',
    stackEnv: { SENT_UNDO_DELAY_SECS: String(UNDO_WINDOW_SECS) },
  });
  test.beforeEach(async ({ page, mailbox }) => {
    await backfilled(mailbox);
    await loadAppSteadily(page);
  });

  async function openLunch(mailbox: Mailbox) {
    await mailbox.deliver({
      from: 'Grace <grace@example.com>',
      subject: 'Lunch?',
      text: 'Noon at the usual place?',
    });
    const thread = await mailbox.synced('Lunch?');
    await mailbox.open(`/app/mail/${thread.id}`);
    return thread;
  }

  // Undo while the service holds the send, as it does once Send is pressed.
  async function sendThenUndo(
    page: Page,
    mailbox: Mailbox,
    threadId: string,
    text: string
  ) {
    await expect
      .poll(() => serverDrafts(mailbox, threadId), { timeout: 30_000 })
      .toEqual([expect.stringContaining(text)]);
    await page.keyboard.press('ControlOrMeta+Enter');
    await expect.poll(() => openSendAttempts(mailbox)).toBe(1);
    await notice(page, 'Sending…')
      .getByRole('button', { name: 'Undo' })
      .click();
    await expect(
      page.getByRole('status', { name: 'Send cancelled' })
    ).toBeVisible();
  }

  // When this fails, the reply Undo reopens waits for a click: what the user
  // types next, and Ctrl+Enter, go nowhere.
  test('puts the cursor back at the end of the reply', async ({
    page,
    mailbox,
  }) => {
    const thread = await openLunch(mailbox);
    await page.getByText('Reply...').click();
    await replyEditor(page).pressSequentially('hello');
    await sendThenUndo(page, mailbox, thread.id, 'hello');

    await expect(replyEditor(page)).toHaveText('hello');
    await expect(replyEditor(page)).toBeFocused();
    await page.keyboard.type(' again');
    await expect(replyEditor(page)).toHaveText('hello again');
  });

  // When this fails, Undo on a forward writes the forwarded message out in
  // the body instead of folding it as it was, or leaves the cursor in To.
  test('keeps a forward folded, with the cursor at the end of the note', async ({
    page,
    mailbox,
  }) => {
    const thread = await openLunch(mailbox);
    await messageAction(page, 'Noon at the usual place?', 'forward');
    await page.getByRole('combobox').fill('zed@example.com');
    await page.keyboard.press('Enter');
    await replyEditor(page).click();
    await page.keyboard.press('ControlOrMeta+Home');
    await page.keyboard.type('FYI');
    const forwarded = replyEditor(page).getByText(/Forwarded message/);
    await expect(forwarded).toBeAttached();
    await expect(forwarded).toBeHidden();
    await sendThenUndo(page, mailbox, thread.id, 'FYI');

    await expect(replyEditor(page)).toContainText('FYI');
    await expect(forwarded).toBeAttached();
    await expect(forwarded).toBeHidden();
    await expect(replyEditor(page)).toBeFocused();
    await page.keyboard.type(' again');
    // Typed into the note, not the start of the folded forwarded message.
    await expect(
      replyEditor(page).locator('p').filter({ hasText: /^FYI/ })
    ).toHaveText('FYI again');
    await expect(forwarded).toBeHidden();
  });

  // When this fails, a new message Undo reopens puts the keyboard in To, or
  // nowhere, instead of back at the end of the message.
  test('puts the cursor back at the end of a new message', async ({
    page,
    mailbox,
  }) => {
    await composeNew(page, mailbox, {
      to: 'zed@example.com',
      subject: 'Plans',
      body: 'hello',
    });
    await routeDraftId(page);
    await page.keyboard.press('ControlOrMeta+Enter');
    await expect.poll(() => openSendAttempts(mailbox)).toBe(1);
    await notice(page, 'Sending…')
      .getByRole('button', { name: 'Undo' })
      .click();
    await expect(
      page.getByRole('status', { name: 'Send cancelled' })
    ).toBeVisible();

    await expect(body(page)).toHaveText('hello');
    await expect(body(page)).toBeFocused();
    await page.keyboard.type(' again');
    await expect(body(page)).toHaveText('hello again');
  });
});

test.describe('undoing a reply sent from the phone composer, Gmail inbox', () => {
  test.use({
    ...phone,
    provider: 'GMAIL',
    stackEnv: { SENT_UNDO_DELAY_SECS: String(UNDO_WINDOW_SECS) },
  });
  // A phone shows one notice at a time: "Inbox synced" would take the
  // place of the send's notice and its Undo.
  test.beforeEach(async ({ page, mailbox }) => {
    await backfilled(mailbox);
    await loadAppSteadily(page);
  });

  // Replies from the dock once the service holds the reply as a draft: only
  // a saved reply leaves the snapshot that Undo reopens by the reply's target.
  async function sendSavedReply(page: Page, mailbox: Mailbox, text: string) {
    await mailbox.deliver({
      from: 'Grace <grace@example.com>',
      subject: 'Lunch?',
      text: 'Noon at the usual place?',
    });
    const thread = await mailbox.synced('Lunch?');
    await mailbox.open(`/app/email/${thread.id}`);
    expect(await page.evaluate(() => window.innerWidth)).toBe(
      phone.viewport.width
    );
    await page
      .locator('[data-mobile-dock-island]')
      .getByRole('button', { name: 'Reply', exact: true })
      .tap();
    const composer = page.getByRole('dialog', { name: 'Reply composer' });
    const editor = composer.getByRole('textbox', { name: /reference files/ });
    await editor.tap();
    await editor.pressSequentially(text);
    await expect
      .poll(() => serverDrafts(mailbox, thread.id), { timeout: 30_000 })
      .toEqual([expect.stringContaining(text)]);
    await composer.getByRole('button', { name: 'Send email' }).tap();
    await expect(composer).toHaveCount(0);
    return { thread, composer, editor, sendPressed: Date.now() };
  }

  // Once the service holds the send, Undo waits for it to confirm the
  // cancellation, and the draft comes back after Send closed the composer.
  async function undoOnceHeld(page: Page, mailbox: Mailbox) {
    await expect.poll(() => openSendAttempts(mailbox)).toBe(1);
    await notice(page, 'Sending…').getByRole('button', { name: 'Undo' }).tap();
    did('AC-059');
    await expect(
      page.getByRole('status', { name: 'Send cancelled' })
    ).toBeVisible();
    saw('STC-028');
    await expect(notice(page, 'Failed to undo send')).toHaveCount(0);
  }

  async function nothingSent(mailbox: Mailbox, sendPressed: number) {
    await expect
      .poll(() => Date.now() - sendPressed, { timeout: 30_000 })
      .toBeGreaterThan((UNDO_WINDOW_SECS + 2) * 1000);
    await mailbox.stack.runScheduledSweep();
    expect(await sentMessages(mailbox)).toEqual([]);
  }

  // When this fails, Undo on a phone says it failed although the service
  // cancelled the send (Undo read the closed composer's reply target before
  // the draft reopened it), or the composer comes back without what was typed.
  test('says the send was cancelled and reopens the reply as written', async ({
    page,
    mailbox,
  }) => {
    const { composer, editor, sendPressed } = await sendSavedReply(
      page,
      mailbox,
      'hello'
    );
    await undoOnceHeld(page, mailbox);
    await expect(composer).toBeVisible();
    await expect(editor).toHaveText('hello');
    saw('STC-970');
    // The reply is back in its composer, so nothing points to Drafts.
    await expect(notice(page, 'Your draft is in Drafts')).toHaveCount(0);
    await nothingSent(mailbox, sendPressed);
    confirmed('F-134');
  });

  // When this fails, Undo pressed from the inbox after replying on a phone
  // says it failed although the service cancelled the send (the thread's
  // composer is gone, and Undo read its reply target), or the reply is lost.
  test('from the inbox, says the send was cancelled and keeps the reply as a draft', async ({
    page,
    mailbox,
  }) => {
    const { thread, sendPressed } = await sendSavedReply(
      page,
      mailbox,
      'See you there'
    );
    await page.getByRole('button', { name: 'Email', exact: true }).tap();
    await expect(page).not.toHaveURL(new RegExp(thread.id));
    await undoOnceHeld(page, mailbox);
    await expect
      .poll(() => serverDrafts(mailbox, thread.id))
      .toEqual([expect.stringContaining('See you there')]);
    await nothingSent(mailbox, sendPressed);
  });
});

// A draft keeps its body as HTML only (its body_text is empty).
async function serverDrafts(mailbox: Mailbox, threadId: string) {
  return (await threadMessages(mailbox, threadId))
    .filter((message) => message.is_draft)
    .map((message) => message.body_html_sanitized ?? '');
}
