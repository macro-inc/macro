import { mkdirSync } from 'node:fs';
import { expect, type Page, test } from '@playwright/test';

const PATH =
  '/src/features/channel/Call/discussion/browser-test/call-overlay.html';
const SHOTS = process.env.STOP_RECORDING_SCREENSHOT_DIR;

test.beforeEach(async ({ page }) => {
  test.skip(
    process.env.CALL_FULL_HOST !== 'true',
    'Stop recording lives in the real call overlay.'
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
  // `CALL_OVERLAY_THEME=light` takes the screenshots in the light theme.
  const theme = process.env.CALL_OVERLAY_THEME ?? 'dark';
  await page.goto(`${PATH}?count=3&chat=off&work=off&theme=${theme}&${query}`);
  // By element, not role: an open consent notice hides `main` from the tree.
  await page.locator('main').waitFor({ state: 'attached', timeout: 60_000 });
  // The fixture's own Refresh discussion button sits over the pill.
  await page.addStyleTag({
    content: 'button.absolute.top-0.left-0.z-50 { visibility: hidden; }',
  });
}

async function shot(page: Page, name: string, project: string) {
  if (!SHOTS) return;
  mkdirSync(SHOTS, { recursive: true });
  // Let sheets and menus finish opening.
  await page.waitForTimeout(600);
  await page.screenshot({ path: `${SHOTS}/stop-${name}-${project}.png` });
}

/**
 * The recording pill: the control bar's first button on desktop and tablet,
 * the chip at the top of the call on phones. Each page has only one.
 */
const pill = (page: Page) =>
  page.locator('[data-call-recording-pill], [data-call-recording-indicator]');
/** The owner's phone pill, a button that opens the recording's options. */
const pillButton = (page: Page) =>
  page.getByRole('button', { name: 'Recording, recording options' });
/** The owner's stopped phone pill, whose options resume the recording. */
const resumePill = (page: Page) =>
  page.getByRole('button', { name: 'Recording stopped, recording options' });
/** The separate Stop recording button the pill replaced, never shown. */
const stopButton = (page: Page) =>
  page.getByRole('button', { name: 'Stop recording', exact: true });
const moreButton = (page: Page) =>
  page.getByRole('button', { name: 'More', exact: true });

/** Opens the owner's Stop recording from the pill: its menu, or the phone chip's sheet. */
async function requestStopFromPill(
  page: Page,
  phone: boolean,
  project?: string
) {
  if (phone) {
    await pillButton(page).tap();
    const item = page.locator('[data-call-recording-action="stop"]');
    await expect(item).toBeVisible();
    if (project) await shot(page, 'pill-menu', project);
    await item.tap();
    return;
  }
  await pill(page).click();
  const item = page.getByRole('menuitem', { name: 'Stop recording' });
  await expect(item).toBeVisible();
  if (project) await shot(page, 'pill-menu', project);
  await item.click();
}

/** The owner may stop it from the pill: the phone's pill is the action, the bar's opens a menu. */
async function expectStopInPill(page: Page, phone: boolean) {
  if (phone) await expect(pillButton(page)).toBeVisible();
  else await expect(pill(page)).toHaveRole('button');
}

/** The owner may resume it from the stopped pill. */
async function expectResumeInPill(page: Page, phone: boolean) {
  if (phone) {
    await expect(resumePill(page)).toBeVisible();
    return;
  }
  await expect(pill(page)).toHaveRole('button');
  await pill(page).click();
  await expect(
    page.getByRole('menuitem', { name: 'Resume recording' })
  ).toBeVisible();
  await expect(
    page.getByRole('menuitem', { name: 'Stop recording' })
  ).toHaveCount(0);
  await page.keyboard.press('Escape');
}

async function expectConfirm(page: Page) {
  const dialog = page.getByRole('dialog');
  await expect(dialog).toContainText('Stop recording?');
  await expect(dialog).toContainText(
    'Nothing more is recorded or transcribed until you resume. What’s been recorded so far is kept.'
  );
  return dialog;
}

test('the owner can stop recording from the pill, which then offers to resume', async ({
  page,
}, testInfo) => {
  const project = testInfo.project.name;
  const phone = project === 'phone';
  await open(page, 'recording=owner');
  await expect(pill(page)).toHaveText('Recording', { timeout: 30_000 });
  await expectStopInPill(page, phone);
  // The pill is the action; there is no separate Stop recording button.
  await expect(stopButton(page)).toHaveCount(0);
  if (phone) {
    // Phones have no More menu: the pill is their way to stop it.
    await expect(page.locator('[data-call-controls-row]')).toBeVisible();
    await expect(moreButton(page)).toHaveCount(0);
    await shot(page, 'pill', project);
  } else {
    // The bar's pill replaces the chip at the top of the call.
    await expect(page.locator('[data-call-recording-indicator]')).toHaveCount(
      0
    );
    await expect(
      page.locator('[data-call-controls-row] [data-call-recording-pill]')
    ).toBeVisible();
    await shot(page, 'pill', project);
  }

  await requestStopFromPill(page, phone, project);
  const dialog = await expectConfirm(page);
  await shot(page, 'confirm-from-pill', project);
  await dialog.getByRole('button', { name: 'Stop recording' }).click();

  await expect(dialog).toBeHidden();
  await expect(pill(page)).toHaveText('Recording stopped');
  // Stopped, the owner's pill stays, offering to resume it.
  await expect(pillButton(page)).toHaveCount(0);
  await shot(page, 'pill-after', project);
  await page.waitForTimeout(5_000);
  await expect(pill(page)).toHaveText('Recording stopped');
  await expectResumeInPill(page, phone);
  await expect(stopButton(page)).toHaveCount(0);
});

test('the owner can stop recording from the More menu', async ({
  page,
}, testInfo) => {
  const project = testInfo.project.name;
  test.skip(project === 'phone', 'Phones have no More menu, checked above.');
  await open(page, 'recording=owner');
  await expect(pill(page)).toHaveText('Recording', { timeout: 30_000 });
  await moreButton(page).click();
  const item = page.getByRole('menuitem', { name: 'Stop recording' });
  await expect(item).toBeVisible();
  await shot(page, 'menu', project);
  await item.click();
  const dialog = await expectConfirm(page);
  await dialog.getByRole('button', { name: 'Stop recording' }).click();

  await expect(dialog).toBeHidden();
  await expect(pill(page)).toHaveText('Recording stopped');
  await moreButton(page).click();
  await expect(page.getByRole('menuitem').first()).toBeVisible();
  await expect(
    page.getByRole('menuitem', { name: 'Stop recording' })
  ).toHaveCount(0);
});

test('stop recording can be cancelled', async ({ page }, testInfo) => {
  const phone = testInfo.project.name === 'phone';
  test.skip(phone, 'The phone sheet is dismissed by drag, covered above.');
  await open(page, 'recording=owner');
  await expect(pill(page)).toHaveText('Recording', { timeout: 30_000 });
  await requestStopFromPill(page, phone);
  await page
    .getByRole('dialog')
    .getByRole('button', { name: 'Cancel' })
    .click();
  await expect(page.getByRole('dialog')).toBeHidden();
  await expect(pill(page)).toHaveText('Recording');
  await expectStopInPill(page, phone);
});

test('a stop recording that fails keeps recording and says so', async ({
  page,
}, testInfo) => {
  const phone = testInfo.project.name === 'phone';
  await open(page, 'recording=owner&recordingStop=fail');
  await expect(pill(page)).toHaveText('Recording', { timeout: 30_000 });
  await requestStopFromPill(page, phone);
  await page
    .getByRole('dialog')
    .getByRole('button', { name: 'Stop recording' })
    .click();
  await expect(
    page.getByText('The recording couldn’t be stopped. Try again.')
  ).toBeVisible();
  await expect(pill(page)).toHaveText('Recording');
  await expectStopInPill(page, phone);
});

test('stop recording: the confirm closes at once and the pill says stopped while the server answers', async ({
  page,
}, testInfo) => {
  const project = testInfo.project.name;
  const phone = project === 'phone';
  await open(page, 'recording=owner&recordingLatency=3000');
  await expect(pill(page)).toHaveText('Recording', { timeout: 30_000 });
  await requestStopFromPill(page, phone);
  const dialog = await expectConfirm(page);
  const confirmedAt = Date.now();
  await dialog.getByRole('button', { name: 'Stop recording' }).click();

  // No waiting in the dialog: it closes and the pill flips straight away,
  // waiting on the server with a spinner and no action.
  await expect(dialog).toBeHidden({ timeout: 1_000 });
  await expect(pill(page)).toHaveText('Recording stopped', { timeout: 1_000 });
  expect(Date.now() - confirmedAt).toBeLessThan(2_000);
  await expect(pill(page)).toHaveAttribute('aria-busy', 'true');
  await expect(pill(page)).toBeDisabled();
  await shot(page, 'pending', project);

  // The server answers: the owner may resume it.
  await expect(phone ? resumePill(page) : pill(page)).toBeEnabled({
    timeout: 10_000,
  });
  await expect(pill(page)).not.toHaveAttribute('aria-busy', 'true');
  await shot(page, 'flipped', project);
});

test('stop recording: a stop the server refuses goes back to Recording and says so', async ({
  page,
}, testInfo) => {
  const project = testInfo.project.name;
  const phone = project === 'phone';
  await open(page, 'recording=owner&recordingStop=fail&recordingLatency=1500');
  await expect(pill(page)).toHaveText('Recording', { timeout: 30_000 });
  await requestStopFromPill(page, phone);
  await page
    .getByRole('dialog')
    .getByRole('button', { name: 'Stop recording' })
    .click();
  await expect(page.getByRole('dialog')).toBeHidden({ timeout: 1_000 });
  await expect(pill(page)).toHaveText('Recording stopped', { timeout: 1_000 });

  await expect(
    page.getByText('The recording couldn’t be stopped. Try again.')
  ).toBeVisible({ timeout: 10_000 });
  // Back as it was, without a Recording resumed notice.
  await expect(pill(page)).toHaveText('Recording');
  await expect(phone ? pillButton(page) : pill(page)).toBeEnabled();
  await shot(page, 'rolled-back', project);
});

test('other participants see the pill but no stop recording, and it says Recording stopped while stopped', async ({
  page,
}, testInfo) => {
  const project = testInfo.project.name;
  const phone = project === 'phone';
  await open(page, 'recording=participant');
  await expect(pill(page)).toHaveText('Recording', { timeout: 30_000 });
  // Their pill is a status, not a button: no action, not in the tab order.
  await expect(pill(page)).toHaveRole('status');
  await expect(pill(page)).toHaveAccessibleName(
    'This call is being recorded and transcribed'
  );
  expect(
    await pill(page).evaluate((el) => ({ tag: el.tagName, tab: el.tabIndex }))
  ).toEqual({ tag: 'SPAN', tab: -1 });
  await expect(pillButton(page)).toHaveCount(0);
  await expect(stopButton(page)).toHaveCount(0);
  if (!phone) await pill(page).hover();
  await shot(page, 'participant-pill', project);
  if (!phone) {
    await moreButton(page).click();
    await expect(page.getByRole('menuitem').first()).toBeVisible();
    await expect(
      page.getByRole('menuitem', { name: 'Stop recording' })
    ).toHaveCount(0);
    await page.keyboard.press('Escape');
  }

  // The owner stops it elsewhere.
  await page.evaluate(() =>
    window.dispatchEvent(new Event('fixture-recording-stopped'))
  );
  await expect(pill(page)).toHaveText('Recording stopped');
  await expect(pill(page)).toHaveRole('status');
  await expect(pill(page)).toHaveAccessibleName(
    'Nothing is being recorded or transcribed right now'
  );
  // It stays, so the call's state is always readable.
  await page.waitForTimeout(5_000);
  await expect(pill(page)).toHaveText('Recording stopped');
});

test('an unrecorded call shows no recording pill', async ({ page }) => {
  await open(page, 'recording=off');
  await expect(page.locator('[data-call-participant-stage]')).toBeVisible({
    timeout: 30_000,
  });
  await expect(pill(page)).toHaveCount(0);
});

test('a call joined after its recording stopped says Recording stopped', async ({
  page,
}) => {
  await open(page, 'recording=participant&stopped=true');
  await expect(page.locator('[data-call-participant-stage]')).toBeVisible({
    timeout: 30_000,
  });
  await expect(pill(page)).toHaveText('Recording stopped');
  await expect(pill(page)).toHaveRole('status');
});

test('stop recording lifts the consent ask for a participant', async ({
  page,
}, testInfo) => {
  await open(page, 'recording=participant&consent=ask');
  const notice = page.getByRole('dialog', {
    name: 'This call is recorded and transcribed',
  });
  await expect(notice).toBeVisible({ timeout: 30_000 });
  await shot(page, 'consent-before', testInfo.project.name);

  // The owner stops it elsewhere.
  await page.evaluate(() =>
    window.dispatchEvent(new Event('fixture-recording-stopped'))
  );

  await expect(notice).toBeHidden();
  await expect(pill(page)).toHaveText('Recording stopped');
  await shot(page, 'consent-after', testInfo.project.name);
});
