import type { Locator, Page } from '@playwright/test';
import { loadAppSteadily, relayUploads } from './harness/drafts';
import { expect, type Mailbox, test } from './harness/fixtures';
import { threadMessages } from './harness/send';
import {
  hasDraft,
  openThread,
  PHONE,
  sentCopy,
  textOf,
  YARA,
} from './harness/ways-compose2';
import { did } from './ledger/record';

/** Opens a thread on the phone and its full-screen reply composer. */
async function phoneReply(page: Page, mailbox: Mailbox, subject: string) {
  const thread = await openThread(page, mailbox, subject);
  expect(await page.evaluate(() => window.innerWidth)).toBe(
    PHONE.viewport.width
  );
  await page
    .locator('[data-mobile-dock-island]')
    .getByRole('button', { name: 'Reply', exact: true })
    .tap();
  const composer = page.getByRole('dialog', { name: 'Reply composer' });
  const editor = composer.getByRole('textbox', { name: /reference files/ });
  await expect(editor).toBeVisible();
  return { thread, composer, editor };
}

async function write(editor: Locator, text: string) {
  await editor.tap();
  await editor.pressSequentially(text);
  await expect(editor).toContainText(text);
}

/** Leaving saved the reply without asking; the service then holds it. */
async function savedOnLeave(
  page: Page,
  mailbox: Mailbox,
  threadId: string,
  composer: Locator,
  text: string
) {
  await expect(composer).toHaveCount(0);
  await expect(page.getByRole('dialog', { name: 'Draft options' })).toHaveCount(
    0
  );
  // A draft keeps its body as HTML only (its body_text is empty).
  await expect
    .poll(
      async () =>
        (await threadMessages(mailbox, threadId))
          .filter((message) => message.is_draft)
          .map((message) => message.body_html_sanitized ?? ''),
      { message: 'the service holds no draft with the reply' }
    )
    .toEqual([expect.stringContaining(text)]);
}

for (const provider of ['GMAIL', 'OUTLOOK'] as const) {
  test.describe(`the phone's reply composer in ${provider === 'GMAIL' ? 'a Gmail' : 'an Outlook'} inbox`, () => {
    test.use({ ...PHONE, provider });
    test.beforeEach(async ({ page }) => {
      await loadAppSteadily(page);
      await relayUploads(page);
    });

    // When this fails, the caret beside To: on a phone no longer shows (or
    // hides) the Cc: and Bcc: rows or puts the cursor in the row it shows,
    // can't show Bcc: once Cc: holds someone, or an address typed in the row
    // it showed is not copied on the reply the provider sends.
    test('the caret shows and hides Cc and Bcc, and an address in the shown Cc is copied', async ({
      page,
      mailbox,
    }) => {
      const subject = 'Phone copy';
      const { composer, editor } = await phoneReply(page, mailbox, subject);
      const caret = composer.getByRole('button', {
        name: 'Cc/Bcc',
        exact: true,
      });
      const cc = composer.getByText('Cc:', { exact: true });
      const bcc = composer.getByText('Bcc:', { exact: true });
      const field = cc.locator('xpath=..').getByRole('combobox');
      await expect(caret).toHaveAttribute('aria-expanded', 'false');
      await expect(cc).toBeHidden();

      await caret.tap();
      did('AC-076');
      await expect(caret).toHaveAttribute('aria-expanded', 'true');
      await expect(field).toBeFocused({ timeout: 5_000 });
      await expect(bcc).toBeVisible();
      await caret.tap();
      did('AC-076');
      await expect(cc).toBeHidden();
      await expect(bcc).toBeHidden();

      await caret.tap();
      await expect(field).toBeFocused({ timeout: 5_000 });
      await page.keyboard.type(YARA);
      await page.keyboard.press('Enter');
      // With someone in Cc, the caret hides only Bcc and points right, then
      // shows it again with the cursor in it.
      await caret.tap();
      await expect(bcc).toBeHidden();
      await expect(cc).toBeVisible();
      await expect(caret).toHaveAttribute('aria-expanded', 'false');
      await expect(
        caret.locator('svg[data-macro-icon="caret-right"]')
      ).toBeVisible();
      await caret.tap();
      await expect(caret).toHaveAttribute('aria-expanded', 'true');
      await expect(
        caret.locator('svg[data-macro-icon="caret-down"]')
      ).toBeVisible();
      await expect(bcc.locator('xpath=..').getByRole('combobox')).toBeFocused({
        timeout: 5_000,
      });
      await write(editor, 'Copying Yara.');
      await composer.getByRole('button', { name: 'Send email' }).tap();
      await expect(composer).toHaveCount(0);

      const sent = await sentCopy(mailbox, `Re: ${subject}`);
      expect(sent.cc).toEqual([YARA]);
    });

    // When this fails, leaving the phone's reply composer loses what was
    // written or asks what to do with it first, or an empty reply left
    // behind is kept as a draft nobody wrote.
    test('leaving a written reply saves it as a draft, and leaving an empty one stores nothing', async ({
      page,
      mailbox,
    }) => {
      await test.step('Go Back with a reply written', async () => {
        const { thread, composer, editor } = await phoneReply(
          page,
          mailbox,
          'Leave by Go Back'
        );
        await write(editor, 'Kept by Go Back.');
        await composer.getByRole('button', { name: 'Go Back' }).tap();
        did('AC-096');
        await savedOnLeave(
          page,
          mailbox,
          thread.id,
          composer,
          'Kept by Go Back.'
        );
      });

      await test.step('Go Back with nothing written', async () => {
        const { thread, composer } = await phoneReply(
          page,
          mailbox,
          'Leave empty'
        );
        await composer.getByRole('button', { name: 'Go Back' }).tap();
        did('AC-096');
        await expect(composer).toHaveCount(0);
        await expect(
          page.getByRole('dialog', { name: 'Draft options' })
        ).toHaveCount(0);
        expect(await hasDraft(mailbox, thread.id)).toBe(false);
      });
    });

    // When this fails, Escape while writing a phone reply does not leave it
    // (nor does Android's system Back, which the app turns into Escape on
    // the focused editor). Today the editor's wrapper stops every keydown,
    // so the full-screen dialog never hears it (handoff
    // phone-reply-escape-swallowed-by-editor).
    test('known bug: phone-reply-escape-swallowed-by-editor: Escape while writing a reply saves it as a draft @known-bug', {
      tag: '@known-bug',
    }, async ({ page, mailbox }) => {
      const { thread, composer, editor } = await phoneReply(
        page,
        mailbox,
        'Leave by Escape'
      );
      await write(editor, 'Kept by Escape.');
      await expect(editor).toBeFocused();
      await page.keyboard.press('Escape');
      did('AC-096');
      await savedOnLeave(page, mailbox, thread.id, composer, 'Kept by Escape.');
    });

    // When this fails, the Attach button in the header of the phone's reply
    // composer opens no file picker, or the chosen file does not go out
    // with the reply the provider sends.
    test("the header's Attach sends the chosen file with the reply", async ({
      page,
      mailbox,
    }) => {
      const subject = 'Phone file';
      const { composer, editor } = await phoneReply(page, mailbox, subject);
      await write(editor, 'Attached.');
      const chooser = page.waitForEvent('filechooser');
      await composer.getByRole('button', { name: 'Attach' }).tap();
      await (await chooser).setFiles({
        name: 'menu.txt',
        mimeType: 'text/plain',
        buffer: Buffer.from('soup of the day'),
      });
      did('AC-084');
      await expect(
        composer.getByRole('button', { name: 'Remove menu.txt' })
      ).toBeVisible();
      await composer.getByRole('button', { name: 'Send email' }).tap();
      await expect(composer).toHaveCount(0);

      const sent = await sentCopy(mailbox, `Re: ${subject}`);
      expect(sent.attachments).toEqual(['menu.txt']);
    });
  });
}

// Gmail only: where the composer puts its quote controls does not depend on
// the provider.
test.describe("the phone's reply composer's quote controls", () => {
  test.use({ ...PHONE, provider: 'GMAIL' });
  test.beforeEach(({ page }) => loadAppSteadily(page));

  // When this fails, a phone forward's Show forwarded message, or a phone
  // reply's quoted-text button, sits at the bottom of the screen far below the
  // note it belongs to, or tapping it there no longer shows the original.
  for (const [kind, control, action] of [
    ['Forward', 'Show forwarded message', 'AC-089'],
    ['Reply', 'quoted text', 'AC-090'],
  ] as const) {
    test(`a ${kind.toLowerCase()} keeps ${control} right under its note`, async ({
      page,
      mailbox,
    }) => {
      const subject = `Phone ${kind.toLowerCase()} original`;
      await openThread(page, mailbox, subject);
      await page
        .locator('[data-mobile-dock-island]')
        .getByRole('button', { name: kind, exact: true })
        .tap();
      const composer = page.getByRole('dialog', { name: 'Reply composer' });
      const editor = composer.getByRole('textbox', { name: /reference files/ });
      const button = composer.getByRole('button', {
        name: control,
        exact: true,
      });
      const original = editor.getByText(textOf(subject));
      await expect(button).toBeVisible();
      await expect(original).toBeHidden();

      const note = await editor.boundingBox();
      const at = await button.boundingBox();
      if (!note || !at) throw new Error('the note or its control has no box');
      const gap = at.y - (note.y + note.height);
      expect(gap).toBeGreaterThanOrEqual(0);
      // Room for a signature preview between them, not the rest of the screen.
      expect(gap).toBeLessThan(120);

      await button.tap();
      did(action);
      await expect(original).toBeVisible();
    });
  }
});
