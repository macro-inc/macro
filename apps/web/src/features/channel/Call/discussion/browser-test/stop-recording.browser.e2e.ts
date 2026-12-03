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
  await page.goto(`${PATH}?count=3&chat=off&work=off&${query}`);
  // By element, not role: an open consent notice hides `main` from the tree.
  await page.locator('main').waitFor({ state: 'attached', timeout: 60_000 });
  // The fixture's own Refresh discussion button sits where the pill does.
  if (SHOTS)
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

const pill = (page: Page) => page.locator('[data-call-recording-indicator]');

/** Opens the owner's Stop recording: the More menu on desktop, beside the pill on phones. */
async function requestStop(page: Page, phone: boolean, project: string) {
  if (phone) {
    await page.getByRole('button', { name: 'Stop recording' }).tap();
    return;
  }
  await page.getByRole('button', { name: 'More', exact: true }).click();
  const item = page.getByRole('menuitem', { name: 'Stop recording' });
  await expect(item).toBeVisible();
  await shot(page, 'menu', project);
  await item.click();
}

test('the owner can stop recording and the pill goes away', async ({
  page,
}, testInfo) => {
  const phone = testInfo.project.name === 'phone';
  await open(page, 'recording=owner');
  await expect(pill(page)).toHaveText('Recording', { timeout: 30_000 });
  await shot(page, 'pill-before', testInfo.project.name);

  await requestStop(page, phone, testInfo.project.name);
  const dialog = page.getByRole('dialog');
  await expect(dialog).toContainText('Stop recording?');
  await expect(dialog).toContainText(
    'The rest of this call won’t be recorded or transcribed. What’s been recorded so far is kept.'
  );
  await shot(page, 'confirm', testInfo.project.name);
  await dialog.getByRole('button', { name: 'Stop recording' }).click();

  await expect(dialog).toBeHidden();
  await expect(pill(page)).toHaveText('Recording stopped');
  await shot(page, 'pill-after', testInfo.project.name);
  // It says so briefly, then goes away.
  await expect(pill(page)).toBeHidden({ timeout: 10_000 });
  if (!phone) {
    await page.getByRole('button', { name: 'More', exact: true }).click();
    await expect(page.getByRole('menuitem').first()).toBeVisible();
    await expect(
      page.getByRole('menuitem', { name: 'Stop recording' })
    ).toHaveCount(0);
  }
});

test('stop recording can be cancelled', async ({ page }, testInfo) => {
  const phone = testInfo.project.name === 'phone';
  test.skip(phone, 'The phone sheet is dismissed by drag, covered above.');
  await open(page, 'recording=owner');
  await expect(pill(page)).toHaveText('Recording', { timeout: 30_000 });
  await requestStop(page, phone, testInfo.project.name);
  await page
    .getByRole('dialog')
    .getByRole('button', { name: 'Cancel' })
    .click();
  await expect(page.getByRole('dialog')).toBeHidden();
  await expect(pill(page)).toHaveText('Recording');
});

test('a stop recording that fails keeps recording and says so', async ({
  page,
}, testInfo) => {
  const phone = testInfo.project.name === 'phone';
  await open(page, 'recording=owner&recordingStop=fail');
  await expect(pill(page)).toHaveText('Recording', { timeout: 30_000 });
  await requestStop(page, phone, testInfo.project.name);
  await page
    .getByRole('dialog')
    .getByRole('button', { name: 'Stop recording' })
    .click();
  await expect(
    page.getByText('The recording couldn’t be stopped. Try again.')
  ).toBeVisible();
  await expect(pill(page)).toHaveText('Recording');
});

test('other participants see the pill but no stop recording, and lose the pill when it stops', async ({
  page,
}, testInfo) => {
  const phone = testInfo.project.name === 'phone';
  await open(page, 'recording=participant');
  await expect(pill(page)).toHaveText('Recording', { timeout: 30_000 });
  await expect(
    page.getByRole('button', { name: 'Stop recording' })
  ).toHaveCount(0);
  if (!phone) {
    await page.getByRole('button', { name: 'More', exact: true }).click();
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
  await expect(pill(page)).toBeHidden({ timeout: 10_000 });
});

test('an unrecorded call shows no recording pill', async ({ page }) => {
  await open(page, 'recording=off');
  await expect(page.locator('[data-call-participant-stage]')).toBeVisible({
    timeout: 30_000,
  });
  await expect(pill(page)).toHaveCount(0);
});

test('a call joined after its recording stopped shows no recording pill', async ({
  page,
}) => {
  await open(page, 'recording=stopped');
  await expect(page.locator('[data-call-participant-stage]')).toBeVisible({
    timeout: 30_000,
  });
  await expect(pill(page)).toHaveCount(0);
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
  await expect(pill(page)).toBeHidden({ timeout: 10_000 });
});
