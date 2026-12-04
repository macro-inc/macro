import { mkdirSync } from 'node:fs';
import { expect, type Page, test } from '@playwright/test';

const PATH =
  '/src/features/channel/Call/discussion/browser-test/call-overlay.html';
const SHOTS = process.env.RECORDING_PILL_SCREENSHOT_DIR;

test.beforeEach(async ({ page }) => {
  test.skip(
    process.env.CALL_FULL_HOST !== 'true',
    'The recording pill lives in the real call overlay.'
  );
  await page.route('**/*', async (route) => {
    const request = route.request();
    const url = new URL(request.url());
    const staticResource = [
      'document',
      'script',
      'stylesheet',
      'font',
      'image',
    ].includes(request.resourceType());
    if (
      url.hostname === 'localhost' &&
      staticResource &&
      !url.pathname.startsWith('/__macro_dev/')
    ) {
      await route.continue();
    } else {
      // No service traffic leaves the synthetic call fixture.
      await route.fulfill({ status: 404, json: {} });
    }
  });
  await page.routeWebSocket('**/*', (socket) => socket.close());
});

async function open(page: Page, query: string) {
  await page.goto(`${PATH}?count=3&chat=off&work=off&${query}`);
  // By element, not role: an open consent notice hides `main` from the tree.
  await page.locator('main').waitFor({ state: 'attached', timeout: 60_000 });
  // The fixture's own Refresh discussion button sits over the phone's chip.
  await page.addStyleTag({
    content: 'button.absolute.top-0.left-0.z-50 { visibility: hidden; }',
  });
}

async function shot(page: Page, name: string) {
  if (!SHOTS) return;
  mkdirSync(SHOTS, { recursive: true });
  // Let menus, sheets and tooltips finish opening.
  await page.waitForTimeout(600);
  await page.screenshot({ path: `${SHOTS}/${name}.png` });
}

/** The control bar's recording pill (desktop and tablet). */
const barPill = (page: Page) =>
  page.locator('[data-call-controls-row] [data-call-recording-pill]');
/** The chip at the top of the call, which phones keep. */
const topChip = (page: Page) => page.locator('[data-call-recording-indicator]');
const menuItem = (page: Page, name: string) =>
  page.getByRole('menuitem', { name, exact: true });
const choice = (page: Page, name: string) =>
  page.getByRole('menuitemradio', { name, exact: true });

async function confirm(page: Page, button: string) {
  const dialog = page.getByRole('dialog');
  await dialog.getByRole('button', { name: button, exact: true }).click();
  await expect(dialog).toBeHidden();
}

test.describe('desktop', () => {
  test.beforeEach(({ page: _ }, testInfo) => {
    test.skip(testInfo.project.name === 'phone', 'Desktop and tablet only.');
  });

  test('recording pill: the bar names where the recording goes, and replaces the top chip', async ({
    page,
  }) => {
    await open(page, 'recording=owner&sharing=channel');
    const pill = barPill(page);
    await expect(pill).toHaveText('Share with channel', { timeout: 30_000 });
    await expect(pill).toHaveAccessibleName('Recording: Share with channel');
    await expect(pill).toHaveAttribute('data-call-recording-pill', 'recording');
    await expect(topChip(page)).toHaveCount(0);
    // It is the bar's first button, before the microphone.
    const firstButton = page.locator('[data-call-controls-row] button').first();
    await expect(firstButton).toHaveAttribute(
      'data-call-recording-pill',
      'recording'
    );

    await pill.click();
    await expect(page.getByText('After the call ends')).toBeVisible();
    await expect(choice(page, 'Share with channel')).toBeChecked();
    await expect(choice(page, 'Share with team')).not.toBeChecked();
    await expect(menuItem(page, 'Stop recording')).toBeVisible();
    await choice(page, 'Share with team').click();
    await expect(pill).toHaveText('Share with team');
    await expect(pill).toHaveAccessibleName('Recording: Share with team');
  });

  test('recording pill: the owner stops and resumes from it, and it keeps the sharing choices', async ({
    page,
  }) => {
    await open(page, 'recording=owner&sharing=team&recordingLatency=2500');
    const pill = barPill(page);
    await expect(pill).toHaveText('Share with team', { timeout: 30_000 });
    await pill.click();
    await menuItem(page, 'Stop recording').click();
    await confirm(page, 'Stop recording');

    // It flips at once and waits on the server with a spinner for its dot,
    // still offering the sharing choices but no other stop or resume.
    await expect(pill).toHaveText('Recording stopped', { timeout: 1_000 });
    await expect(pill).toHaveAttribute('aria-busy', 'true');
    await shot(page, 'pending-desktop');
    await pill.click();
    await expect(choice(page, 'Share with team')).toBeVisible();
    await expect(menuItem(page, 'Resume recording')).toHaveCount(0);
    await page.keyboard.press('Escape');
    await expect(pill).not.toHaveAttribute('aria-busy', 'true', {
      timeout: 10_000,
    });

    await expect(pill).toHaveText('Recording stopped');
    await expect(pill).toHaveAttribute('data-call-recording-pill', 'stopped');
    await expect(pill).toHaveAccessibleName(
      'Recording stopped: Share with team'
    );
    // Stopped, it stays: the sharing choices and the owner's resume.
    await page.waitForTimeout(5_000);
    await expect(pill).toHaveText('Recording stopped');
    await pill.click();
    await expect(choice(page, 'Share with team')).toBeChecked();
    await expect(menuItem(page, 'Stop recording')).toHaveCount(0);
    await menuItem(page, 'Resume recording').click();
    await confirm(page, 'Resume');

    await expect(pill).toHaveText('Recording resumed');
    await expect(pill).toHaveAttribute('data-call-recording-pill', 'recording');
    await expect(pill).toHaveText('Share with team', { timeout: 10_000 });
    await expect(topChip(page)).toHaveCount(0);
  });

  test('recording pill: someone who may share but not stop sees no stop, and the stopped pill stays', async ({
    page,
  }) => {
    await open(page, 'recording=participant&sharing=team');
    const pill = barPill(page);
    await expect(pill).toHaveText('Share with team', { timeout: 30_000 });
    await pill.click();
    await expect(choice(page, 'Share with team')).toBeVisible();
    await expect(menuItem(page, 'Stop recording')).toHaveCount(0);
    await page.keyboard.press('Escape');

    // The owner stops it elsewhere.
    await page.evaluate(() =>
      window.dispatchEvent(new Event('fixture-recording-stopped'))
    );
    await expect(pill).toHaveText('Recording stopped');
    await page.waitForTimeout(5_000);
    await expect(pill).toHaveText('Recording stopped');
    await pill.click();
    await expect(menuItem(page, 'Resume recording')).toHaveCount(0);
  });

  test('recording pill: an unrecorded call shows the destination icon and no dot', async ({
    page,
  }) => {
    await open(page, 'recording=off&sharing=private');
    const pill = barPill(page);
    await expect(pill).toHaveText('Keep private', { timeout: 30_000 });
    await expect(pill).toHaveAttribute('data-call-recording-pill', 'off');
    await expect(pill).toHaveAccessibleName('Call sharing: Keep private');
  });

  test('recording pill: folds its name into the tooltip where the bar has no room', async ({
    page,
  }) => {
    await page.setViewportSize({ width: 680, height: 800 });
    await open(page, 'recording=owner&sharing=team');
    const pill = barPill(page);
    await expect(pill).toHaveAccessibleName('Recording: Share with team', {
      timeout: 30_000,
    });
    await expect(pill).toHaveText('');
    await pill.hover();
    await expect(page.getByRole('tooltip')).toContainText(
      'Recording: Share with team'
    );
    // A compact bar keeps only the dot.
    await page.setViewportSize({ width: 600, height: 800 });
    await expect(pill).toHaveText('');
    await expect(pill).toHaveAccessibleName('Recording: Share with team');
  });
});

test('recording pill: phones keep the top chip and the island sharing control', async ({
  page,
}, testInfo) => {
  test.skip(testInfo.project.name !== 'phone', 'Phones only.');
  await open(page, 'recording=owner&sharing=channel');
  await expect(topChip(page)).toHaveText('Recording', { timeout: 30_000 });
  await expect(page.locator('[data-call-recording-pill]')).toHaveCount(0);
  const sharing = page.getByRole('button', { name: 'Call sharing: Channel' });
  await expect(sharing).toBeVisible();
  await sharing.tap();
  await expect(
    page.getByRole('radio', { name: 'Share with channel' })
  ).toBeChecked();
  await expect(
    page.getByRole('radio', { name: 'Share with team' })
  ).toBeVisible();
});

/** The pull request's pictures, light and dark; run with RECORDING_PILL_SCREENSHOT_DIR. */
for (const theme of ['light', 'dark'] as const) {
  test(`recording pill: screenshots (${theme})`, async ({ page }, testInfo) => {
    test.skip(!SHOTS, 'Only when taking screenshots.');
    const project = testInfo.project.name;
    const name = (state: string) => `${state}-${project}-${theme}`;
    await open(page, `theme=${theme}&recording=owner&sharing=team`);
    if (project === 'phone') {
      await expect(topChip(page)).toHaveText('Recording', { timeout: 30_000 });
      await shot(page, name('recording'));
      await page.getByRole('button', { name: 'Call sharing: Team' }).tap();
      await shot(page, name('sharing-sheet'));
      await page.mouse.click(195, 80);
      await page
        .getByRole('button', { name: 'Recording, recording options' })
        .tap();
      await shot(page, name('recording-sheet'));
      await page.locator('[data-call-recording-action="stop"]').tap();
      await shot(page, name('stop-confirm'));
      await confirm(page, 'Stop recording');
      await expect(topChip(page)).toHaveText('Recording stopped');
      await shot(page, name('stopped'));
      await page
        .getByRole('button', { name: 'Recording stopped, recording options' })
        .tap();
      await page.locator('[data-call-recording-action="resume"]').tap();
      await confirm(page, 'Resume');
      await expect(topChip(page)).toHaveText('Recording resumed');
      await shot(page, name('resumed'));
      return;
    }
    const pill = barPill(page);
    await expect(pill).toHaveText('Share with team', { timeout: 30_000 });
    await shot(page, name('recording'));
    await pill.click();
    await expect(menuItem(page, 'Stop recording')).toBeVisible();
    await shot(page, name('menu'));
    await menuItem(page, 'Stop recording').click();
    await shot(page, name('stop-confirm'));
    await confirm(page, 'Stop recording');
    await expect(pill).toHaveText('Recording stopped');
    await shot(page, name('stopped'));
    await pill.click();
    await expect(menuItem(page, 'Resume recording')).toBeVisible();
    await shot(page, name('stopped-menu'));
    await menuItem(page, 'Resume recording').click();
    await confirm(page, 'Resume');
    await expect(pill).toHaveText('Recording resumed');
    await shot(page, name('resumed'));
    // The bottom menu's stop, as before.
    await page.getByRole('button', { name: 'More', exact: true }).click();
    await expect(menuItem(page, 'Stop recording')).toBeVisible();
    await shot(page, name('more-menu'));
    await page.keyboard.press('Escape');
    await page.setViewportSize({ width: 680, height: 800 });
    await pill.hover();
    await shot(page, name('narrow'));
  });
}
