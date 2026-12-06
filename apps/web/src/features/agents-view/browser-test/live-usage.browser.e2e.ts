import { type Browser, expect, type Page, test } from '@playwright/test';

// Pushed AI usage reaching the composer's meter through the app's realtime
// subscriptions (`?live=<user>`, `browser-test/live-usage.ts`): a scripted
// server holds a team's usage and pushes every signed-in page its own
// position. `LIVE_USAGE_VIDEO_DIR` records both sessions side by side.

type TeamUsage = { used: Record<string, number>; credits: number };

const METER = (percent: number) =>
  new RegExp(`^AI usage: ${percent}% of this month used`);

async function open(page: Page, user: string) {
  // Never reach a real service: usage arrives only from the scripted server.
  await page.route(/^https?:\/\/(?!127\.0\.0\.1)/, (route) =>
    route.fulfill({ status: 404, json: {} })
  );
  await page.goto(`/session-composer.html?live=${user}`);
  // The first load compiles the fixture: slow on a busy machine.
  await expect(page.getByRole('button', { name: METER(40) })).toBeVisible({
    timeout: 60_000,
  });
}

/** The scripted server's state changes, as a write would change it. */
async function serve(page: Page, usage: TeamUsage) {
  await page.evaluate((team) => window.__aiUsageServer?.(team), usage);
}

test('a push moves each signed-in page to its own position', async ({
  context,
}) => {
  const owner = await context.newPage();
  const member = await context.newPage();
  await open(owner, 'owner');
  await open(member, 'member');

  // The member spends: their own meter moves and warns; the owner's seat is
  // untouched and its page shows the same 40%.
  await serve(member, { used: { owner: 400, member: 850 }, credits: 0 });
  await expect(member.getByRole('button', { name: METER(85) })).toBeVisible();
  await expect(member.getByTestId('chat-usage-notice')).toBeVisible();
  await expect(owner.getByRole('button', { name: METER(40) })).toBeVisible();
  await expect(owner.getByTestId('chat-usage-notice')).toHaveCount(0);

  // The owner spends the rest of both allowances: both pages hear it, each
  // with its own seat's usage, and both are out.
  await serve(owner, { used: { owner: 1_000, member: 1_000 }, credits: 0 });
  for (const page of [owner, member]) {
    await expect(
      page.getByRole('button', { name: /^Out of AI credits/ })
    ).toBeVisible();
    await expect(page.getByTestId('chat-usage-notice')).toContainText('Out of');
  }

  // Credits bought for the team reach both seats at once: each seat's own
  // allowance stays used, and neither is out any more.
  await serve(owner, { used: { owner: 1_000, member: 1_000 }, credits: 900 });
  for (const page of [owner, member]) {
    await expect(page.getByRole('button', { name: METER(100) })).toBeVisible();
    await expect(page.getByTestId('chat-usage-notice')).toHaveCount(0);
  }
});

/** Both sessions in one window, as frames of one page, recorded. */
async function recordSideBySide(browser: Browser, dir: string) {
  const context = await browser.newContext({
    viewport: { width: 1280, height: 420 },
    recordVideo: { dir, size: { width: 1280, height: 420 } },
    colorScheme: 'dark',
  });
  const page = await context.newPage();
  await page.route(/^https?:\/\/(?!127\.0\.0\.1)/, (route) =>
    route.fulfill({ status: 404, json: {} })
  );
  await page.goto('/session-composer.html');
  await page.setContent(`
    <style>
      body { margin: 0; display: grid; grid-template-columns: 1fr 1fr; gap: 8px;
        background: #111; font: 14px system-ui; color: #ddd; }
      figure { margin: 0; display: grid; grid-template-rows: auto 1fr; }
      figcaption { padding: 8px 12px; }
      iframe { border: 0; width: 100%; height: 340px; }
      #step { grid-column: 1 / -1; padding: 6px 12px; color: #9ad; }
    </style>
    <div id="step">Both sessions open: 40% of this month's AI used each</div>
    <figure><figcaption>Team owner</figcaption>
      <iframe name="owner" src="/session-composer.html?live=owner"></iframe></figure>
    <figure><figcaption>Team member</figcaption>
      <iframe name="member"></iframe></figure>`);
  // Locators re-resolve the frames, which load (and may reload) on their own.
  const owner = page.frameLocator('iframe[name=owner]');
  const member = page.frameLocator('iframe[name=member]');
  // One frame at a time: the dev server's thousands of modules, loaded by
  // two frames at once, exhaust the browser's request slots.
  await expect(owner.getByRole('button', { name: METER(40) })).toBeVisible({
    timeout: 60_000,
  });
  await page
    .locator('iframe[name=member]')
    .evaluate((frame: HTMLIFrameElement) => {
      frame.src = '/session-composer.html?live=member';
    });
  await expect(member.getByRole('button', { name: METER(40) })).toBeVisible({
    timeout: 60_000,
  });
  const steps: Array<TeamUsage & { caption: string }> = [
    {
      caption: 'Server push: the member spends (member 60%, owner unchanged)',
      used: { owner: 400, member: 600 },
      credits: 0,
    },
    {
      caption: 'Server push: the member spends more (member 85%, warned)',
      used: { owner: 400, member: 850 },
      credits: 0,
    },
    {
      caption: 'Server push: the owner spends (owner 70%)',
      used: { owner: 700, member: 850 },
      credits: 0,
    },
    {
      caption: 'Server push: both allowances used up (both out)',
      used: { owner: 1_000, member: 1_000 },
      credits: 0,
    },
    {
      caption: 'Server push: the team buys credits (both back in)',
      used: { owner: 1_000, member: 1_000 },
      credits: 900,
    },
  ];
  for (const step of steps) {
    await page.waitForTimeout(2_000);
    await page.locator('#step').evaluate((node, caption) => {
      node.textContent = caption;
    }, step.caption);
    const server = page.frame('member');
    if (!server) throw new Error('member frame missing');
    await server.evaluate((team) => window.__aiUsageServer?.(team), {
      used: step.used,
      credits: step.credits,
    });
    const level = (user: 'owner' | 'member') =>
      step.used[user] >= 1_000 && step.credits === 0
        ? /^Out of AI credits/
        : METER(Math.round((step.used[user] / 1_000) * 100));
    await expect(
      owner.getByRole('button', { name: level('owner') })
    ).toBeVisible();
    await expect(
      member.getByRole('button', { name: level('member') })
    ).toBeVisible();
  }
  await page.waitForTimeout(2_500);
  await context.close();
}

test('both sessions side by side, recorded', async ({ browser }) => {
  const dir = process.env.LIVE_USAGE_VIDEO_DIR;
  test.skip(!dir, 'set LIVE_USAGE_VIDEO_DIR to record');
  if (dir) await recordSideBySide(browser, dir);
});
