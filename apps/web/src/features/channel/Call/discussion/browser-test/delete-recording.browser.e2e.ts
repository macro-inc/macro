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
  // The fixture's own Refresh discussion button sits over the phone's chip.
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

/**
 * The recording pill: the control bar's first button on desktop, the chip at
 * the top of the call on phones. Each page has only one.
 */
const pill = (page: Page) =>
  page.locator('[data-call-recording-pill], [data-call-recording-indicator]');
const menuItem = (page: Page, name: string) =>
  page.getByRole('menuitem', { name, exact: true });
/** An action in the phone chip's sheet. */
const sheetAction = (page: Page, action: string) =>
  page.locator(`[data-call-recording-action="${action}"]`);
const DELETE = 'Stop and delete recording…';

/**
 * Opens the pill's menu, or the phone chip's sheet, and picks `action`
 * (the menu item's name, and its sheet action).
 */
async function choose(
  page: Page,
  phone: boolean,
  item: { name: string; action: string },
  project?: string
) {
  if (phone) {
    await pill(page).tap();
    await expect(sheetAction(page, item.action)).toBeVisible();
    if (project) await shot(page, `${item.action}-sheet`, project);
    await sheetAction(page, item.action).tap();
    return;
  }
  await pill(page).click();
  await expect(menuItem(page, item.name)).toBeVisible();
  if (project) await shot(page, `${item.action}-menu`, project);
  await menuItem(page, item.name).click();
}

const requestDelete = (page: Page, phone: boolean, project?: string) =>
  choose(page, phone, { name: DELETE, action: 'delete' }, project);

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

/** What the pill's menu, or the chip's sheet, offers now. */
async function offered(page: Page, phone: boolean) {
  if (phone) {
    await pill(page).tap();
    await expect(
      page.locator('[data-call-recording-action]').first()
    ).toBeVisible();
    const actions = await page
      .locator('[data-call-recording-action]')
      .evaluateAll((items) =>
        items.map((item) => item.getAttribute('data-call-recording-action'))
      );
    // A tap on the scrim above the sheet closes it, once it has opened.
    await page.waitForTimeout(600);
    await page.touchscreen.tap(195, 80);
    await expect(page.locator('[data-call-recording-action]')).toHaveCount(0);
    return actions;
  }
  await pill(page).click();
  await expect(page.getByRole('menuitem').first()).toBeVisible();
  const items = await page.getByRole('menuitem').allTextContents();
  await page.keyboard.press('Escape');
  return items;
}

test('delete recording: the owner stops and deletes it from the pill, then starts a new one', async ({
  page,
}, testInfo) => {
  const project = testInfo.project.name;
  const phone = project === 'phone';
  await open(page, 'recording=owner');
  await expect(pill(page)).toHaveText('Recording', { timeout: 30_000 });
  // Beside Stop recording, where the owner changes the recording.
  expect(await offered(page, phone)).toEqual(
    phone ? ['stop', 'delete'] : ['Stop recording', DELETE]
  );

  await requestDelete(page, phone, project);
  const dialog = await expectConfirm(page);
  await shot(page, 'confirm', project);
  await dialog.getByRole('button', { name: 'Stop and delete' }).click();
  await expect(dialog).toBeHidden();

  // It says so for a moment, then that nothing is recorded.
  await expect(pill(page)).toHaveText('Recording deleted');
  await shot(page, 'deleted', project);
  await expect(pill(page)).toHaveText('Not recording', { timeout: 10_000 });
  await shot(page, 'not-recording', project);
  if (!phone) {
    // Only a new recording: no resume of what was deleted, no second delete.
    expect(await offered(page, phone)).toEqual(['Start recording']);
    await pill(page).click();
    await shot(page, 'start-menu', project);
    await menuItem(page, 'Start recording').click();
  } else {
    // One change to make: the chip asks for it at once.
    await expect(
      page.getByRole('button', { name: 'Not recording, start recording' })
    ).toBeVisible();
    await pill(page).tap();
  }

  // Starting again asks first, as resuming does, then records anew.
  const start = page.getByRole('dialog', { name: 'Start recording?' });
  await expect(start).toContainText(
    'Everyone’s audio and video will be recorded and transcribed from now on.'
  );
  await shot(page, 'start-confirm', project);
  await start.getByRole('button', { name: 'Start', exact: true }).click();
  await expect(start).toBeHidden();
  await expect(pill(page)).toHaveText('Recording started');
  await expect(pill(page)).toHaveText('Recording', { timeout: 10_000 });
});

test('delete recording: the pill flips at once and waits on the server', async ({
  page,
}, testInfo) => {
  const project = testInfo.project.name;
  const phone = project === 'phone';
  await open(page, 'recording=owner&recordingLatency=3000');
  await expect(pill(page)).toHaveText('Recording', { timeout: 30_000 });
  await requestDelete(page, phone);
  const dialog = await expectConfirm(page);
  const confirmedAt = Date.now();
  await dialog.getByRole('button', { name: 'Stop and delete' }).click();
  // The confirm closes at once and the pill says so, with a spinner.
  await expect(dialog).toBeHidden({ timeout: 1_000 });
  await expect(pill(page)).toHaveText('Recording deleted', { timeout: 1_000 });
  expect(Date.now() - confirmedAt).toBeLessThan(2_000);
  await expect(pill(page)).toHaveAttribute('aria-busy', 'true');
  await shot(page, 'pending', project);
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
  expect(await offered(page, phone)).toEqual(
    phone ? ['resume', 'delete'] : ['Resume recording', DELETE]
  );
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
  await open(page, 'recording=owner');
  await expect(pill(page)).toHaveText('Recording', { timeout: 30_000 });
  await requestDelete(page, phone);
  const dialog = await expectConfirm(page);
  await dialog.getByRole('button', { name: 'Cancel' }).click();
  await expect(dialog).toBeHidden();
  await expect(pill(page)).toHaveText('Recording');
  expect(await offered(page, phone)).toEqual(
    phone ? ['stop', 'delete'] : ['Stop recording', DELETE]
  );
});

test('delete recording: a delete the server refuses goes back to Recording and says so', async ({
  page,
}, testInfo) => {
  const project = testInfo.project.name;
  const phone = project === 'phone';
  await open(
    page,
    'recording=owner&recordingDiscard=fail&recordingLatency=1500'
  );
  await expect(pill(page)).toHaveText('Recording', { timeout: 30_000 });
  await requestDelete(page, phone);
  const dialog = await expectConfirm(page);
  await dialog.getByRole('button', { name: 'Stop and delete' }).click();
  // Shown at once, then rolled back with a toast.
  await expect(pill(page)).toHaveText('Recording deleted', { timeout: 1_000 });
  await expect(
    page.getByText('The recording couldn’t be deleted. Try again.')
  ).toBeVisible({ timeout: 10_000 });
  await expect(pill(page)).toHaveText('Recording');
  await expect(pill(page)).not.toHaveAttribute('aria-busy', 'true');
  await shot(page, 'rolled-back', project);
});

test('delete recording: other participants are told, and can delete nothing', async ({
  page,
}, testInfo) => {
  const project = testInfo.project.name;
  await open(page, 'recording=participant');
  await expect(pill(page)).toHaveText('Recording', { timeout: 30_000 });
  await expect(pill(page)).toHaveRole('status');
  await expect(menuItem(page, DELETE)).toHaveCount(0);
  await expect(sheetAction(page, 'delete')).toHaveCount(0);

  // The owner deletes it elsewhere: the server says only that it was
  // deleted, never a plain stop first.
  await page.evaluate(() =>
    window.dispatchEvent(new Event('fixture-recording-discarded'))
  );
  await expect(pill(page)).toHaveText('Recording deleted');
  await shot(page, 'participant-notice', project);
  await expect(pill(page)).toHaveText('Not recording', { timeout: 10_000 });
  await expect(pill(page)).toHaveRole('status');
  await expect(pill(page)).toHaveAccessibleName(
    'Nothing is being recorded or transcribed. What was recorded earlier was deleted.'
  );
  await shot(page, 'participant-after', project);
});

test('delete recording: someone joining after a delete reads Not recording', async ({
  page,
}, testInfo) => {
  const phone = testInfo.project.name === 'phone';
  await open(page, 'recording=participant&stopped=discarded');
  await expect(pill(page)).toHaveText('Not recording', { timeout: 30_000 });
  await expect(pill(page)).toHaveRole('status');

  // The owner joining after it may start a new one, and only that.
  await open(page, 'recording=owner&stopped=discarded');
  await expect(pill(page)).toHaveText('Not recording', { timeout: 30_000 });
  if (phone) {
    await expect(
      page.getByRole('button', { name: 'Not recording, start recording' })
    ).toBeVisible();
  } else {
    expect(await offered(page, phone)).toEqual(['Start recording']);
  }
});
