import { mkdirSync } from 'node:fs';
import { expect, type Page, test } from '@playwright/test';

const PATH =
  '/src/features/channel/Call/discussion/browser-test/call-overlay.html';
const SHOTS = process.env.DELETE_RECORDING_SCREENSHOT_DIR;

test.beforeEach(async ({ page }) => {
  test.skip(
    process.env.CALL_FULL_HOST !== 'true',
    'Stop and delete recording lives in the real call overlay.'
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
  // The fixture's own Refresh discussion button sits over the pill.
  await page.addStyleTag({
    content: 'button.absolute.top-0.left-0.z-50 { visibility: hidden; }',
  });
}

async function shot(page: Page, name: string, project: string) {
  if (!SHOTS) return;
  mkdirSync(SHOTS, { recursive: true });
  // Let sheets, menus and dialogs finish opening.
  await page.waitForTimeout(600);
  await page.screenshot({ path: `${SHOTS}/delete-${name}-${project}.png` });
}

const pill = (page: Page) => page.locator('[data-call-recording-indicator]');
const moreButton = (page: Page) =>
  page.getByRole('button', { name: 'More', exact: true });
const deleteItem = (page: Page) =>
  page.getByRole('menuitem', { name: 'Stop and delete recording…' });
/** On phones, which have no More menu, the button beside the pill. */
const deleteButton = (page: Page) =>
  page.getByRole('button', { name: 'Stop and delete recording' });
const startPill = (page: Page) =>
  page.getByRole('button', { name: 'Not recording, start recording' });

/** Opens the owner's Stop and delete: the More menu, or the phone's button. */
async function requestDelete(page: Page, phone: boolean, project?: string) {
  if (phone) {
    await deleteButton(page).tap();
    return;
  }
  await moreButton(page).click();
  await expect(deleteItem(page)).toBeVisible();
  if (project) await shot(page, 'menu', project);
  await deleteItem(page).click();
}

async function expectConfirm(page: Page) {
  const dialog = page.getByRole('dialog', {
    name: 'Stop and delete this recording?',
  });
  await expect(dialog).toBeVisible();
  await expect(dialog).toContainText(
    'Everything recorded in this call so far, including the transcript, is deleted for everyone. This can’t be undone.'
  );
  await expect(dialog.getByRole('button', { name: 'Cancel' })).toBeVisible();
  return dialog;
}

test('delete recording: the owner stops and deletes it, then may start a new one', async ({
  page,
}, testInfo) => {
  const project = testInfo.project.name;
  const phone = project === 'phone';
  await open(page, 'recording=owner');
  await expect(pill(page)).toHaveText('Recording', { timeout: 30_000 });
  if (phone) await shot(page, 'pill', project);

  await requestDelete(page, phone, project);
  const dialog = await expectConfirm(page);
  await shot(page, 'confirm', project);
  await dialog.getByRole('button', { name: 'Stop and delete' }).click();
  await expect(dialog).toBeHidden();

  // It says so for a moment, then that nothing is recorded.
  await expect(pill(page)).toHaveText('Recording deleted');
  await expect(pill(page)).toHaveAttribute(
    'data-call-recording-indicator',
    'discarded'
  );
  await expect(pill(page)).toHaveText('Not recording', { timeout: 10_000 });
  await expect(deleteButton(page)).toHaveCount(0);
  if (!phone) {
    await moreButton(page).click();
    await expect(
      page.getByRole('menuitem', { name: 'Start recording' })
    ).toBeVisible();
    await expect(deleteItem(page)).toHaveCount(0);
    await expect(
      page.getByRole('menuitem', { name: 'Resume recording' })
    ).toHaveCount(0);
    await shot(page, 'after-menu', project);
    await page.keyboard.press('Escape');
  }
  await shot(page, 'after', project);

  // Starting again asks first, as resuming does, then records anew.
  if (phone) await startPill(page).tap();
  else await startPill(page).click();
  const start = page.getByRole('dialog', { name: 'Start recording?' });
  await expect(start).toContainText(
    'Everyone’s audio and video will be recorded and transcribed from now on.'
  );
  await start.getByRole('button', { name: 'Start', exact: true }).click();
  await expect(start).toBeHidden();
  await expect(pill(page)).toHaveText('Recording started');
  await expect(pill(page)).toHaveText('Recording', { timeout: 10_000 });
});

test('delete recording: the owner sees the delete at once while the server works', async ({
  page,
}, testInfo) => {
  const phone = testInfo.project.name === 'phone';
  await open(page, 'recording=owner&recordingLatency=3000');
  await expect(pill(page)).toHaveText('Recording', { timeout: 30_000 });
  await requestDelete(page, phone);
  const dialog = await expectConfirm(page);
  await dialog.getByRole('button', { name: 'Stop and delete' }).click();
  // The confirm closes at once and the pill says so, waiting on the server.
  await expect(dialog).toBeHidden({ timeout: 1_000 });
  await expect(pill(page)).toHaveText('Recording deleted', { timeout: 1_000 });
  await expect(pill(page)).toHaveAttribute('aria-busy', 'true');
  await expect(pill(page)).not.toHaveAttribute('aria-busy', 'true', {
    timeout: 10_000,
  });
  await expect(pill(page)).toHaveText('Not recording', { timeout: 10_000 });
});

test('delete recording: the owner deletes a stopped recording', async ({
  page,
}, testInfo) => {
  const phone = testInfo.project.name === 'phone';
  await open(page, 'recording=owner&stopped=true');
  await expect(pill(page)).toHaveText('Recording stopped', {
    timeout: 30_000,
  });
  await requestDelete(page, phone);
  const dialog = await expectConfirm(page);
  await dialog.getByRole('button', { name: 'Stop and delete' }).click();
  await expect(pill(page)).toHaveText('Recording deleted');
  await expect(pill(page)).toHaveText('Not recording', { timeout: 10_000 });
});

test('delete recording: cancelling keeps recording', async ({
  page,
}, testInfo) => {
  const phone = testInfo.project.name === 'phone';
  test.skip(phone, 'The phone sheet is dismissed by drag; the rest is shared.');
  await open(page, 'recording=owner');
  await expect(pill(page)).toHaveText('Recording', { timeout: 30_000 });
  await requestDelete(page, phone);
  const dialog = await expectConfirm(page);
  await dialog.getByRole('button', { name: 'Cancel' }).click();
  await expect(dialog).toBeHidden();
  await expect(pill(page)).toHaveText('Recording');
  await moreButton(page).click();
  await expect(deleteItem(page)).toBeVisible();
});

test('delete recording: a delete that fails keeps recording and says so', async ({
  page,
}, testInfo) => {
  const phone = testInfo.project.name === 'phone';
  await open(page, 'recording=owner&recordingDiscard=fail');
  await expect(pill(page)).toHaveText('Recording', { timeout: 30_000 });
  await requestDelete(page, phone);
  const dialog = await expectConfirm(page);
  await dialog.getByRole('button', { name: 'Stop and delete' }).click();
  await expect(
    page.getByText('The recording couldn’t be deleted. Try again.')
  ).toBeVisible();
  await expect(pill(page)).toHaveText('Recording');
});

test('delete recording: other participants are told, and can delete nothing', async ({
  page,
}, testInfo) => {
  const project = testInfo.project.name;
  const phone = project === 'phone';
  await open(page, 'recording=participant');
  await expect(pill(page)).toHaveText('Recording', { timeout: 30_000 });
  await expect(deleteButton(page)).toHaveCount(0);
  if (!phone) {
    await moreButton(page).click();
    await expect(page.getByRole('menuitem').first()).toBeVisible();
    await expect(deleteItem(page)).toHaveCount(0);
    await page.keyboard.press('Escape');
  }

  // The owner deletes it elsewhere: the server says it stopped, then that
  // it was deleted.
  await page.evaluate(() => {
    window.dispatchEvent(new Event('fixture-recording-stopped'));
    window.dispatchEvent(new Event('fixture-recording-discarded'));
  });
  await expect(pill(page)).toHaveText('Recording deleted');
  await shot(page, 'participant-notice', project);
  await expect(pill(page)).toHaveText('Not recording', { timeout: 10_000 });
  await expect(pill(page)).toHaveRole('status');
  await shot(page, 'participant-after', project);
});

test('delete recording: the owner joining after a delete may start a new one', async ({
  page,
}, testInfo) => {
  const phone = testInfo.project.name === 'phone';
  await open(page, 'recording=owner&stopped=discarded');
  await expect(pill(page)).toHaveText('Not recording', { timeout: 30_000 });
  await expect(startPill(page)).toBeVisible();
  await expect(deleteButton(page)).toHaveCount(0);
  if (!phone) {
    await moreButton(page).click();
    await expect(
      page.getByRole('menuitem', { name: 'Start recording' })
    ).toBeVisible();
    await expect(deleteItem(page)).toHaveCount(0);
  }
});
