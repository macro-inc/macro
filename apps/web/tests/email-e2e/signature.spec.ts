// The signature of an inbox in Settings › Email beyond writing one: clearing
// it, choosing whether replies and forwards get it, asking Gmail for the one
// kept there, and giving a send-as alias its own.

import type { Page } from '@playwright/test';
import { body, composeNew, loadAppSteadily } from './harness/drafts';
import { expect, type Mailbox, test } from './harness/fixtures';
import { addMailbox, readMailbox } from './harness/journeys';
import { PROVIDERS } from './harness/providers';
import { injectFault, notice } from './harness/send';
import { confirmed, did, saw } from './ledger/record';

const SETTINGS = '/app/mail/~/settings/email';
const SIGNATURE = '<p><b>Ada</b> at Analytical Engines</p>';
const REPLIES = 'Add to replies & forwards';

type SignatureSettings = {
  signature?: string | null;
  signature_on_replies_forwards?: boolean | null;
  alias_signatures?: { email_address: string; signature: string }[] | null;
};

/** What the email service holds as the settings of the test's inbox. */
async function storedSettings(mailbox: Mailbox): Promise<SignatureSettings> {
  const response = await mailbox.api('/email/email/links');
  const { links } = (await response.json()) as {
    links: { email_address: string; settings?: SignatureSettings }[];
  };
  const own = links.find((link) => link.email_address === mailbox.inbox.email);
  return own?.settings ?? {};
}

/** Writes a signature in Settings and saves it. */
async function writeSignature(page: Page, mailbox: Mailbox): Promise<void> {
  const own = mailbox.inbox.email;
  await page
    .getByRole('tablist', { name: `Signature views for ${own}` })
    .getByRole('tab', { name: 'HTML' })
    .click();
  did('AX-020');
  const save = page.getByRole('button', { name: 'Save signature' });
  // Save can stay disabled when the text is typed as the editor mounts (seen
  // under load), so it is typed until Save takes it.
  await expect(async () => {
    await page
      .getByRole('textbox', { name: `Signature HTML for ${own}` })
      .fill(SIGNATURE);
    await expect(save).toBeEnabled({ timeout: 2_000 });
  }).toPass();
  did('AX-021');
  await save.click();
  did('AX-024');
  await expect(notice(page, 'Signature saved')).toBeVisible();
  saw('STX-015', 'F-148');
  await expect
    .poll(async () => (await storedSettings(mailbox)).signature)
    .toContain('Ada');
}

test.beforeEach(({ page }) => loadAppSteadily(page));

for (const provider of PROVIDERS) {
  const inbox = provider === 'GMAIL' ? 'a Gmail' : 'an Outlook';

  test.describe(`the signature of ${inbox} inbox`, () => {
    test.use({ provider });

    test('clearing the signature removes it from the inbox', async ({
      page,
      mailbox,
    }) => {
      await mailbox.open(SETTINGS);
      const clear = page.getByRole('button', { name: 'Clear signature' });
      await expect(clear).toBeDisabled();
      await writeSignature(page, mailbox);

      await clear.click();
      did('AX-025');
      await expect(notice(page, 'Signature removed')).toBeVisible();
      saw('STX-015', 'F-150');
      await expect(clear).toBeDisabled();
      await expect
        .poll(async () => (await storedSettings(mailbox)).signature ?? '')
        .toBe('');
      confirmed('F-150');
    });

    test('the switch decides whether replies and forwards get the signature', async ({
      page,
      mailbox,
    }) => {
      await mailbox.open(SETTINGS);
      await writeSignature(page, mailbox);
      const replies = page.getByRole('switch', { name: REPLIES });
      await expect(replies).not.toBeChecked();
      expect(
        (await storedSettings(mailbox)).signature_on_replies_forwards ?? false
      ).toBe(false);

      // The switch's input is hidden under its track: the click goes there.
      await replies.locator('xpath=following-sibling::div[1]').click();
      did('AX-027');
      await expect(replies).toBeChecked();
      saw('STX-966');
      await expect
        .poll(
          async () =>
            (await storedSettings(mailbox)).signature_on_replies_forwards
        )
        .toBe(true);
      confirmed('F-152');

      await replies.locator('xpath=following-sibling::div[1]').click();
      did('AX-027');
      await expect(replies).not.toBeChecked();
      await expect
        .poll(
          async () =>
            (await storedSettings(mailbox)).signature_on_replies_forwards
        )
        .toBe(false);
    });
  });
}

test.describe('the signature Gmail keeps', () => {
  test.use({ provider: 'GMAIL' });

  // When this fails, the signature someone wrote in Gmail is not brought
  // over: Import from Gmail saves nothing, or not what Gmail holds.
  test('importing brings over the signature Gmail holds for the inbox', async ({
    page,
    mailbox,
  }) => {
    const work = 'work@example.com';
    const held = '<div>Grace Hopper<br>Rear Admiral</div>';
    const added = await fetch(
      `${mailbox.stack.info.gmailUrl}/_emulator/mailboxes`,
      {
        method: 'POST',
        headers: { 'content-type': 'application/json' },
        body: JSON.stringify({ email: work, signature: held }),
      }
    );
    expect(added.ok, await added.text()).toBe(true);
    await mailbox.stack.link(mailbox.user, 'GMAIL', work);
    const stored = async () => {
      const response = await mailbox.api('/email/email/links');
      const { links } = (await response.json()) as {
        links: { email_address: string; settings?: SignatureSettings }[];
      };
      return (
        links.find((link) => link.email_address === work)?.settings
          ?.signature ?? ''
      );
    };
    expect(await stored()).toBe('');

    await mailbox.open(SETTINGS);
    // Each inbox has its own Import button, just above its signature.
    await page
      .getByRole('tablist', { name: `Signature views for ${work}` })
      .locator(
        'xpath=preceding::button[normalize-space()="Import from Gmail"][1]'
      )
      .click();
    did('AX-026');
    // No notice: the imported signature showing in its editor is the answer.
    await expect(page.getByText('Rear Admiral').first()).toBeVisible();
    saw('STX-016');
    await expect.poll(stored).toContain('Grace Hopper');
    await expect.poll(stored).toContain('Rear Admiral');
    confirmed('F-151');
  });

  test('importing says when Gmail has no signature and when Gmail fails', async ({
    page,
    mailbox,
  }) => {
    await mailbox.open(SETTINGS);
    const importing = page.getByRole('button', { name: 'Import from Gmail' });
    await importing.click();
    did('AX-026');
    await expect(notice(page, 'No signature found in Gmail')).toBeVisible();
    saw('STX-016');
    expect((await storedSettings(mailbox)).signature ?? '').toBe('');

    await injectFault(mailbox, {
      route: 'settings.sendAs.list',
      error: 'forbidden',
    });
    await importing.click();
    did('AX-026');
    await expect(
      notice(page, 'Failed to import signature. Please try again.')
    ).toBeVisible();
    saw('STX-016');
  });
});

test.describe('the signature of a send-as alias', () => {
  test.use({ provider: 'GMAIL' });

  // When this fails, an alias can't be given its own signature in Settings,
  // the composer keeps the inbox's signature after From changes to the alias
  // (or loses the typed message), or the email goes out with the inbox's
  // signature instead of the alias's.
  test('mail sent from an alias carries the signature written for it', async ({
    page,
    mailbox,
  }) => {
    const work = 'work@example.com';
    const sales = 'sales@example.com';
    const support = 'support@example.com';
    const created = await fetch(
      `${mailbox.stack.info.gmailUrl}/_emulator/mailboxes`,
      {
        method: 'POST',
        headers: { 'content-type': 'application/json' },
        body: JSON.stringify({
          email: work,
          send_as: [{ email: sales }, { email: support }],
        }),
      }
    );
    expect(created.ok, await created.text()).toBe(true);
    const linked = await mailbox.stack.link(mailbox.user, 'GMAIL', work);
    const inboxSignature = await mailbox.api('/email/email/settings', {
      method: 'PATCH',
      headers: {
        'content-type': 'application/json',
        'x-email-link-id': linked.linkId,
      },
      body: JSON.stringify({ settings: { signature: '<p>Work desk</p>' } }),
    });
    expect(inboxSignature.ok).toBe(true);
    const grace = await addMailbox(mailbox, 'grace@example.com');
    const storedAlias = async () => {
      const response = await mailbox.api('/email/email/links');
      const { links } = (await response.json()) as {
        links: { email_address: string; settings?: SignatureSettings }[];
      };
      return (
        links
          .find((link) => link.email_address === work)
          ?.settings?.alias_signatures?.find(
            (alias) => alias.email_address === sales
          )?.signature ?? ''
      );
    };

    await mailbox.open(SETTINGS);
    const views = page.getByRole('tablist', {
      name: `Signature views for ${sales}`,
    });
    await expect(views).toBeVisible();
    await expect(
      page.getByRole('tablist', { name: `Signature views for ${support}` })
    ).toBeVisible();
    await expect(
      page
        .getByText('Replaces the inbox signature on emails from this address.')
        .first()
    ).toBeVisible();
    saw('STX-980');
    await views.getByRole('tab', { name: 'HTML' }).click();
    did('AX-020');
    const save = views.locator(
      'xpath=following::button[normalize-space()="Save signature"][1]'
    );
    await expect(async () => {
      await page
        .getByRole('textbox', { name: `Signature HTML for ${sales}` })
        .fill('<p>Sales desk</p>');
      await expect(save).toBeEnabled({ timeout: 2_000 });
    }).toPass();
    did('AX-021');
    await save.click();
    did('AX-024');
    await expect(notice(page, 'Signature saved')).toBeVisible();
    saw('STX-015', 'F-148');
    await expect.poll(storedAlias).toContain('Sales desk');
    // Kept in the run's report for review of the layout.
    await views.scrollIntoViewIfNeeded();
    await test.info().attach('alias-signature-settings.png', {
      body: await page.screenshot(),
      contentType: 'image/png',
    });

    await composeNew(page, mailbox, {
      to: grace,
      subject: 'Price list',
      body: 'Prices are attached.',
    });
    const chooseFrom = async (
      address: string,
      fn: Parameters<typeof did>[1]
    ) => {
      await page.getByRole('button', { name: 'From address' }).click();
      await page.getByRole('menuitem').filter({ hasText: address }).click();
      did('AC-313', fn);
      await expect(
        page.getByRole('button', { name: 'From address' })
      ).toContainText(address);
      // A From in another inbox moves the draft there; the composer ignores
      // a second pick, and holds Send, until the move is done.
      await expect(
        page.getByRole('button', { name: 'Send email' })
      ).toBeEnabled();
    };
    const signatureBar = page.getByRole('button', {
      name: 'Signature',
      exact: true,
    });
    const preview = page.getByRole('region', { name: 'Signature preview' });

    // An alias without its own signature sends the inbox's.
    await chooseFrom(support, 'F-100');
    await signatureBar.click();
    did('AC-068');
    await expect(preview).toContainText('Work desk');
    saw('STC-092');

    await chooseFrom(sales, 'F-138');
    if ((await signatureBar.getAttribute('aria-expanded')) !== 'true')
      await signatureBar.click();
    await expect(preview).toContainText('Sales desk');
    await expect(preview).not.toContainText('Work desk');
    saw('STC-092');
    await expect(body(page)).toHaveText('Prices are attached.');
    await test.info().attach('alias-signature-composer.png', {
      body: await page.screenshot(),
      contentType: 'image/png',
    });
    await page.getByRole('button', { name: 'Send email' }).click();
    did('AC-057');
    await expect(notice(page, 'Email sent')).toBeVisible();

    await expect
      .poll(async () => (await readMailbox(mailbox, grace)).length, {
        message: `${grace} never got the message`,
      })
      .toBe(1);
    const [received] = await readMailbox(mailbox, grace);
    expect(received.html).toContain('Prices are attached.');
    expect(received.html).toContain('Sales desk');
    expect(received.html).not.toContain('Work desk');
    confirmed('F-107');
  });
});
