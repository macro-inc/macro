// The team's CRM on the local stack: a contact's record shows the mail a
// member exchanged with them and starts a message to them, and a domain a
// member excludes stops that mail from being shared with the team.
//
// A test's user owns a team of its own, shares its mailbox with the team's
// CRM, and has one contact, at a company domain no other test writes to.

import type { Page } from '@playwright/test';
import type { CrmCompanyResponse } from '../../src/lib/service-clients/service-storage/generated/schemas/crmCompanyResponse';
import type { CrmContactResponse } from '../../src/lib/service-clients/service-storage/generated/schemas/crmContactResponse';
import { body, loadAppSteadily } from './harness/drafts';
import { expect, type Mailbox, test } from './harness/fixtures';
import { readMailbox } from './harness/journeys';
import { createTeam } from './harness/local-stack';
import { anInbox, PROVIDERS } from './harness/providers';
import { notice } from './harness/send';
import { confirmed, did, saw } from './ledger/record';

const JSON_BODY = { 'content-type': 'application/json' };

type Privacy = {
  enabled: boolean;
  team_domains: string[];
  personal_domains: string[];
};

/** Asks the CRM, in the document storage service, as the signed-in user. */
async function crm<T>(
  mailbox: Mailbox,
  path: string,
  init: { method?: string; body?: unknown } = {}
): Promise<T> {
  const answer = await mailbox.api(`/dss/crm${path}`, {
    method: init.method,
    headers: JSON_BODY,
    body: init.body === undefined ? undefined : JSON.stringify(init.body),
  });
  if (!answer.ok) {
    throw new Error(
      `the CRM answered ${path} with ${answer.status}:\n${await answer.text()}`
    );
  }
  if (answer.status === 204) return undefined as T;
  return (await answer.json()) as T;
}

/**
 * The domain of a company only this test knows. The test's own mailboxes are
 * at a `.test` domain, which the CRM never takes for a company.
 */
function companyDomain(mailbox: Mailbox): string {
  const own = mailbox.stack.address('grace@example.com').split('@')[1];
  return `${own.split('.')[0]}.example.com`;
}
/**
 * The user's team, their mailbox shared with its CRM, and Grace, at a company
 * of her own, as a contact of the team.
 */
async function teamWithContact(mailbox: Mailbox) {
  const team = await createTeam(mailbox.user, 'Analytical Engines');
  const shared = await crm<Privacy>(mailbox, '/email-privacy', {
    method: 'PUT',
    body: {
      action: 'set_consent',
      enabled: true,
      link_id: mailbox.inbox.linkId,
    },
  });
  expect(shared.enabled).toBe(true);
  const domain = companyDomain(mailbox);
  const grace = `grace@${domain}`;
  const contact = await crm<CrmContactResponse>(mailbox, '/contacts', {
    method: 'POST',
    body: { name: 'Grace', email: grace },
  });
  return { team, domain, grace, contact };
}

/** The Emails section of the contact's record. */
async function openEmails(page: Page, mailbox: Mailbox, contactId: string) {
  await mailbox.open(`/app/companies/contact/${contactId}/emails`);
  return page.getByRole('region', { name: 'Emails' });
}

/** The CRM's page of Settings, with the lists of excluded domains. */
async function openPrivacy(page: Page, mailbox: Mailbox) {
  await mailbox.open('/app/mail/~/settings/crm');
  const settings = page.locator('[data-settings-panel]');
  await expect(
    settings.getByText('Blocked domains', { exact: true })
  ).toHaveCount(1);
  const navigation = settings.getByRole('button', {
    name: 'Show navigation',
    exact: true,
  });
  if (await navigation.isVisible()) await navigation.click();
  await settings.getByRole('searchbox').fill('blocked');
  await settings.getByRole('button', { name: /^Blocked domains/ }).click();
  await expect(
    settings.getByRole('button', { name: 'Close navigation backdrop' })
  ).toHaveCount(0);
  await expect(
    settings.locator('[data-settings-target="blocked-domains"]')
  ).toBeFocused();
}

for (const provider of PROVIDERS) {
  test.describe(`the team's CRM and ${anInbox(provider)}`, {
    tag: '@full-stack',
  }, () => {
    test.use({ provider });
    test.beforeEach(({ page }) => loadAppSteadily(page));

    // A refused value must remain editable; a successful save must wait for
    // the server and publish its normalized answer, including removal.
    test('phone edits retain refused input and persist the saved numbers', async ({
      page,
      mailbox,
    }) => {
      const { contact } = await teamWithContact(mailbox);
      await mailbox.open(`/app/companies/contact/${contact.id}`);
      await page
        .getByRole('button', { name: 'Show details', exact: true })
        .click();
      await page
        .getByRole('button', { name: 'Add phone', exact: true })
        .click();
      const input = page.getByRole('textbox', { name: 'Phone', exact: true });
      await input.fill('202 555 0143');
      await page.getByRole('button', { name: 'Save', exact: true }).click();
      await expect(input).toHaveAttribute('aria-invalid', 'true');
      await expect(input).toHaveValue('202 555 0143');
      await expect(page.getByRole('alert')).toBeVisible();

      const sent = Promise.withResolvers<void>();
      const release = Promise.withResolvers<void>();
      const path = `**/crm/contacts/${contact.id}/phones`;
      await page.route(
        path,
        async (route) => {
          sent.resolve();
          await release.promise;
          await route.continue();
        },
        { times: 1 }
      );
      await input.fill('+1 (202) 555-0143');
      await page.getByRole('button', { name: 'Save', exact: true }).click();
      await sent.promise;
      try {
        await expect(input).toBeVisible();
        await expect(input).toHaveAttribute('readonly', '');
      } finally {
        release.resolve();
      }
      const call = page.getByRole('link', {
        name: 'Call +1 202-555-0143',
        exact: true,
      });
      await expect(call).toHaveAttribute('href', 'tel:+12025550143');
      await expect(input).toHaveCount(0);
      expect(
        await crm(mailbox, `/contacts/${contact.id}/phones`)
      ).toMatchObject({
        phones: [{ phone: '+12025550143' }],
      });

      await page
        .getByRole('button', { name: 'Add phone', exact: true })
        .click();
      await input.fill('+1 202 555 0192');
      await page.getByRole('button', { name: 'Save', exact: true }).click();
      const phoneGroup = page.getByRole('group', {
        name: 'Phone',
        exact: true,
      });
      const firstRow = phoneGroup.locator('a[href="tel:+12025550143"]');
      const secondRow = phoneGroup.locator('a[href="tel:+12025550192"]');
      await expect(secondRow).toBeVisible();
      const labelBox = await page
        .getByText('Phone', { exact: true })
        .first()
        .boundingBox();
      const firstBox = await firstRow.boundingBox();
      const secondBox = await secondRow.boundingBox();
      if (!labelBox || !firstBox || !secondBox)
        throw new Error('Phone row elements did not render');
      expect(Math.abs(labelBox.y - firstBox.y)).toBeLessThan(12);
      expect(labelBox.y + labelBox.height).toBeLessThan(secondBox.y + 4);

      await firstRow.hover();
      await page
        .getByRole('button', { name: 'Edit phone', exact: true })
        .first()
        .click();
      await input.fill('+1 202 555 0195');
      await page.getByRole('button', { name: 'Save', exact: true }).click();
      const changed = page.getByRole('link', {
        name: 'Call +1 202-555-0195',
        exact: true,
      });
      await expect(changed).toHaveAttribute('href', 'tel:+12025550195');
      expect(
        await crm(mailbox, `/contacts/${contact.id}/phones`)
      ).toMatchObject({
        phones: [{ phone: '+12025550195' }, { phone: '+12025550192' }],
      });
      await expect(
        phoneGroup.locator('a[href^="tel:"]').nth(0)
      ).toHaveAttribute('href', 'tel:+12025550195');
      await expect(
        phoneGroup.locator('a[href^="tel:"]').nth(1)
      ).toHaveAttribute('href', 'tel:+12025550192');

      await phoneGroup.locator('a[href="tel:+12025550195"]').hover();
      await page
        .getByRole('button', { name: 'Remove phone', exact: true })
        .first()
        .click();
      await expect(changed).toHaveCount(0);
      await phoneGroup.locator('a[href="tel:+12025550192"]').hover();
      await page
        .getByRole('button', { name: 'Remove phone', exact: true })
        .first()
        .click();
      await expect(phoneGroup.locator('a[href^="tel:"]')).toHaveCount(0);
      expect(
        await crm(mailbox, `/contacts/${contact.id}/phones`)
      ).toMatchObject({
        phones: [],
      });
    });

    // New email sends to the contact and lists the sent message on its
    // record. Mail sync must also preserve that contact's identity.
    test('New email reuses the manual contact and shows the sent mail', async ({
      page,
      mailbox,
    }) => {
      const { team, grace, contact } = await teamWithContact(mailbox);
      // Manual creation files this address under its domain's company.
      // Sending must preserve that company and the existing contact.
      expect(contact.companyId).toEqual(expect.any(String));
      expect(contact.companyDomainEmails).toEqual([grace]);
      await mailbox.open(`/app/companies/contact/${contact.id}`);
      await expect(
        page
          .getByRole('heading', { name: 'Grace', exact: true })
          .locator('..')
          .getByText('Team', { exact: true })
      ).toBeVisible();
      const emails = await openEmails(page, mailbox, contact.id);
      await expect(
        emails.getByText('No emails with this contact yet.')
      ).toBeVisible();
      saw('STX-315');

      await emails.getByRole('button', { name: 'New email' }).click();
      did('AX-060');
      // The composer cuts a long address short; the provider has it whole.
      await expect(
        page.getByRole('link', { name: grace.split('.')[0] })
      ).toBeVisible();
      await page.getByPlaceholder(/subject/i).fill('Next steps');
      await body(page).click();
      await page.keyboard.type('Shall we meet on Tuesday?');
      await page.getByRole('button', { name: 'Send email' }).click();
      await expect(notice(page, 'Email sent')).toBeVisible();

      const sent = async () =>
        (await readMailbox(mailbox, mailbox.inbox.email)).filter(
          (message) => message.subject === 'Next steps'
        );
      await expect
        .poll(async () => (await sent()).length, {
          message: 'the provider never received "Next steps"',
          timeout: 30_000,
        })
        .toBe(1);
      expect((await sent())[0].to).toEqual([grace]);

      // Wait for the persisted source independently of which contact was
      // chosen, so the next assertion detects a duplicate as soon as it exists.
      const sources = () =>
        mailbox.stack.sql<{ contact_id: string }>(
          `SELECT s.contact_id FROM crm_contact_sources s
           JOIN crm_contact_emails e ON e.contact_id = s.contact_id
           WHERE s.link_id = '${mailbox.inbox.linkId}' AND e.email = '${grace}'`
        );
      await expect
        .poll(sources, {
          message: 'the sent mail never reached the CRM',
          timeout: 60_000,
        })
        .not.toHaveLength(0);
      const records = await mailbox.stack.sql(
        `SELECT c.id, c.company_id FROM crm_contacts c
         JOIN crm_contact_emails e ON e.contact_id = c.id
         WHERE c.team_id = '${team.id}' AND e.email = '${grace}'`
      );
      expect(records).toEqual([
        { id: contact.id, company_id: contact.companyId },
      ]);
      expect(await sources()).toEqual([{ contact_id: contact.id }]);

      // The sent message is mail with the contact: the record lists it, for
      // the team and for the member whose inbox holds it.
      await mailbox.synced('Next steps');
      const listed = await openEmails(page, mailbox, contact.id);
      await expect(
        listed.getByText('Next steps', { exact: true })
      ).toBeVisible();
      saw('STX-970');
      await listed
        .getByRole('radiogroup', { name: 'Email inboxes' })
        .getByText('Me', { exact: true })
        .click();
      did('AX-321');
      await expect(listed.getByRole('radio', { name: 'Me' })).toBeChecked();
      await expect(
        listed.getByText('Next steps', { exact: true })
      ).toBeVisible();
      await listed
        .getByRole('radiogroup', { name: 'Email importance' })
        .getByText('Signal', { exact: true })
        .click();
      did('AX-320');
      await expect(listed.getByRole('radio', { name: 'Signal' })).toBeChecked();
      await expect(
        listed.getByText('Next steps', { exact: true })
      ).toBeVisible();
      confirmed('F-165');
    });

    test('blocked record status follows changes to the team list', async ({
      page,
      mailbox,
    }) => {
      const { domain: contactDomain } = await teamWithContact(mailbox);
      const domain = `blocked-${contactDomain}`;
      const company = await crm<{ id: string }>(mailbox, '/companies', {
        method: 'POST',
        body: { name: 'Example company', domain },
      });
      const contact = await crm<{ id: string }>(
        mailbox,
        `/companies/${company.id}/contacts`,
        {
          method: 'POST',
          body: {
            name: 'Example contact',
            email: 'person@personal-provider.test',
          },
        }
      );
      await crm(mailbox, `/companies/${company.id}/email-sync`, {
        method: 'PUT',
        body: { email_sync: false },
      });
      expect(
        (await crm<Privacy>(mailbox, '/email-privacy')).team_domains
      ).toEqual([domain]);
      await mailbox.open(`/app/companies/contact/${contact.id}`);
      await expect(
        page.getByText('Email blocked', { exact: true })
      ).toBeVisible();
      await mailbox.open(`/app/companies/company/${company.id}`);
      await page
        .getByRole('button', { name: 'Email blocked', exact: true })
        .click();
      await expect(
        page.getByText('Blocked domains', { exact: true })
      ).toHaveCount(1);
      const addDomain = page.getByLabel('Domain to block for the team');
      await expect(addDomain).toBeFocused();
      await expect(addDomain).toBeInViewport();
      const remove = page.getByRole('button', { name: `Remove ${domain}` });
      await expect(remove).toBeVisible();
      await remove.click();
      await expect(remove).toHaveCount(0);
      await mailbox.open(`/app/companies/company/${company.id}`);
      await expect(
        page.getByRole('heading', { name: 'Example company', exact: true })
      ).toBeVisible();
      await expect(
        page.getByRole('button', { name: 'Email blocked', exact: true })
      ).toHaveCount(0);
      await mailbox.open(`/app/companies/contact/${contact.id}`);
      await expect(
        page.getByRole('heading', { name: 'Example contact', exact: true })
      ).toBeVisible();
      await expect(
        page.getByText('Email blocked', { exact: true })
      ).toHaveCount(0);
    });

    test.describe('on a phone', () => {
      test.use({
        hasTouch: true,
        isMobile: true,
        viewport: { width: 390, height: 844 },
      });

      test('archive cancellation preserves blocked mail and search finds the list', async ({
        page,
        mailbox,
      }) => {
        const { domain: contactDomain } = await teamWithContact(mailbox);
        const domain = `phone-${contactDomain}`;
        const company = await crm<CrmCompanyResponse>(mailbox, '/companies', {
          method: 'POST',
          body: { name: 'Example company', domain },
        });
        await crm(mailbox, `/companies/${company.id}/email-sync`, {
          method: 'PUT',
          body: { email_sync: false },
        });
        await mailbox.open(`/app/companies/company/${company.id}`);
        const blocked = page.getByRole('button', {
          name: 'Email blocked',
          exact: true,
        });
        await expect(blocked).toBeVisible();
        await page.getByRole('button', { name: /^Show details/ }).tap();
        const details = page.getByRole('dialog', {
          name: 'Item details',
          exact: true,
        });
        await expect(details).toBeInViewport({ ratio: 1 });
        await expect(details).not.toHaveAttribute('data-transitioning');
        await details
          .getByRole('button', { name: 'Archive company', exact: true })
          .tap();
        const dialog = page.getByRole('dialog').filter({
          has: page.getByText('Archive company?', { exact: true }),
        });
        await expect(
          dialog.getByText(/team email syncing will be turned off/i)
        ).toBeVisible();
        await dialog.getByRole('button', { name: 'Cancel', exact: true }).tap();
        await expect(dialog).toHaveCount(0);
        const unchanged = await crm<CrmCompanyResponse>(
          mailbox,
          `/companies/${company.id}`
        );
        expect(unchanged.hidden).toBe(false);
        expect(unchanged.emailSync).toBe(false);
        expect(unchanged.emailBlocked).toBe(true);
        expect(
          (await crm<Privacy>(mailbox, '/email-privacy')).team_domains
        ).toEqual([domain]);
        await expect(details).not.toHaveAttribute('data-transitioning');
        // A phone dismisses the details sheet by tapping its backdrop.
        const bounds = await details.boundingBox();
        expect(bounds?.y).toBeGreaterThan(100);
        await page.touchscreen.tap(195, 100);
        await expect(details).toHaveCount(0);
        await blocked.tap();
        const addDomain = page.getByLabel('Domain to block for the team');
        await expect(addDomain).toBeFocused();
        await expect(addDomain).toBeInViewport();
        const settings = page.getByRole('dialog', {
          name: 'Settings',
          exact: true,
        });
        await expect(
          settings.getByLabel('Domain to block for the team')
        ).toBeVisible();
        await expect(settings).not.toHaveAttribute('data-transitioning');
        await settings
          .getByRole('button', { name: 'Back to settings', exact: true })
          .tap();
        await settings
          .getByRole('searchbox', { name: 'Search settings', exact: true })
          .fill('blocked');
        await settings.getByRole('button', { name: /^Blocked domains/ }).tap();
        await expect(
          settings.locator('[data-settings-target="blocked-domains"]')
        ).toBeFocused();
      });

      test('phone label aligns with the first number in the details sheet', async ({
        page,
        mailbox,
      }) => {
        const { contact } = await teamWithContact(mailbox);
        await crm(mailbox, `/contacts/${contact.id}/phones`, {
          method: 'PUT',
          body: { phones: ['+1 202 555 0143', '+1 202 555 0192'] },
        });
        await mailbox.open(`/app/companies/contact/${contact.id}`);
        await page.getByRole('button', { name: /^Show details/ }).tap();
        const details = page.getByRole('dialog', {
          name: 'Item details',
          exact: true,
        });
        await expect(details).toBeInViewport({ ratio: 1 });
        await expect(details).not.toHaveAttribute('data-transitioning');
        const phoneGroup = details.getByRole('group', {
          name: 'Phone',
          exact: true,
        });
        const firstRow = phoneGroup.locator('a[href="tel:+12025550143"]');
        const secondRow = phoneGroup.locator('a[href="tel:+12025550192"]');
        await expect(secondRow).toBeVisible();
        const labelBox = await details
          .getByText('Phone', { exact: true })
          .first()
          .boundingBox();
        const firstBox = await firstRow.boundingBox();
        const secondBox = await secondRow.boundingBox();
        if (!labelBox || !firstBox || !secondBox)
          throw new Error('Phone sheet elements did not render');
        expect(Math.abs(labelBox.y - firstBox.y)).toBeLessThan(12);
        expect(labelBox.y + labelBox.height).toBeLessThan(secondBox.y + 4);
      });
    });

    // When this fails, a domain a member excludes is not kept, or mail with
    // that domain is still shared with the team's CRM.
    test('an excluded domain keeps its mail out of the CRM', async ({
      page,
      mailbox,
    }) => {
      const { team, domain, grace, contact } = await teamWithContact(mailbox);
      await mailbox.deliver({
        from: `Grace <${grace}>`,
        subject: 'Quarterly plan',
        text: 'About the quarter.',
      });
      await mailbox.synced('Quarterly plan');
      const plan = async () =>
        (await openEmails(page, mailbox, contact.id)).getByText(
          'Quarterly plan',
          { exact: true }
        );
      const none = async () =>
        (await openEmails(page, mailbox, contact.id)).getByText(
          'No emails with this contact yet.'
        );
      const teamList = () =>
        mailbox.stack.sql(
          `SELECT domain FROM crm_blocked_domains WHERE team_id = '${team.id}'`
        );
      const ownList = () =>
        mailbox.stack.sql(
          `SELECT domain FROM crm_personal_email_blocklist WHERE team_id = '${team.id}'`
        );
      await expect(await plan()).toBeVisible();

      // For the whole team.
      await openPrivacy(page, mailbox);
      await page.getByLabel('Domain to block for the team').fill(domain);
      await page.getByLabel('Domain to block for the team').press('Enter');
      did('AX-322');
      const remove = page.getByRole('button', { name: `Remove ${domain}` });
      await expect(remove).toBeVisible();
      saw('STX-950');
      expect(await teamList()).toEqual([{ domain }]);
      expect(
        (await crm<Privacy>(mailbox, '/email-privacy')).team_domains
      ).toEqual([domain]);
      await expect(await none()).toBeVisible();

      // Taken back, the mail is shared again.
      await openPrivacy(page, mailbox);
      await remove.click();
      await expect(remove).toHaveCount(0);
      expect(await teamList()).toEqual([]);
      await expect(await plan()).toBeVisible();

      // For the member's own mailbox only.
      await openPrivacy(page, mailbox);
      await page.getByLabel('Domain to block for my emails').fill(domain);
      await page.getByLabel('Domain to block for my emails').press('Enter');
      await expect(remove).toBeVisible();
      expect(await ownList()).toEqual([{ domain }]);
      expect(await teamList()).toEqual([]);
      await expect(await none()).toBeVisible();
      confirmed('F-192');
    });
  });
}
