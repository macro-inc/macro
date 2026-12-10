// A thread on a phone: the dock's arrows to the previous and next email and
// its check for done and not done, the saved reply's "Draft" row, and the
// header's subject (the thread's menu) and Info (its details). For a Gmail
// and an Outlook inbox. The Draft row stays when its message is closed, and a
// saved reply sent from it closes once, in a Gmail inbox.

import { loadAppSteadily } from './harness/drafts';
import { expect, test } from './harness/fixtures';
import { rowIds } from './harness/list';
import { anInbox, PROVIDERS } from './harness/providers';
import { notice, sentMessages } from './harness/send';
import { messageDate, watchElement } from './harness/thread';
import { hasDraft } from './harness/ways-compose2';
import { deliverEach, held, phone } from './harness/ways-thread';
import { openedOnPhone, phoneHeaderSubject } from './harness/ways-thread-more';
import { confirmed, did, saw } from './ledger/record';

for (const provider of PROVIDERS) {
  test.describe(`a thread on a phone, ${anInbox(provider)}`, () => {
    test.use({ ...phone, provider });
    test.beforeEach(({ page }) => loadAppSteadily(page));

    // When this fails, the dock's arrows do not open the email after or
    // before the open one, its check does not mark the thread done (or not
    // done again) at the provider, or the "Draft" row under a message does
    // not reopen the saved reply.
    test('the dock moves between emails and marks done and not done, and the Draft row reopens a saved reply', async ({
      page,
      mailbox,
    }) => {
      const subjects = ['Alpha', 'Beta', 'Gamma'];
      const ids = await deliverEach(mailbox, subjects);
      const subjectOf = (id: string) =>
        subjects.find((subject) => ids[subject] === id) ?? '';
      await mailbox.open();
      expect(await page.evaluate(() => window.innerWidth)).toBe(
        phone.viewport.width
      );
      const list = page.getByRole('grid', { name: 'Email' });
      await expect.poll(async () => (await rowIds(page)).length).toBe(3);
      const [, middle, last] = await rowIds(page);
      const dock = page.locator('[data-mobile-dock-island]');

      await list.getByText(subjectOf(middle), { exact: true }).tap();
      await expect(page).toHaveURL(openedOnPhone(middle));
      await expect(
        page.getByText(`About ${subjectOf(middle)}.`).first()
      ).toBeVisible();

      // The arrows and the check first: a saved reply moves its thread in
      // the list, and opens its composer again when the thread is loaded.
      await dock.getByRole('button', { name: 'Next email' }).tap();
      did('AL-173');
      await expect(page).toHaveURL(openedOnPhone(last));
      await expect(
        page.getByText(`About ${subjectOf(last)}.`).first()
      ).toBeVisible();
      await dock.getByRole('button', { name: 'Previous email' }).tap();
      did('AL-173');
      await expect(page).toHaveURL(openedOnPhone(middle));
      await expect(
        page.getByText(`About ${subjectOf(middle)}.`).first()
      ).toBeVisible();

      // The check marks the open thread done and opens the next one.
      await dock.getByRole('button', { name: 'Mark done' }).tap();
      did('AL-174', 'F-071');
      await expect
        .poll(async () => (await held(mailbox, subjectOf(middle)))?.inInbox)
        .toBe(false);
      await expect(page).toHaveURL(
        new RegExp(`/app/email/(?!${middle})[0-9a-f-]{36}$`)
      );

      // On a done thread the same check marks it not done.
      await mailbox.open(`/app/email/${middle}`);
      await expect(
        page.getByText(`About ${subjectOf(middle)}.`).first()
      ).toBeVisible();
      await dock.getByRole('button', { name: 'Mark as not done' }).tap();
      did('AL-174', 'F-072');
      await expect
        .poll(async () => (await held(mailbox, subjectOf(middle)))?.inInbox)
        .toBe(true);

      // A reply saved by leaving the composer shows as a row under the
      // message it answers.
      await dock.getByRole('button', { name: 'Reply', exact: true }).tap();
      const composer = page.getByRole('dialog', { name: 'Reply composer' });
      const editor = composer.getByRole('textbox', { name: /reference files/ });
      await editor.tap();
      await editor.pressSequentially('Half a thought');
      await composer.getByRole('button', { name: 'Go Back' }).tap();
      await expect(composer).toHaveCount(0);
      // Once the service holds it, the composer opens from the saved copy.
      await expect.poll(() => hasDraft(mailbox, middle)).toBe(true);
      const draft = page.getByRole('button', { name: /^Draft(?! reply)/ });
      await expect(draft).toContainText('Half a thought');
      await draft.tap();
      did('AL-175');
      await expect(composer).toBeVisible();
      await expect(editor).toHaveText('Half a thought');

      // Leaving it again keeps it; the trash on its row deletes it without
      // opening the composer.
      await composer.getByRole('button', { name: 'Go Back' }).tap();
      await expect(composer).toHaveCount(0);
      await page.getByRole('button', { name: 'Delete draft' }).tap();
      did('AL-915', 'F-119');
      await expect(draft).toHaveCount(0);
      await expect(composer).toHaveCount(0);
      await expect.poll(() => hasDraft(mailbox, middle)).toBe(false);
    });
  });
}

// The header's two controls open sheets over the thread Macro already holds:
// nothing about them depends on the mailbox. Gmail only.
test.describe('the header of a thread on a phone', () => {
  test.use({ ...phone, provider: 'GMAIL' });
  test.beforeEach(({ page }) => loadAppSteadily(page));

  // When this fails, tapping the subject in a phone's thread header opens
  // no menu of the thread's actions, or its Info button opens no details.
  test("the subject opens the thread's menu and Info its details", async ({
    page,
    mailbox,
  }) => {
    const ids = await deliverEach(mailbox, ['Agenda']);
    await mailbox.open(`/app/email/${ids.Agenda}`);
    await expect(page.getByText('About Agenda.').first()).toBeVisible();

    await phoneHeaderSubject(page, 'Agenda').tap();
    did('AL-515');
    const menu = page.getByRole('dialog', { name: 'File actions' });
    await expect(menu.getByText('Mark Done', { exact: true })).toBeVisible();
    await expect(menu.getByText('Block Sender', { exact: true })).toBeVisible();
    // The sheet is closed once it has slid all the way in: one closed in
    // the frame its slide starts stays on the page, closing for good
    // (handoff phone-sheet-closed-while-opening-stays).
    await expect(menu).toBeInViewport({ ratio: 1 });
    await expect(menu).not.toHaveAttribute('data-transitioning');
    await expect(menu).toBeFocused();
    await page.keyboard.press('Escape');
    await expect(menu).toHaveCount(0);

    await page.getByRole('button', { name: 'Show details' }).tap();
    did('AL-516');
    const details = page.getByRole('dialog', { name: 'Item details' });
    await expect(
      details.getByText('Properties', { exact: true })
    ).toBeVisible();
    await expect(details.getByText('Created', { exact: true })).toBeVisible();
  });
});

// A saved reply open in two tabs: its draft row follows a delete made in
// the other one. Gmail only: the row follows this device's own delete, the
// same for either provider.
test.describe('a saved reply open in two tabs on a phone', () => {
  test.use({ ...phone, provider: 'GMAIL' });
  test.beforeEach(({ page }) => loadAppSteadily(page));

  // When this fails, a reply deleted in one tab stays as a "Draft" row
  // under its message in another tab showing the thread, Reply there opens
  // the deleted text, or the reply written there instead shows no row in
  // the tab that deleted the first.
  test('a reply deleted in one tab leaves the Draft row in the other, and a new reply there shows in both', async ({
    page,
    context,
    mailbox,
  }) => {
    const ids = await deliverEach(mailbox, ['Offsite']);
    await mailbox.open(`/app/email/${ids.Offsite}`);
    await expect(page.getByText('About Offsite.').first()).toBeVisible();
    const dock = page.locator('[data-mobile-dock-island]');
    await dock.getByRole('button', { name: 'Reply', exact: true }).tap();
    const composer = page.getByRole('dialog', { name: 'Reply composer' });
    const editor = composer.getByRole('textbox', { name: /reference files/ });
    await editor.tap();
    await editor.pressSequentially('Not after all');
    await composer.getByRole('button', { name: 'Go Back' }).tap();
    await expect(composer).toHaveCount(0);
    await expect.poll(() => hasDraft(mailbox, ids.Offsite)).toBe(true);
    const draftRow = (tab: typeof page) =>
      tab.getByRole('button', { name: /^Draft(?! reply)/ });
    await expect(draftRow(page)).toContainText('Not after all');

    // The other tab hears nothing from the service, only from this device.
    const other = await context.newPage();
    await other.routeWebSocket(/\/connection-gateway(\/|\?|$)/, () => {});
    await other.routeWebSocket(/\/websocket(\/|\?|$)/, () => {});
    await loadAppSteadily(other);
    await other.goto(page.url());
    await expect(draftRow(other)).toContainText('Not after all');

    await page.getByRole('button', { name: 'Delete draft' }).tap();
    did('AL-915', 'F-119');
    await expect(draftRow(page)).toHaveCount(0);
    await expect(draftRow(other)).toHaveCount(0, { timeout: 5_000 });
    await expect.poll(() => hasDraft(mailbox, ids.Offsite)).toBe(false);
    await expect(draftRow(other)).toHaveCount(0);

    await other
      .locator('[data-mobile-dock-island]')
      .getByRole('button', { name: 'Reply', exact: true })
      .tap();
    const otherComposer = other.getByRole('dialog', { name: 'Reply composer' });
    const otherEditor = otherComposer.getByRole('textbox', {
      name: /reference files/,
    });
    await otherEditor.tap();
    await otherEditor.pressSequentially('Starting over');
    await expect(otherEditor).toHaveText('Starting over');
    await otherComposer.getByRole('button', { name: 'Go Back' }).tap();
    await expect(otherComposer).toHaveCount(0);
    await expect(draftRow(other)).toContainText('Starting over');
    await expect(draftRow(page)).toContainText('Starting over', {
      timeout: 10_000,
    });
    await other.close();
  });
});

test.describe('a saved reply under a closed message on a phone', () => {
  test.use({ ...phone, provider: 'GMAIL' });
  test.beforeEach(({ page }) => loadAppSteadily(page));

  // When this fails, closing a message by tapping its date on a phone takes
  // the saved reply's "Draft" row away until the message is opened again.
  // (Its names open the person's card on a tap.)
  test('the Draft row stays under its message when the message is closed', async ({
    page,
    mailbox,
  }) => {
    const { Delta: id } = await deliverEach(mailbox, ['Delta']);
    await mailbox.open(`/app/email/${id}`);
    await expect(page.getByText('About Delta.').first()).toBeVisible();
    await page
      .locator('[data-mobile-dock-island]')
      .getByRole('button', { name: 'Reply', exact: true })
      .tap();
    const composer = page.getByRole('dialog', { name: 'Reply composer' });
    const editor = composer.getByRole('textbox', { name: /reference files/ });
    await editor.tap();
    await editor.pressSequentially('Half a thought');
    await composer.getByRole('button', { name: 'Go Back' }).tap();
    await expect(composer).toHaveCount(0);
    await expect.poll(() => hasDraft(mailbox, id)).toBe(true);
    const draft = page.getByRole('button', { name: /^Draft(?! reply)/ });
    await expect(draft).toContainText('Half a thought');

    const card = page.locator('[data-message-body-id]').filter({ has: draft });
    await messageDate(card).tap();
    did('AL-164');
    await expect(card.getByText('to Me')).toHaveCount(0);
    await expect(draft).toContainText('Half a thought');
    await draft.tap();
    did('AL-175');
    await expect(composer).toBeVisible();
    await expect(editor).toHaveText('Half a thought');
  });
});

test.describe('sending a saved reply on a phone', () => {
  test.use({ ...phone, provider: 'GMAIL' });
  test.beforeEach(({ page }) => loadAppSteadily(page));

  // When this fails, a reply saved before the thread was opened and sent from
  // its Draft row without an edit leaves the composer and comes back with the
  // reply's text, or the Draft row shows again, before both close for good.
  test('a saved reply sent from its Draft row closes once', async ({
    page,
    mailbox,
  }) => {
    const { Echo: id } = await deliverEach(mailbox, ['Echo']);
    await mailbox.open(`/app/email/${id}`);
    await expect(page.getByText('About Echo.').first()).toBeVisible();
    await page
      .locator('[data-mobile-dock-island]')
      .getByRole('button', { name: 'Reply', exact: true })
      .tap();
    const composer = page.getByRole('dialog', { name: 'Reply composer' });
    const editor = composer.getByRole('textbox', { name: /reference files/ });
    await editor.tap();
    await editor.pressSequentially('Half a thought');
    await composer.getByRole('button', { name: 'Go Back' }).tap();
    await expect(composer).toHaveCount(0);
    await expect.poll(() => hasDraft(mailbox, id)).toBe(true);

    // Opened again, the composer holds the saved reply and nothing typed since.
    await mailbox.open(`/app/email/${id}`);
    const draft = page.getByRole('button', { name: /^Draft(?! reply)/ });
    await expect(draft).toContainText('Half a thought');
    await draft.tap();
    did('AL-175');
    await expect(editor).toHaveText('Half a thought');

    // Sending turns the editor read-only, so the box is the editor's shell,
    // there whether or not it can be typed in.
    const box = await watchElement(
      page,
      '[role="dialog"] [data-markdown-editable]'
    );
    const row = await watchElement(
      page,
      '[data-message-reply] button[aria-label="Delete draft"]'
    );
    await composer.getByRole('button', { name: 'Send email' }).tap();
    did('AC-091');
    await expect(composer).toHaveCount(0);
    const cards = page.locator('[data-message-body-id]');
    await expect(cards).toHaveCount(2);
    await expect(cards.last()).toContainText('Half a thought');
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
    expect(await row.stop()).toEqual([1, 0]);
  });
});
