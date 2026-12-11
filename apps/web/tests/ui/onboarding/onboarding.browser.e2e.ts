import { expect, type Page, test } from '@playwright/test';
import { fixtureConnectorIcon } from '../../../src/features/onboarding/tests/connector-icons';
import {
  accentSwatch,
  expectLanded,
  fakeEvents,
  fakeWorld,
  heading,
  openFixture,
} from './fixture-page';

test('a new user signs up, connects everything, and starts the trial', async ({
  page,
}) => {
  await openFixture(page, '/?view=signup', { viewer: null });

  await expect(heading(page, 'Create your workspace')).toBeVisible();
  await accentSwatch(page, 'Coral').click();
  await expect(page.getByRole('radio', { name: 'Coral' })).toBeChecked();
  await page.getByRole('button', { name: 'Get started' }).click();
  await expect(
    heading(page, 'Which features do you want to try first?')
  ).toBeVisible();
  await page.getByRole('button', { name: 'Continue' }).click();
  await expect(
    heading(page, 'A workspace built to earn your trust.')
  ).toBeVisible();
  await page.getByRole('button', { name: 'Continue' }).click();

  // Google sign-up leaves the page; the account exists when it returns.
  await page.getByRole('button', { name: 'Continue with Google' }).click();
  await expect(heading(page, /Connect your work/)).toBeVisible();
  expect((await fakeWorld(page)).accent).toBe('#f77d67');

  // Inbox OAuth is a full-page round-trip back into the same step.
  await page.getByRole('button', { name: 'Connect work email' }).click();
  await expect(page.getByText('ada@acme.com')).toBeVisible();
  await page.getByRole('button', { name: 'Continue' }).click();

  await expect(heading(page, /Add your personal/)).toBeVisible();
  await page.getByRole('button', { name: 'Skip for now' }).click();

  await expect(heading(page, 'Connect your tools.')).toBeVisible();
  await page.getByLabel('Search integrations and MCPs').fill('lin');
  await expect(page.getByRole('button', { name: /Notion/ })).toHaveCount(0);
  await page.getByRole('button', { name: 'Connect Linear' }).click();
  await expect(
    page.getByRole('button', { name: 'Connected to Linear' })
  ).toBeVisible();
  await page.getByRole('button', { name: 'Continue' }).click();

  await expect(heading(page, 'Built for teams.')).toBeVisible();
  await expect(page.locator('#team-name')).toHaveValue('Acme');
  await expect(page.getByLabel('Teammate 1 email')).toHaveValue(
    'grace@acme.com'
  );
  await page.getByRole('button', { name: 'Create team & invite 2' }).click();
  await expect(page.getByText("You're on Acme")).toBeVisible();
  await page.getByRole('button', { name: 'Copy invite link' }).click();
  await expect
    .poll(async () => (await fakeEvents(page)).map((e) => e.data))
    .toContainEqual({ action: 'invite_link_copied' });
  await page.getByRole('button', { name: 'Continue' }).click();

  await expect(heading(page, 'Free Claude & GPT for 30 days.')).toBeVisible();
  await expect(page.getByRole('textbox')).toHaveCount(0);
  await page.getByRole('button', { name: 'Start 30 day trial' }).click();

  // Stripe returns on the success leg; the flow waits for the webhook's license.
  await expectLanded(page, 'Entered Macro at /home');
  const world = await fakeWorld(page);
  expect(world.viewer).toMatchObject({
    tutorialComplete: true,
    licensed: true,
  });
  // The team the viewer created is their own.
  expect(world.teams).toEqual([{ name: 'Acme', ownerId: world.viewer?.id }]);
  expect(world.connectors).toEqual([{ slug: 'linear', status: 'connected' }]);
});

test('a deep link survives the inbox OAuth round-trip', async ({ page }) => {
  await openFixture(page, '/?view=flow&next=/channel/launch');
  await page.getByRole('button', { name: 'Get started' }).click();
  await page.getByRole('button', { name: 'Continue' }).click();
  await page.getByRole('button', { name: 'Continue' }).click();

  await page.getByRole('button', { name: 'Connect work email' }).click();
  await expect(page.getByText('ada@acme.com')).toBeVisible();
  expect(new URL(page.url()).searchParams.get('next')).toBeNull();

  await page.getByRole('button', { name: 'Continue' }).click();
  await page.getByRole('button', { name: 'Skip for now' }).click();
  await page.getByRole('button', { name: 'Continue' }).click();
  // A work domain must create its team; there is no Skip on this step.
  await page.getByRole('button', { name: 'Create team & invite 2' }).click();
  await page.getByRole('button', { name: 'Continue' }).click();
  await page.getByRole('button', { name: 'Continue with Free' }).last().click();

  await expectLanded(page, 'Entered Macro at /channel/launch');
});

test('an email link opens the dropped step and a new session keeps later progress', async ({
  page,
}) => {
  await openFixture(page, '/?view=flow&step=plan', {
    emailAccounts: [
      {
        address: 'ada@acme.com',
        isPrimary: true,
        ownerId: 'macro|ada@acme.com',
      },
    ],
  });
  await expect(heading(page, 'Free Claude & GPT for 30 days.')).toBeVisible();
  await expect(
    page.getByRole('button', { name: 'Start 30 day trial' })
  ).toBeVisible();
  expect(await fakeEvents(page)).toContainEqual({
    event: 'onboarding_v4_started',
    data: { signup_method: 'google', entry_step: 'plan' },
  });

  await page.getByRole('button', { name: 'Back to previous step' }).click();
  await expect(heading(page, 'Built for teams.')).toBeVisible();
  await page.evaluate(() => sessionStorage.clear());
  await page.goto('/?view=flow');
  await expect(heading(page, 'Built for teams.')).toBeVisible();
});

test('a work-email link shows the inbox that is already connected', async ({
  page,
}) => {
  await openFixture(page, '/?view=flow&step=work', {
    emailAccounts: [
      {
        address: 'ada@acme.com',
        isPrimary: true,
        ownerId: 'macro|ada@acme.com',
      },
    ],
  });
  await expect(heading(page, /Connect your work/)).toBeVisible();
  await expect(page.getByText('Work email connected')).toBeVisible();
  await expect(page.getByText('ada@acme.com')).toBeVisible();
});

test('an unknown step link starts at welcome', async ({ page }) => {
  await openFixture(page, '/?view=flow&step=not-a-step');
  await expect(heading(page, 'Create your workspace')).toBeVisible();
});

// Screenshots for the change's proof page, when PROOF_DIR is set.
async function proofShot(page: Page, name: string) {
  const directory = process.env.PROOF_DIR;
  if (!directory) return;
  await page.evaluate(() => document.fonts.ready);
  await page.screenshot({
    animations: 'disabled',
    path: `${directory}/${name}.png`,
  });
}

/** Every page heading the document shows from its first load on. */
async function recordHeadings(page: Page) {
  await page.addInitScript(() => {
    const seen: string[] = [];
    Object.assign(window, { seenHeadings: seen });
    new MutationObserver(() => {
      for (const element of document.querySelectorAll('h1')) {
        const text = element.textContent?.trim();
        if (text && !seen.includes(text)) seen.push(text);
      }
    }).observe(document, {
      childList: true,
      subtree: true,
      characterData: true,
    });
  });
  return () =>
    page.evaluate(
      () => (window as unknown as { seenHeadings: string[] }).seenHeadings
    );
}

test('someone who joined a team is welcomed to it, never to workspace creation', async ({
  page,
}) => {
  const seenHeadings = await recordHeadings(page);
  // The team list arrives after the rest of the flow, as a fresh read does.
  await openFixture(page, '/?view=flow&teamsLatency=800', {
    teams: [{ name: 'Northwind', ownerId: 'macro|owner@example.com' }],
  });

  await expect(heading(page, 'Welcome to Northwind')).toBeVisible();
  await expect(
    page.getByText(
      'Choose your accent color. You’ll connect your accounts and tools next.'
    )
  ).toBeVisible();
  await expect(page.getByText(/invite teammates/)).toHaveCount(0);
  expect(await seenHeadings()).toEqual(['Welcome to Northwind']);
  await proofShot(page, 'teammate-welcome-desktop');
  await page.setViewportSize({ width: 390, height: 844 });
  await proofShot(page, 'teammate-welcome-phone');

  await page.getByRole('button', { name: 'Get started' }).click();
  await expect(
    heading(page, 'Which features do you want to try first?')
  ).toBeVisible();
});

test('a long team name wraps inside a phone screen', async ({ page }) => {
  const name = 'Northwindtradingcompanyinternational';
  await page.setViewportSize({ width: 390, height: 844 });
  await openFixture(page, '/?view=flow', {
    teams: [{ name, ownerId: 'macro|owner@example.com' }],
  });
  const welcome = heading(page, `Welcome to ${name}`);
  await expect(welcome).toBeVisible();
  const fit = await welcome.evaluate((element) => {
    const box = element.getBoundingClientRect();
    return {
      overflows: element.scrollWidth > element.clientWidth,
      left: box.left,
      right: box.right,
      viewport: window.innerWidth,
    };
  });
  expect(fit.overflows).toBe(false);
  expect(fit.left).toBeGreaterThanOrEqual(0);
  expect(fit.right).toBeLessThanOrEqual(fit.viewport);
  await proofShot(page, 'teammate-long-name-phone');
});

test('a team list that cannot be read promises neither a team nor a workspace', async ({
  page,
}) => {
  const seenHeadings = await recordHeadings(page);
  // Offline, or the read failed: the viewer may have joined a team.
  await openFixture(page, '/?view=flow&teamsLatency=800', {
    teams: [{ name: 'Northwind', ownerId: 'macro|owner@example.com' }],
    failures: { teams: 'Offline' },
  });
  await expect(heading(page, 'Welcome to Macro')).toBeVisible();
  await expect(
    page.getByText(
      'Choose your accent color. You’ll connect your accounts and tools next.'
    )
  ).toBeVisible();
  expect(await seenHeadings()).toEqual(['Welcome to Macro']);
  await proofShot(page, 'unread-teams-welcome-desktop');
});

test('a new user without a team still creates a workspace', async ({
  page,
}) => {
  await openFixture(page, '/?view=flow&teamsLatency=800');
  await expect(heading(page, 'Create your workspace')).toBeVisible();
  await expect(
    page.getByText(
      'Choose your workspace color. You’ll connect accounts and invite teammates next.'
    )
  ).toBeVisible();
  await proofShot(page, 'new-user-welcome-desktop');
});

test('Free, Pro, Business, and Max appear below the unchanged trial offer', async ({
  page,
}) => {
  await openFixture(page, '/?view=flow&next=/md/notes');
  await page.evaluate(() => {
    localStorage.setItem(
      'onboarding-flow-step',
      JSON.stringify({ user: 'macro|ada@acme.com', step: 'plan' })
    );
  });
  await page.reload();

  await expect(heading(page, 'Free Claude & GPT for 30 days.')).toBeVisible();
  await expect(
    page.getByRole('button', { name: 'Start 30 day trial' })
  ).toBeInViewport();
  const comparison = page.getByRole('table', {
    name: 'Compare Free, Pro, Business, and Max plans',
  });
  await expect(comparison).not.toBeInViewport();
  await page.getByRole('button', { name: 'See more' }).click();
  await expect(comparison).toBeInViewport();
  for (const name of ['Free', 'Pro', 'Business', 'Max']) {
    await expect(
      comparison.getByRole('columnheader', { name: new RegExp(`^${name}`) })
    ).toBeVisible();
  }
  await expect(comparison).toContainText('10× usage');
  await expect(comparison).not.toContainText('at cost');
  await page.getByRole('button', { name: 'Continue with Pro' }).click();
  await expect(
    page.getByRole('button', { name: 'Start 30 day trial' })
  ).toBeInViewport();
  await page.setViewportSize({ width: 390, height: 844 });
  await page.getByRole('button', { name: 'See more' }).click();
  expect(
    await page.evaluate(
      () => document.documentElement.scrollWidth <= window.innerWidth
    )
  ).toBe(true);
  await page.getByRole('button', { name: 'Continue with Free' }).last().click();

  await expectLanded(page, 'Entered Macro at /md/notes');
  expect(await fakeEvents(page)).toContainEqual({
    event: 'onboarding_v4_completed',
    data: expect.objectContaining({ plan: 'free' }),
  });
});

test('Max checkout returns with a licensed account and no trial', async ({
  page,
}) => {
  await openFixture(page, '/?view=flow');
  await page.evaluate(() => {
    localStorage.setItem(
      'onboarding-flow-step',
      JSON.stringify({ user: 'macro|ada@acme.com', step: 'plan' })
    );
  });
  await page.reload();
  await page.getByRole('button', { name: 'Continue with Max' }).click();
  await expect(
    page.getByRole('dialog', { name: 'Choose billing cycle for Max' })
  ).toBeVisible();
  await expect(
    page.getByRole('radio', { name: /Billed annually/ })
  ).toBeChecked();
  await page.getByRole('button', { name: 'Continue to checkout' }).click();
  await expectLanded(page, 'Entered Macro at /home');
  expect((await fakeWorld(page)).viewer).toMatchObject({
    tutorialComplete: true,
    licensed: true,
  });
  expect(await fakeEvents(page)).toContainEqual({
    event: 'onboarding_v4_completed',
    data: expect.objectContaining({ plan: 'max' }),
  });
});

test('cancelling checkout returns to a retryable trial offer', async ({
  page,
}) => {
  await openFixture(page, '/?view=flow', { checkoutOutcome: 'cancel' });
  await page.evaluate(() => {
    localStorage.setItem(
      'onboarding-flow-step',
      JSON.stringify({ user: 'macro|ada@acme.com', step: 'plan' })
    );
  });
  await page.reload();
  await page.getByRole('button', { name: 'Start 30 day trial' }).click();

  await expect(page).toHaveURL(/subscriptionCancel=true/);
  await expect(
    page.getByRole('button', { name: 'Start 30 day trial' })
  ).toBeEnabled();
  expect((await fakeWorld(page)).viewer?.tutorialComplete).toBe(false);
});

test('an ineligible trial explains itself instead of charging', async ({
  page,
}) => {
  const message =
    'The 30-day trial is only available for your first Premium subscription';
  await openFixture(page, '/?view=flow', { failures: { checkout: message } });
  await page.evaluate(() => {
    localStorage.setItem(
      'onboarding-flow-step',
      JSON.stringify({ user: 'macro|ada@acme.com', step: 'plan' })
    );
  });
  await page.reload();
  await page.getByRole('button', { name: 'Start 30 day trial' }).click();

  await expect(page.getByRole('status', { name: 'Notifications' })).toHaveText(
    'The 30-day trial is only available for your first Pro subscription'
  );
  await expect(
    page.getByRole('button', { name: 'Start 30 day trial' })
  ).toBeEnabled();
  await expect(page).not.toHaveURL(/subscription/);
});

test('an invite’s free months replace the trial and keep its promotion', async ({
  page,
}) => {
  await openFixture(page, '/?view=flow', {
    inviteOffer: {
      firstName: 'Ada',
      freeMonths: 3,
      linkId: 'link-1',
      promoCode: 'ADA3',
      redeemedAt: '2026-10-01T00:00:00Z',
    },
  });
  await page.evaluate(() => {
    localStorage.setItem(
      'onboarding-flow-step',
      JSON.stringify({ user: 'macro|ada@acme.com', step: 'plan' })
    );
  });
  await page.reload();
  await expect(
    page.getByRole('button', { name: 'Start 30 day trial' })
  ).toHaveCount(0);
  await page.getByRole('button', { name: 'Claim your free months' }).click();
  await expectLanded(page, 'Entered Macro at /home');
  expect((await fakeWorld(page)).viewer?.licensed).toBe(true);
});

test('an existing team member just confirms and starts on Free', async ({
  page,
}) => {
  await openFixture(page, '/?view=flow', {
    teams: [{ name: 'Acme', ownerId: 'macro|owner@example.com' }],
  });
  await page.evaluate(() => {
    localStorage.setItem(
      'onboarding-flow-step',
      JSON.stringify({ user: 'macro|ada@acme.com', step: 'team' })
    );
  });
  await page.reload();
  await expect(page.getByText("You're on Acme")).toBeVisible();
  await page.getByRole('button', { name: 'Continue' }).click();
  // Only the team's owner buys a plan, for the whole team.
  await expectLanded(page, 'Entered Macro at /home');
  const world = await fakeWorld(page);
  expect(world.record.status).toBe('completed');
  expect(world.viewer?.licensed).toBe(false);
});

test('a personal address refers friends instead of creating a team', async ({
  page,
}) => {
  await openFixture(page, '/?view=flow', {
    record: { status: 'active', suggestedTeamDomain: undefined },
  });
  await page.evaluate(() => {
    localStorage.setItem(
      'onboarding-flow-step',
      JSON.stringify({ user: 'macro|ada@acme.com', step: 'team' })
    );
  });
  await page.reload();
  await expect(heading(page, 'Invite friends.')).toBeVisible();
  await expect(page.getByText('Workspace name')).toHaveCount(0);
  await page.getByRole('button', { name: 'Copy referral link' }).click();
  await page.getByLabel('Friend 1 email').fill('grace@example.com');
  await page.getByRole('button', { name: 'Send 1 invite' }).click();
  await expect(heading(page, 'Free Claude & GPT for 30 days.')).toBeVisible();
  const world = await fakeWorld(page);
  expect(world.teams).toEqual([]);
  expect((await fakeEvents(page)).map((e) => e.data)).toEqual(
    expect.arrayContaining([
      { action: 'referral_link_copied' },
      { action: 'referrals_sent', invites_sent: 1 },
    ])
  );
});

test('staff can bypass onboarding from any step', async ({ page }) => {
  await openFixture(page, '/?view=flow', {
    viewer: {
      id: 'macro|wolf@macro.com',
      email: 'wolf@macro.com',
      tutorialComplete: false,
      licensed: false,
    },
  });
  await expect(heading(page, 'Create your workspace')).toBeVisible();
  await page.getByRole('button', { name: 'Bypass' }).click();
  await expectLanded(page, 'Entered Macro at /home');
  expect((await fakeWorld(page)).record.status).toBe('completed');
});

test('a finished user is sent straight into the app', async ({ page }) => {
  await openFixture(page, '/?view=flow&next=/md/doc', {
    viewer: {
      id: 'macro|ada@acme.com',
      email: 'ada@acme.com',
      tutorialComplete: true,
      licensed: false,
    },
  });
  await expectLanded(page, 'Entered Macro at /md/doc');
});

test.describe('with motion', () => {
  test.use({ contextOptions: { reducedMotion: 'no-preference' } });

  test('a click lands as soon as the next slide appears, not after its animation', async ({
    page,
  }) => {
    await openFixture(page, '/?view=signup', { viewer: null });
    const steps: [string, string | RegExp][] = [
      ['Get started', 'Which features do you want to try first?'],
      ['Continue', 'A workspace built to earn your trust.'],
      ['Continue', /Continue with your work/],
    ];
    await expect(heading(page, 'Create your workspace')).toBeVisible();
    for (const [button, next] of steps) {
      // A person clicks once the slide is visible, well before its flight ends.
      await page.waitForTimeout(400);
      const box = await page
        .getByRole('button', { name: button })
        .last()
        .boundingBox();
      if (!box) throw new Error(`${button} is not on screen`);
      await page.mouse.click(box.x + box.width / 2, box.y + box.height / 2);
      await expect(heading(page, next)).toBeVisible({ timeout: 1_000 });
    }
  });

  test('the story handoffs finish and leave the next step interactive', async ({
    page,
  }) => {
    await openFixture(page, '/?view=flow');
    await page.getByRole('button', { name: 'Get started' }).click();
    await expect(
      heading(page, 'Which features do you want to try first?')
    ).toBeVisible();
    await page.getByRole('button', { name: 'Continue' }).click();
    await expect(
      heading(page, 'A workspace built to earn your trust.')
    ).toBeVisible();
    await page.getByRole('button', { name: 'Continue' }).click();
    await expect(
      page.getByRole('button', { name: 'Connect work email' })
    ).toBeEnabled();
    await expect(page.locator('[inert]')).toHaveCount(0);
  });
});

test.describe('on a phone-sized screen', () => {
  test.use({ viewport: { width: 390, height: 780 }, hasTouch: true });

  test('the steps fit without horizontal scrolling', async ({ page }) => {
    await openFixture(page, '/?view=flow');
    for (const next of ['Get started', 'Continue', 'Continue']) {
      const overflow = await page.evaluate(
        () => document.documentElement.scrollWidth - window.innerWidth
      );
      expect(overflow).toBeLessThanOrEqual(0);
      await page.getByRole('button', { name: next }).click();
    }
    await expect(heading(page, /Connect your work/)).toBeVisible();
  });
});

for (const width of [1440, 390]) {
  for (const theme of ['cream', 'dark'] as const) {
    test(`${theme} onboarding stays readable across all steps at ${width}px`, async ({
      page,
    }) => {
      await page.setViewportSize({ width, height: 900 });
      await openFixture(page, `/?view=flow&theme=${theme}`);
      const background =
        theme === 'cream' ? 'rgb(245, 241, 232)' : 'rgb(0, 0, 0)';
      const ink = theme === 'cream' ? 'rgb(0, 0, 0)' : 'rgb(255, 255, 255)';
      for (const step of [
        'welcome',
        'vision',
        'security',
        'work',
        'personal',
        'tools',
        'team',
        'plan',
      ]) {
        await page.evaluate((step) => {
          localStorage.setItem(
            'onboarding-flow-step',
            JSON.stringify({ user: 'macro|ada@acme.com', step })
          );
        }, step);
        await page.reload();
        await expect(page.locator('.onboarding-flow')).toHaveCSS(
          'background-color',
          background
        );
        await expect(page.getByRole('heading', { level: 1 })).toBeVisible();
        await expect(page.getByRole('heading', { level: 1 })).toHaveCSS(
          'color',
          ink
        );
        expect(
          await page.evaluate(
            () => document.documentElement.scrollWidth <= innerWidth
          )
        ).toBe(true);
      }
      // The explicit palette also survives a simulated Google redirect that drops query params.
      await page.evaluate(() =>
        localStorage.setItem(
          'onboarding-flow-step',
          JSON.stringify({ user: 'macro|ada@acme.com', step: 'work' })
        )
      );
      await page.reload();
      await page.getByRole('button', { name: 'Connect work email' }).click();
      await expect(page.getByText('ada@acme.com')).toBeVisible();
      await expect(page.locator('.onboarding-flow')).toHaveCSS(
        'background-color',
        background
      );
    });
  }
}

test('system theme changes keep the current onboarding step and selected accent', async ({
  page,
}) => {
  await page.emulateMedia({ colorScheme: 'dark' });
  await openFixture(page, '/?view=flow');
  await accentSwatch(page, 'Coral').click();
  await page.getByRole('button', { name: 'Get started' }).click();
  await page.emulateMedia({ colorScheme: 'light' });
  await expect(
    heading(page, 'Which features do you want to try first?')
  ).toBeVisible();
  await expect(page.locator('.onboarding-flow')).toHaveCSS(
    'background-color',
    'rgb(245, 241, 232)'
  );
  expect((await fakeWorld(page)).accent).toBe('#f77d67');
  await page.emulateMedia({ colorScheme: 'dark' });
  await expect(
    heading(page, 'Which features do you want to try first?')
  ).toBeVisible();
  await expect(page.locator('.onboarding-flow')).toHaveCSS(
    'background-color',
    'rgb(0, 0, 0)'
  );
});

test('tools keep Drive and Sheets, hide excluded Google apps and preserve native connections', async ({
  page,
}, testInfo) => {
  await openFixture(page, '/?view=flow&theme=cream', {
    catalog: [
      ['gmail', 'Gmail'],
      ['google_sheets', 'Google Sheets'],
      ['google_drive', 'Google Drive'],
      ['google_calendar', 'Google Calendar'],
      ['linear', 'Linear'],
      ['notion', 'Notion'],
      ['mysql', 'MySQL'],
      ['supabase', 'Supabase'],
      ['quickbooks', 'QuickBooks'],
      ['stripe', 'Stripe'],
      ['posthog', 'PostHog'],
      ['github', 'GitHub'],
      ['figma', 'Figma'],
      ['intercom', 'Intercom'],
      ['hubspot', 'HubSpot'],
      ['airtable_oauth', 'Airtable'],
      ['xero_accounting_api', 'Xero'],
      ['shopify', 'Shopify'],
      ['mailchimp', 'Mailchimp'],
      ['zendesk', 'Zendesk'],
      ['calendly_v2', 'Calendly'],
      ['asana', 'Asana'],
      ['trello', 'Trello'],
      ['slack', 'Slack'],
      ['linear', 'Linear'],
    ].map(([slug, name]) => ({
      slug,
      name,
      iconUrl: fixtureConnectorIcon(slug),
    })),
    connectors: [{ slug: 'linear', status: 'connected' }],
  });
  await page.evaluate(() =>
    localStorage.setItem(
      'onboarding-flow-step',
      JSON.stringify({ user: 'macro|ada@acme.com', step: 'tools' })
    )
  );
  await page.reload();
  await expect(heading(page, 'Connect your tools.')).toBeVisible();
  for (const name of ['Gmail', 'Google Calendar']) {
    await expect(
      page.getByRole('button', { name: `Connect ${name}`, exact: true })
    ).toHaveCount(0);
  }
  await expect(
    page.getByRole('button', { name: 'Connected to Linear' })
  ).toBeDisabled();
  await expect(
    page.getByRole('button', { name: 'Connect Notion' })
  ).toBeEnabled();
  const cards = page
    .getByRole('region', { name: 'Available integrations' })
    .getByRole('button');
  await expect(cards).toHaveCount(22);
  expect(
    await cards.evaluateAll((buttons) =>
      buttons.map((button) => button.getAttribute('aria-label'))
    )
  ).toEqual([
    'Connected to Linear',
    'Connect Notion',
    'Connect Slack',
    'Connect PostHog',
    'Connect Stripe',
    'Connect GitHub',
    'Connect Figma',
    'Connect Intercom',
    'Connect HubSpot',
    'Connect Airtable',
    'Connect QuickBooks',
    'Connect Xero',
    'Connect Shopify',
    'Connect Mailchimp',
    'Connect Zendesk',
    'Connect Calendly',
    'Connect Asana',
    'Connect Trello',
    'Connect Google Sheets',
    'Connect Google Drive',
    'Connect MySQL',
    'Connect Supabase',
  ]);
  // Exercise directory logos, including apps without a bundled native icon.
  await expect(cards.locator('img')).toHaveCount(21);
  await expect(
    page
      .getByRole('button', { name: 'Connect Notion', exact: true })
      .locator('img')
  ).toHaveCSS('filter', /invert\(0\)/);
  const stripeIcon = page
    .getByRole('button', { name: 'Connect Stripe', exact: true })
    .locator('img');
  await expect
    .poll(() =>
      stripeIcon.evaluate((image: HTMLImageElement) => image.naturalWidth)
    )
    .toBeGreaterThan(0);
  await page.evaluate(async () => {
    await document.fonts.ready;
    await Promise.all(
      Array.from(document.images)
        .filter(
          (image) => image.getBoundingClientRect().top < window.innerHeight
        )
        .map((image) => image.decode())
    );
  });
  await page.screenshot({
    animations: 'disabled',
    path: testInfo.outputPath('onboarding-connectors-fixed.png'),
  });
  await page.getByRole('searchbox').fill('MySQL');
  await expect(
    page.getByRole('button', { name: 'Connect MySQL', exact: true })
  ).toBeVisible();
  await expect(
    page.getByRole('button', { name: 'Connect Slack', exact: true })
  ).toHaveCount(0);
  await page.getByRole('searchbox').fill('Google');
  await expect(
    page.getByRole('button', { name: /Connect Google/ })
  ).toHaveCount(2);
  await expect(
    page.getByRole('button', { name: 'Connect Google Drive', exact: true })
  ).toBeVisible();
  await expect(
    page.getByRole('button', { name: 'Connect Google Sheets', exact: true })
  ).toBeVisible();
  await page.screenshot({
    animations: 'disabled',
    path: testInfo.outputPath('onboarding-google-search.png'),
  });
  await page.getByRole('searchbox').fill('Notion');
  await page.getByRole('button', { name: 'Connect Notion' }).click();
  await expect(
    page.getByRole('button', { name: 'Connected to Notion' })
  ).toBeDisabled();
  await page.reload();
  await expect(
    page.getByRole('button', { name: 'Connected to Linear' })
  ).toBeDisabled();
  await expect(
    page.getByRole('button', { name: 'Connected to Notion' })
  ).toBeDisabled();
});

for (const status of ['notConnected', 'needsReauth'] as const) {
  test(`GitHub uses native account linking from ${status} and returns to tools`, async ({
    page,
  }) => {
    await openFixture(page, '/?view=flow', {
      connectors: [{ slug: 'github', status }],
    });
    await page.evaluate(() =>
      localStorage.setItem(
        'onboarding-flow-step',
        JSON.stringify({ user: 'macro|ada@acme.com', step: 'tools' })
      )
    );
    await page.reload();
    await expect(heading(page, 'Connect your tools.')).toBeVisible();
    await page
      .getByRole('button', { name: 'Connect GitHub', exact: true })
      .click();
    await expect(
      page.getByRole('button', {
        name: 'Connected to GitHub',
        exact: true,
      })
    ).toBeDisabled();
    await expect(heading(page, 'Connect your tools.')).toBeVisible();
    expect((await fakeWorld(page)).connectors).toEqual([
      { slug: 'github', status: 'connected' },
    ]);
    await page.reload();
    await expect(
      page.getByRole('button', {
        name: 'Connected to GitHub',
        exact: true,
      })
    ).toBeDisabled();
  });
}

test('connection status failure holds connecting and offers retry', async ({
  page,
}) => {
  await openFixture(page, '/?view=flow', { connectorsFail: true });
  await page.evaluate(() =>
    localStorage.setItem(
      'onboarding-flow-step',
      JSON.stringify({ user: 'macro|ada@acme.com', step: 'tools' })
    )
  );
  await page.reload();
  for (const name of ['GitHub', 'Notion'])
    await expect(
      page.getByRole('button', { name: `Connect ${name}`, exact: true })
    ).toBeDisabled();
  await expect(
    page.getByRole('button', { name: 'Retry connection status' })
  ).toBeVisible();
});

test('enables a held tool without reconnecting', async ({ page }) => {
  await openFixture(page, '/?view=flow', {
    connectors: [{ slug: 'linear', status: 'disabled' }],
  });
  await page.evaluate(() =>
    localStorage.setItem(
      'onboarding-flow-step',
      JSON.stringify({ user: 'macro|ada@acme.com', step: 'tools' })
    )
  );
  await page.reload();
  await page
    .getByRole('button', { name: 'Enable Linear', exact: true })
    .click();
  await expect(
    page.getByRole('button', { name: 'Connected to Linear', exact: true })
  ).toBeDisabled();
  expect((await fakeWorld(page)).connectors).toEqual([
    { slug: 'linear', status: 'connected' },
  ]);
});

for (const width of [1280, 390]) {
  test(`returning customer buys Pro without a trial at ${width}px`, async ({
    page,
  }) => {
    await page.setViewportSize({ width, height: 900 });
    await openFixture(page, '/?view=flow', { trialEligible: false });
    await page.evaluate(() => {
      localStorage.setItem(
        'onboarding-flow-step',
        JSON.stringify({ user: 'macro|ada@acme.com', step: 'plan' })
      );
    });
    await page.reload();
    await expect(heading(page, 'Get more with Pro.')).toBeVisible();
    await expect(page.getByText('Free Claude & GPT for 30 days.')).toHaveCount(
      0
    );
    await expect(
      page.getByRole('button', { name: 'Start 30 day trial' })
    ).toHaveCount(0);
    await expect(
      page.getByText('30 days free, then', { exact: false })
    ).toHaveCount(0);
    await page.getByRole('button', { name: 'Get Pro', exact: true }).click();
    await expectLanded(page, 'Entered Macro at /home');
  });
}

test.describe('subscription recovery', () => {
  test.use({ hasTouch: true });
  for (const width of [1280, 390]) {
    test(`existing subscription opens management without replacement at ${width}px${width === 390 ? ' after eligibility fails' : ''}`, async ({
      page,
    }) => {
      await page.setViewportSize({ width, height: 900 });
      await openFixture(page, '/?view=flow', {
        trialEligible: false,
        existingSubscription: true,
        failures: width === 390 ? { trialEligibility: 'offline' } : {},
      });
      await page.evaluate(() =>
        localStorage.setItem(
          'onboarding-flow-step',
          JSON.stringify({ user: 'macro|ada@acme.com', step: 'plan' })
        )
      );
      await page.reload();
      await expect(heading(page, 'Manage your subscription.')).toBeVisible();
      await expect(
        page.getByText('30 days free, then', { exact: false })
      ).toHaveCount(0);
      await expect(
        page.getByRole('button', { name: 'Continue with Pro', exact: true })
      ).toBeDisabled();
      await expect(
        page.getByRole('button', { name: 'Continue with Max', exact: true })
      ).toBeDisabled();
      await page
        .getByRole('button', { name: 'Manage subscription', exact: true })
        .tap();
      const calls = await page.evaluate(() => window.onboardingFixture.calls());
      expect(calls).toContain('manageSubscription');
      expect(calls.some((call) => call.startsWith('checkout:'))).toBe(false);
      expect(
        await page.evaluate(
          () => document.documentElement.scrollWidth <= innerWidth
        )
      ).toBe(true);
    });
  }
});

test('connecting an inbox starts the first suggestions generation once, without routine suggestions', async ({
  page,
}) => {
  await openFixture(page, '/?view=flow&step=tools', {
    suggestionsEnabled: true,
  });
  await expect(heading(page, 'Connect your tools.')).toBeVisible();
  const starts = () =>
    page.evaluate(
      () =>
        window.onboardingFixture
          .calls()
          .filter((call) => call === 'startSuggestionGeneration').length
    );
  expect(await starts()).toBe(0);

  const connect = (addresses: string[]) =>
    page.evaluate((addresses) => {
      const ownerId = window.onboardingFixture.world().viewer?.id ?? '';
      window.onboardingFixture.update({
        emailAccounts: addresses.map((address) => ({
          address,
          isPrimary: true,
          ownerId,
        })),
      });
    }, addresses);
  await connect(['work@example.com']);
  await expect.poll(starts).toBe(1);

  // A second inbox starts nothing more.
  await connect(['work@example.com', 'home@example.com']);
  await page.waitForTimeout(300);
  expect(await starts()).toBe(1);
});

test.describe('a phone browser finishing onboarding', () => {
  test.use({ viewport: { width: 390, height: 664 }, hasTouch: true });

  test('ends on Macro is better on desktop before entering the app', async ({
    page,
  }) => {
    await openFixture(page, '/?view=flow&step=plan&handoff');
    await page.getByRole('button', { name: 'Start 30 day trial' }).click();

    await expect(heading(page, 'Macro is better on desktop.')).toBeVisible();
    await expect(
      page.getByRole('link', { name: 'Download mobile app' })
    ).toHaveAttribute('href', /apps\.apple\.com/);
    const continueButton = page.getByRole('button', {
      name: 'Continue in browser',
    });
    await expect(continueButton).toBeInViewport();
    await continueButton.click();

    await expectLanded(page, 'Entered Macro at /home');
    expect(
      (await fakeEvents(page))
        .filter((e) => e.event === 'onboarding_v4_desktop_handoff')
        .map((e) => e.data)
    ).toEqual([{ action: 'viewed' }, { action: 'continue_in_browser' }]);
  });
  test('ends there after Continue with Free too', async ({ page }) => {
    await openFixture(page, '/?view=flow&step=plan&handoff');
    await page
      .getByRole('button', { name: 'Continue with Free' })
      .last()
      .click();
    await expect(heading(page, 'Macro is better on desktop.')).toBeVisible();
    await page.getByRole('button', { name: 'Continue in browser' }).click();
    await expectLanded(page, 'Entered Macro at /home');
  });

  test('ends there after the routines step, once the plan is chosen', async ({
    page,
  }) => {
    await openFixture(page, '/?view=flow&step=plan&handoff', {
      routineSuggestionsEnabled: true,
      routineSuggestions: { status: 'none', suggestions: [] },
    });
    await page.getByRole('button', { name: 'Start 30 day trial' }).click();
    await expect(
      heading(page, 'Put your busywork on autopilot.')
    ).toBeVisible();
    await page.getByRole('button', { name: 'Continue to workspace' }).click();
    await expect(heading(page, 'Macro is better on desktop.')).toBeVisible();
    await page.getByRole('button', { name: 'Continue in browser' }).click();
    await expectLanded(page, 'Entered Macro at /home');
  });
});

test('an email-code user is advised to connect their verified IMAP email and can still skip', async ({
  page,
}) => {
  await openFixture(page, '/?view=flow&step=work', {
    imapSuggestion: 'alex@example.org',
    outlookAvailable: true,
  });

  await expect(heading(page, 'Connect your work email.')).toBeVisible();
  await expect(
    page.getByRole('button', { name: 'Connect alex@example.org' })
  ).toBeVisible();
  await expect(
    page.getByRole('button', { name: 'Continue with Google' })
  ).toBeVisible();
  await expect(
    page.getByRole('button', { name: 'Continue with Microsoft' })
  ).toBeVisible();
  await expect(
    page.getByRole('button', { name: 'Use a different account' })
  ).toBeVisible();

  await page.getByRole('button', { name: 'Skip for now' }).click();
  await expect(heading(page, 'Connect your tools.')).toBeVisible();
});
