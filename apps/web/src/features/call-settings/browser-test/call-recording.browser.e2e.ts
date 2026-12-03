import { copyFile, mkdir } from 'node:fs/promises';
import { join } from 'node:path';
import { expect, type Page, type TestInfo, test } from '@playwright/test';

/** Where to also copy every screenshot, for a PR; unset keeps them in test-results. */
const screenshotDirectory = process.env.CALL_SETTINGS_SCREENSHOT_DIR;

const CALL_ID = '0198a1b2-c3d4-7e5f-8061-728394a5b6c7';

type Settings = { recordingEnabled: boolean; participantNotice: boolean };
type Backend = { settings: Settings; saved: Settings[]; failSaves: boolean };

/**
 * Scripts the call service: the person's recording settings, and a join whose
 * answer says whether the call's owner asked to tell participants.
 */
async function scriptCallService(
  page: Page,
  options: { recordingNotice?: boolean } = {}
): Promise<Backend> {
  const backend: Backend = {
    settings: { recordingEnabled: true, participantNotice: false },
    saved: [],
    failSaves: false,
  };
  await page.route('**/*', async (route) => {
    const request = route.request();
    if (!['fetch', 'xhr'].includes(request.resourceType()))
      return route.continue();
    const path = new URL(request.url()).pathname;
    const json = (body: unknown) =>
      route.fulfill({
        status: 200,
        contentType: 'application/json',
        body: JSON.stringify(body),
      });

    if (path.endsWith('/call/settings') && request.method() === 'PUT') {
      if (backend.failSaves) return route.fulfill({ status: 500, body: '' });
      const body: Settings = request.postDataJSON();
      backend.saved.push(body);
      backend.settings = body;
      return json(body);
    }
    if (path.endsWith('/call/settings')) return json(backend.settings);
    if (path.endsWith(`/call/record/${CALL_ID}/join`))
      return json({
        started: false,
        participantId: 'macro|ada@example.com',
        shareToken: null,
        callId: CALL_ID,
        channelId: null,
        token: 'rtc-token',
        roomName: CALL_ID,
        serverUrl: 'wss://rtc.example.com',
        recordingNotice: options.recordingNotice ?? false,
      });
    return route.fulfill({ status: 404, body: '' });
  });
  return backend;
}

async function screenshot(page: Page, testInfo: TestInfo, name: string) {
  const file = `${testInfo.project.name}-${name}.png`;
  const path = testInfo.outputPath(file);
  await page.screenshot({ path });
  if (!screenshotDirectory) return;
  await mkdir(screenshotDirectory, { recursive: true });
  await copyFile(path, join(screenshotDirectory, file));
}

/** The dev server can take a while to serve a cold page's modules. */
const PAGE_READY = { timeout: 60_000 };

async function open(page: Page, url: string) {
  await page.goto(url);
  await expect(page.locator('#root > *')).not.toHaveCount(0, PAGE_READY);
}

const recordCalls = (page: Page) =>
  page.getByRole('switch', { name: 'Record calls' });
const tellPeople = (page: Page) =>
  page.getByRole('switch', { name: 'Tell people they’re being recorded' });

test('recording is on by default and can be turned off, which turns the notice off', async ({
  page,
}, testInfo) => {
  const backend = await scriptCallService(page);
  await open(page, '/');

  await expect(recordCalls(page)).toBeChecked(PAGE_READY);
  await expect(tellPeople(page)).not.toBeChecked();
  await expect(tellPeople(page)).toBeEnabled();
  await screenshot(page, testInfo, 'settings-default');

  await tellPeople(page).click({ force: true });
  await expect(tellPeople(page)).toBeChecked();
  await screenshot(page, testInfo, 'settings-notice-on');

  await recordCalls(page).click({ force: true });
  await expect(recordCalls(page)).not.toBeChecked();
  await expect(tellPeople(page)).toBeDisabled();
  await expect(tellPeople(page)).not.toBeChecked();
  await expect(
    page.getByText(
      'Turn on Record calls to tell people they’re being recorded.'
    )
  ).toBeVisible();
  await screenshot(page, testInfo, 'settings-recording-off');
  expect(backend.saved).toEqual([
    { recordingEnabled: true, participantNotice: true },
    { recordingEnabled: false, participantNotice: true },
  ]);

  // What the server stored is what a fresh visit reads.
  await page.reload();
  await expect(recordCalls(page)).not.toBeChecked(PAGE_READY);
  await expect(tellPeople(page)).toBeDisabled();

  // The notice choice was kept for when recording comes back on.
  await recordCalls(page).click({ force: true });
  await expect(recordCalls(page)).toBeChecked();
  await expect(tellPeople(page)).toBeEnabled();
  await expect(tellPeople(page)).toBeChecked();
  expect(backend.saved.at(-1)).toEqual({
    recordingEnabled: true,
    participantNotice: true,
  });
});

test('a failed save puts the switch back and says so', async ({ page }) => {
  const backend = await scriptCallService(page);
  await open(page, '/');
  await expect(recordCalls(page)).toBeChecked(PAGE_READY);

  backend.failSaves = true;
  await recordCalls(page).click({ force: true });

  await expect(
    page.getByText('Your call settings couldn’t be saved')
  ).toBeVisible();
  await expect(recordCalls(page)).toBeChecked();
});

test('the settings follow the dark theme', async ({ page }, testInfo) => {
  await scriptCallService(page);
  await open(page, '/?dark');
  await expect(recordCalls(page)).toBeChecked(PAGE_READY);
  await screenshot(page, testInfo, 'settings-dark');
});

test('a participant joining a call whose owner asked is told it is recorded, and can stay', async ({
  page,
}, testInfo) => {
  await scriptCallService(page, { recordingNotice: true });
  await open(page, '/?view=join');

  await page.getByRole('button', { name: 'Join call' }).click();

  const notice = page.getByRole('dialog', {
    name: 'This call is being recorded',
  });
  await expect(notice).toBeVisible();
  // A phone's sheet slides up; shoot it once it has settled on screen.
  await expect(
    notice.getByRole('button', { name: 'Leave call' })
  ).toBeInViewport({
    ratio: 1,
  });
  await screenshot(page, testInfo, 'notice');
  await notice.getByRole('button', { name: 'Continue' }).click();
  await expect(notice).toHaveCount(0);
  await expect(page.getByText('In the call')).toBeVisible();
});

test('a participant who does not want to be recorded leaves from the notice', async ({
  page,
}) => {
  await scriptCallService(page, { recordingNotice: true });
  await open(page, '/?view=join&dark');

  await page.getByRole('button', { name: 'Join call' }).click();
  await page
    .getByRole('dialog', { name: 'This call is being recorded' })
    .getByRole('button', { name: 'Leave call' })
    .click();

  await expect(page.getByText('You left the call')).toBeVisible();
  await expect(page.getByRole('dialog')).toHaveCount(0);
});

test('nobody is told when the owner did not ask', async ({ page }) => {
  await scriptCallService(page, { recordingNotice: false });
  await open(page, '/?view=join');

  await page.getByRole('button', { name: 'Join call' }).click();

  await expect(page.getByText('In the call')).toBeVisible();
  await expect(page.getByRole('dialog')).toHaveCount(0);
});
