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
  await page.getByRole('button', { name: 'Edit JSON', exact: true }).click();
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

test('Stop sharing on a list row opens that mailbox’s stopped page and asks about removal there', async ({
  page,
}) => {
  await openFixture(
    page,
    { multiInbox: true, selective: true },
    '?preSharedSecondary=1'
  );
  const stoppedHeading = page.getByRole('heading', {
    name: 'Email sharing stopped',
    exact: true,
  });

  await page
    .getByRole('button', { name: 'Stop sharing alt@example.org' })
    .click();
  await expect(stoppedHeading).toBeVisible();
  await expect(
    page.getByText('alt@example.org no longer contributes email to this team.')
  ).toBeVisible();
  await page.getByRole('button', { name: 'Back to CRM' }).click();
  await expect(stoppedHeading).toHaveCount(0);

  // A shared inbox the admin can stop but not manage asks the admin question
  // over its stopped page, and Cancel returns focus to that page's Back.
  await page
    .getByRole('button', { name: 'Stop sharing ops@example.net' })
    .click();
  const prompt = page.getByRole('dialog', { name: /ops@example\.net/ });
  await expect(prompt).toBeVisible();
  await prompt.getByRole('button', { name: 'Cancel' }).click();
  await expect(prompt).toHaveCount(0);
  await expect(stoppedHeading).toBeVisible();
  await expect(
    page.getByText('ops@example.net no longer contributes email to this team.')
  ).toBeVisible();
  await expect(page.getByRole('button', { name: 'Back to CRM' })).toBeFocused();

  await expect(page.getByTestId('actions-log')).toContainText(
    'set_consent:link-secondary:false | set_consent:link-shared-enrolled:false'
  );
});

test('a row’s View rules button is named for what it shows', async ({
  page,
}) => {
  await openFixture(
    page,
    { multiInbox: true, selective: true },
    '?viewOnly=1',
    { width: 560, height: 800 }
  );

  for (const mailbox of ['alt@example.org', 'support@example.com']) {
    await expect(
      page.getByRole('button', { name: `View rules for ${mailbox}` })
    ).toHaveText('View rules');
    await expect(
      page.getByRole('button', { name: `Change sharing for ${mailbox}` })
    ).toHaveCount(0);
  }
});

test('in Email contribution settings, View rules keeps the read-only page and Change opens the share flow', async ({
  page,
}) => {
  await openFixture(
    page,
    { multiInbox: true, selective: true },
    '?viewOnly=1&changeOpensShare=1',
    { width: 560, height: 800 }
  );
  await page
    .getByRole('button', { name: 'View rules for alt@example.org' })
    .click();
  await expect(
    page.getByRole('dialog', { name: 'Share your email with CRM' })
  ).toHaveCount(0);
  await expect(
    page.getByRole('button', { name: 'View rules for alt@example.org' })
  ).toHaveCount(0);

  await openFixture(
    page,
    { multiInbox: true, selective: true },
    '?preSharedSecondary=1&changeOpensShare=1',
    { width: 560, height: 800 }
  );
  await page
    .getByRole('button', { name: 'Change sharing for alt@example.org' })
    .click();
  await expect(
    page.getByRole('dialog', { name: 'Share your email with CRM' })
  ).toBeVisible();
});

test('in Email contribution settings, leaving the share flow puts focus back on Change and Review leaves both dialogs for the blocked domains', async ({
  page,
}) => {
  await openFixture(
    page,
    { multiInbox: true, selective: true },
    '?preSharedSecondary=1&inDialog=1',
    { width: 900, height: 800 }
  );
  await page
    .getByRole('button', { name: 'Email contribution settings' })
    .click();
  const contribution = page.getByRole('dialog', {
    name: 'Contribute your emails to CRM',
  });
  const share = page.getByRole('dialog', { name: 'Share your email with CRM' });
  const change = contribution.getByRole('button', {
    name: 'Change sharing for alt@example.org',
  });

  await change.click();
  await share.getByRole('button', { name: 'Cancel' }).click();
  await expect(share).toHaveCount(0);
  await expect(change).toBeFocused();

  await change.press('Enter');
  await expect(share).toBeVisible();
  await share.getByRole('button', { name: 'Cancel' }).press('Enter');
  await expect(share).toHaveCount(0);
  await expect(change).toBeFocused();

  await change.click();
  await share.getByRole('button', { name: 'Review' }).click();
  await expect(share).toHaveCount(0);
  await expect(contribution).toHaveCount(0);
  await expect(page.getByTestId('actions-log')).toContainText(
    'open_blocked_domains'
  );
  await expect(
    page.getByRole('textbox', { name: 'Settings blocked domain field' })
  ).toBeFocused();
});

test('Review in the share flow leaves focus on the blocked domains, even where Change stays on the page', async ({
  page,
}) => {
  await openFixture(
    page,
    { multiInbox: true, selective: true },
    '?preSharedSecondary=1&changeOpensShare=1'
  );
  const share = page.getByRole('dialog', { name: 'Share your email with CRM' });
  await page
    .getByRole('button', { name: 'Change sharing for alt@example.org' })
    .click();
  await share.getByRole('button', { name: 'Review' }).click();
  await expect(share).toHaveCount(0);
  await expect(
    page.getByRole('textbox', { name: 'Settings blocked domain field' })
  ).toBeFocused();
});

test.describe('on a phone', () => {
  test.use({
    viewport: { width: 390, height: 844 },
    hasTouch: true,
    isMobile: true,
  });

  test('Review in the share flow closes the share and Email contribution settings sheets before the blocked domains open', async ({
    page,
  }) => {
    await openFixture(
      page,
      { multiInbox: true, selective: true },
      '?preSharedSecondary=1&inDialog=1',
      { width: 390, height: 844 }
    );
    await page
      .getByRole('button', { name: 'Email contribution settings' })
      .tap();
    const contribution = page.getByRole('dialog', {
      name: 'Contribute your emails to CRM',
    });
    const share = page.getByRole('dialog', {
      name: 'Share your email with CRM',
    });
    await contribution
      .getByRole('button', { name: 'Change sharing for alt@example.org' })
      .tap();
    await expect(share).toBeVisible();
    await share.getByRole('button', { name: 'Review' }).tap();
    await expect(share).toHaveCount(0);
    await expect(contribution).toHaveCount(0);
    await expect(page.getByTestId('actions-log')).toContainText(
      'open_blocked_domains'
    );
    await expect(
      page.getByRole('textbox', { name: 'Settings blocked domain field' })
    ).toBeFocused();
  });
});

test('a row stop’s removal count survives opening the stopped page, and Back while it counts drops the question', async ({
  page,
}) => {
  await openFixture(
    page,
    { multiInbox: true, selective: true },
    '?holdCount=1'
  );
  const release = page.getByRole('button', { name: 'Release count' });
  const checking = page.getByText('Checking what only this inbox added…');
  const prompt = page.getByRole('dialog', { name: /ops@example\.net/ });
  const log = page.getByTestId('actions-log');

  await page
    .getByRole('button', { name: 'Stop sharing ops@example.net' })
    .click();
  await expect(checking).toBeVisible();
  await page.getByRole('button', { name: 'Back to CRM' }).click();
  await expect(checking).toHaveCount(0);
  await release.dispatchEvent('click');
  await expect(log).toContainText('counted:link-shared-enrolled');
  await expect(prompt).toHaveCount(0);

  await page.reload();
  await page
    .getByRole('button', { name: 'Stop sharing ops@example.net' })
    .click();
  await expect(checking).toBeVisible();
  await release.dispatchEvent('click');
  await expect(prompt).toBeVisible();
  await prompt.getByRole('button', { name: 'Cancel' }).click();
  await expect(page.getByRole('button', { name: 'Back to CRM' })).toBeFocused();
});

test('a stop that asks nothing leaves focus on the stopped page’s Back, from a row and from the page’s own Stop', async ({
  page,
}) => {
  await openFixture(
    page,
    { multiInbox: true, selective: true },
    '?preSharedSecondary=1'
  );
  const stoppedHeading = page.getByRole('heading', {
    name: 'Email sharing stopped',
    exact: true,
  });
  const back = page.getByRole('button', { name: 'Back to CRM' });

  await page
    .getByRole('button', { name: 'Stop sharing alt@example.org' })
    .press('Enter');
  await expect(stoppedHeading).toBeVisible();
  await expect(back).toBeFocused();

  await page.reload();
  await page
    .getByRole('button', { name: 'Change sharing for alt@example.org' })
    .click();
  await page
    .getByRole('button', { name: 'Stop sharing', exact: true })
    .press('Enter');
  await expect(stoppedHeading).toBeVisible();
  await expect(back).toBeFocused();
  await expect(page.getByTestId('actions-log')).toContainText(
    'set_consent:link-secondary:false'
  );
});

test('a stop that saves after the person moved on leaves their focus where it is', async ({
  page,
}) => {
  await openFixture(
    page,
    { multiInbox: true, selective: true },
    '?preSharedSecondary=1&holdStop=1'
  );
  const elsewhere = page.getByRole('button', { name: 'Refresh lists' });

  await page
    .getByRole('button', { name: 'Stop sharing alt@example.org' })
    .press('Enter');
  await elsewhere.focus();
  await page
    .getByRole('button', { name: 'Release stop' })
    .dispatchEvent('click');
  await expect(
    page.getByRole('heading', { name: 'Email sharing stopped', exact: true })
  ).toBeVisible();
  await page.evaluate(
    () =>
      new Promise<void>((resolve) =>
        requestAnimationFrame(() => requestAnimationFrame(() => resolve()))
      )
  );
  await expect(elsewhere).toBeFocused();
});

test('a row reads Stopping… until its stop is saved, even when the lists refresh first', async ({
  page,
}) => {
  await openFixture(
    page,
    { multiInbox: true, selective: true },
    '?preSharedSecondary=1&holdStop=1'
  );
  const release = page.getByRole('button', { name: 'Release stop' });
  const refresh = page.getByRole('button', { name: 'Refresh lists' });
  const log = page.getByTestId('actions-log');
  const status = page.getByText('Stopping sharing…', { exact: true });
  const stoppedHeading = page.getByRole('heading', {
    name: 'Email sharing stopped',
    exact: true,
  });

  const ownStop = page.getByRole('button', {
    name: 'Stop sharing alt@example.org',
  });
  await ownStop.click();
  await expect(ownStop).toHaveText('Stopping…');
  await refresh.dispatchEvent('click');
  await expect(log).toContainText('refreshed');
  await expect(ownStop).toHaveText('Stopping…');
  await expect(status).toBeVisible();
  await expect(
    page.getByText('Stopping withdraws your email from CRM', { exact: false })
  ).toBeVisible();
  await expect(stoppedHeading).toHaveCount(0);
  await release.dispatchEvent('click');
  await expect(stoppedHeading).toBeVisible();
  await page.getByRole('button', { name: 'Back to CRM' }).click();

  const sharedStop = page.getByRole('button', {
    name: 'Stop sharing ops@example.net',
  });
  await sharedStop.click();
  await expect(sharedStop).toHaveText('Stopping…');
  await refresh.dispatchEvent('click');
  await expect(log).toHaveText(/refreshed.*refreshed/);
  await expect(sharedStop).toHaveText('Stopping…');
  await expect(status).toBeVisible();
  await release.dispatchEvent('click');
  const prompt = page.getByRole('dialog', { name: /ops@example\.net/ });
  await expect(prompt).toBeVisible();
  await prompt.getByRole('button', { name: 'Cancel' }).click();
  await expect(stoppedHeading).toBeVisible();
});

test('without selective sharing, a shared inbox row reads Stopping… until its stop is saved', async ({
  page,
}) => {
  await openFixture(
    page,
    { multiInbox: true, selective: false },
    '?holdStop=1'
  );
  const stop = page.getByRole('button', {
    name: 'Stop sharing ops@example.net',
  });

  await stop.click();
  await expect(stop).toHaveText('Stopping…');
  await page
    .getByRole('button', { name: 'Refresh lists' })
    .dispatchEvent('click');
  await expect(page.getByTestId('actions-log')).toContainText('refreshed');
  await expect(stop).toHaveText('Stopping…');
  await expect(
    page.getByText('Stopping sharing…', { exact: true })
  ).toBeVisible();
  await page
    .getByRole('button', { name: 'Release stop' })
    .dispatchEvent('click');
  const prompt = page.getByRole('dialog', { name: /ops@example\.net/ });
  await expect(prompt).toBeVisible();
  await prompt.getByRole('button', { name: 'Cancel' }).click();
  await expect(stop).toHaveCount(0);
});

test('with a single mailbox row, stopping a shared inbox leaves the primary row as it was', async ({
  page,
}) => {
  await openFixture(
    page,
    { multiInbox: false, selective: true },
    '?holdStop=1'
  );
  const sharedStop = page.getByRole('button', {
    name: 'Stop sharing ops@example.net',
  });
  const primaryStatus = page.getByText('Primary mailbox · Sharing off', {
    exact: true,
  });
  await expect(primaryStatus).toBeVisible();

  await sharedStop.click();
  await expect(sharedStop).toHaveText('Stopping…');
  await expect(primaryStatus).toBeVisible();
  await expect(
    page.getByText('Primary mailbox · Stopping sharing…', { exact: true })
  ).toHaveCount(0);
  await page
    .getByRole('button', { name: 'Release stop' })
    .dispatchEvent('click');
  const prompt = page.getByRole('dialog', { name: /ops@example\.net/ });
  await expect(prompt).toBeVisible();
  await prompt.getByRole('button', { name: 'Cancel' }).click();
});

test('Rewrite looks threads up in the chosen mailbox and validates against it', async ({
  page,
}) => {
  await openFixture(page, { multiInbox: true, selective: true });
  await page
    .getByRole('button', { name: 'Change sharing for support@example.com' })
    .click();
  await page.getByRole('button', { name: 'Edit JSON', exact: true }).click();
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

test("offers no Share on mailboxes whose rules a stop kept, where rules can't be edited", async ({
  page,
}) => {
  await openFixture(page, { multiInbox: true, selective: false }, '?keptOff=1');
  await expect(
    page.getByRole('button', { name: 'Stop sharing ops@example.net' })
  ).toBeVisible();
  await expect(
    page.getByText(
      'Saved rules keep sharing off until rule editing is available',
      { exact: true }
    )
  ).toHaveCount(2);
  for (const mailbox of ['alt@example.org', 'support@example.com']) {
    await expect(
      page.getByRole('button', { name: `Share ${mailbox} with CRM` })
    ).toHaveCount(0);
  }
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
