import { expect, type Page, test } from '@playwright/test';
import { routeFlagPig } from '../flagpig-fake';

const fixture = '/tests/functional/crm-multi-inbox/index.html';

async function openFixture(
  page: Page,
  flags: { multiInbox: boolean; selective: boolean },
  query = '',
  viewport = { width: 1280, height: 800 }
) {
  page.on('pageerror', (error) => {
    throw error;
  });
  await page.setViewportSize(viewport);
  await page.routeWebSocket('**', (socket) => socket.close());
  await page.route('https://**', (route) => route.abort());
  await page.route('**/__macro_dev/**', (route) => route.abort());
  await routeFlagPig(
    page,
    {
      'enable-crm-multi-inbox': flags.multiInbox,
      'enable-crm-selective-email-contribution': flags.selective,
    },
    { only: true }
  );
  await page.goto(`${fixture}${query}`);
}

test('manages secondary mailboxes, shared inboxes without subtext, and shared-inbox admin removal on desktop', async ({
  page,
}) => {
  await openFixture(page, { multiInbox: true, selective: false });

  await expect(page.getByText('member@example.com').first()).toBeVisible();
  await expect(page.getByText('alt@example.org')).toBeVisible();

  const sharedHeading = page.getByRole('heading', {
    name: 'Shared inboxes',
    exact: true,
  });
  await expect(sharedHeading).toBeVisible();
  // Shared inboxes section header has no subtext paragraph beside the heading.
  const headerParagraphs = sharedHeading.locator('..').locator('p');
  await expect(headerParagraphs).toHaveCount(0);

  // Connected admin can share unenrolled support@example.com; unconnected admin
  // sees only Stop sharing on enrolled ops@example.net.
  const shareSecondary = page.getByRole('button', {
    name: 'Share alt@example.org with CRM',
  });
  await shareSecondary.click();
  await expect(
    page.getByRole('button', { name: 'Stop sharing alt@example.org' })
  ).toBeVisible();

  const shareSupport = page.getByRole('button', {
    name: 'Share support@example.com with CRM',
  });
  await shareSupport.click();
  await expect(
    page.getByRole('button', { name: 'Stop sharing support@example.com' })
  ).toBeVisible();

  // Stopping an enrolled shared inbox offers the admin removal prompt.
  await page
    .getByRole('button', { name: 'Stop sharing ops@example.net' })
    .click();
  await expect(
    page.getByRole('dialog', { name: /ops@example\.net/ })
  ).toBeVisible();
  await page.getByRole('button', { name: 'Cancel' }).click();

  // Shared mailboxes admin section badges promoted shared inboxes.
  await expect(page.getByText('Shared inbox · Shares with CRM')).toBeVisible();

  await expect(page.getByTestId('actions-log')).toContainText(
    'set_consent:link-secondary:true | set_consent:link-shared-candidate:true | set_consent:link-shared-enrolled:false'
  );
});

test('scopes selective rule editing, preview, and history to the chosen mailbox', async ({
  page,
}) => {
  await openFixture(page, { multiInbox: true, selective: true });

  // Overview omits the standalone unlabeled Selected mail section in multi-inbox mode.
  await expect(
    page.getByRole('heading', { name: 'Shared inboxes', exact: true })
  ).toBeVisible();
  await expect(
    page.getByRole('heading', { name: 'Selected mail', exact: true })
  ).toHaveCount(0);

  await page
    .getByRole('button', { name: 'Change sharing for support@example.com' })
    .click();

  await expect(
    page.getByText('Choose what support@example.com contributes.')
  ).toBeVisible();
  await expect(
    page.getByText('This thread in support@example.com')
  ).toBeVisible();

  // History scopes to support@example.com and returns to the mailbox's mode page.
  await page.getByRole('button', { name: 'History' }).click();
  await expect(
    page.getByText(/Changes made to support@example\.com/)
  ).toBeVisible();
  await page
    .getByRole('button', { name: /Sharing options|Back/i })
    .first()
    .click();
  await expect(
    page.getByText('Choose what support@example.com contributes.')
  ).toBeVisible();

  // Editor and preview scope to support@example.com.
  await page.getByRole('button', { name: 'Edit' }).click();
  await expect(
    page.getByText(/Replace sharing rules for support@example\.com/)
  ).toBeVisible();
  await page.getByRole('button', { name: 'Preview counts' }).click();
  await expect(
    page.getByText(
      'Counts for support@example.com only. No email content is shown.'
    )
  ).toBeVisible();

  await expect(page.getByTestId('actions-log')).toContainText(
    'history:link-shared-candidate | preview:link-shared-candidate'
  );
});

test('Rewrite looks threads up in the chosen mailbox and validates against it', async ({
  page,
}) => {
  await openFixture(page, { multiInbox: true, selective: true });
  await page
    .getByRole('button', { name: 'Change sharing for support@example.com' })
    .click();
  await page.getByRole('button', { name: 'Edit' }).click();
  await page.getByRole('button', { name: 'Rewrite', exact: true }).click();
  const instruction = page.getByRole('textbox', {
    name: 'How should Macro change the rules?',
  });
  await instruction.fill('Also share the renewal terms thread');
  await instruction.press('Enter');

  await expect(
    page.getByRole('textbox', { name: 'Sharing rules JSON' })
  ).toHaveValue(/"thread_id": "thread-link-shared-candidate"/);
  await expect(page.getByTestId('actions-log')).toContainText(
    'search:link-shared-candidate | validate:link-shared-candidate'
  );
});

test('keeps already-shared secondary and enrolled shared inboxes stoppable on flag rollback and fits mobile width', async ({
  page,
}) => {
  await openFixture(
    page,
    { multiInbox: false, selective: false },
    '?serverGate=0&preSharedSecondary=1',
    { width: 390, height: 844 }
  );

  // Already-shared secondary and enrolled shared inbox stay visible; unenrolled candidate hides.
  await expect(
    page.getByRole('button', { name: 'Stop sharing alt@example.org' })
  ).toBeVisible();
  await expect(
    page.getByRole('button', { name: 'Stop sharing ops@example.net' })
  ).toBeVisible();
  await expect(page.getByText('support@example.com')).toHaveCount(0);

  // Mobile narrow viewport has no horizontal overflow.
  const overflow = await page.evaluate(
    () => document.documentElement.scrollWidth - window.innerWidth
  );
  expect(overflow).toBeLessThanOrEqual(0);
});
