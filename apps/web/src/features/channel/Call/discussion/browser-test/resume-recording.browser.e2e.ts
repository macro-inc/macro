import { mkdirSync } from 'node:fs';
import { expect, type Page, test } from '@playwright/test';

const PATH =
  '/src/features/channel/Call/discussion/browser-test/call-overlay.html';
const SHOTS = process.env.RESUME_RECORDING_SCREENSHOT_DIR;

test.beforeEach(async ({ page }) => {
  test.skip(
    process.env.CALL_FULL_HOST !== 'true',
    'Resume recording lives in the real call overlay.'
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
  // Let sheets, menus and tooltips finish opening.
  await page.waitForTimeout(600);
  await page.screenshot({ path: `${SHOTS}/resume-${name}-${project}.png` });
}

const pill = (page: Page) => page.locator('[data-call-recording-indicator]');
const resumePill = (page: Page) =>
  page.getByRole('button', { name: 'Recording stopped, resume recording' });
const stopPill = (page: Page) =>
  page.getByRole('button', { name: 'Recording, stop recording' });
const moreButton = (page: Page) =>
  page.getByRole('button', { name: 'More', exact: true });
const NOTICE = { name: 'This call is recorded and transcribed' };

/** Confirm the owner's resume in its dialog. */
async function confirmResume(page: Page, project?: string) {
  const dialog = page.getByRole('dialog', { name: 'Resume recording?' });
  await expect(dialog).toBeVisible();
  await expect(dialog).toContainText(
    'Everyone’s audio and video will be recorded and transcribed again from now on.'
  );
  if (project) await shot(page, 'confirm', project);
  await dialog.getByRole('button', { name: 'Resume', exact: true }).click();
  await expect(dialog).toBeHidden();
}

/** The owner, in a call whose recording they stopped. */
async function openStoppedAsOwner(page: Page, query = '') {
  await open(page, `recording=owner&stopped=true&${query}`);
  await expect(pill(page)).toHaveText('Recording stopped', {
    timeout: 30_000,
  });
}

test('resume recording: the owner resumes recording from the stopped pill', async ({
  page,
}, testInfo) => {
  const project = testInfo.project.name;
  const phone = project === 'phone';
  await openStoppedAsOwner(page);
  await expect(resumePill(page)).toBeVisible();
  if (phone) {
    // Phones have no More menu: the pill is their way to resume it.
    await expect(moreButton(page)).toHaveCount(0);
    await shot(page, 'pill', project);
    await resumePill(page).tap();
  } else {
    await resumePill(page).hover();
    await expect(page.getByRole('tooltip')).toContainText('Resume recording');
    await shot(page, 'pill-hover', project);
    await resumePill(page).click();
  }
  await confirmResume(page, project);

  // It says so briefly, then goes back to the plain Recording pill.
  await expect(pill(page)).toHaveText('Recording resumed');
  await expect(stopPill(page)).toBeVisible();
  await shot(page, 'pill-after', project);
  await expect(pill(page)).toHaveText('Recording', { timeout: 10_000 });
});

test('resume recording: the owner resumes recording from the More menu', async ({
  page,
}, testInfo) => {
  const project = testInfo.project.name;
  test.skip(project === 'phone', 'Phones have no More menu, checked above.');
  await openStoppedAsOwner(page);
  await moreButton(page).click();
  await expect(
    page.getByRole('menuitem', { name: 'Stop recording' })
  ).toHaveCount(0);
  const item = page.getByRole('menuitem', { name: 'Resume recording' });
  await expect(item).toBeVisible();
  await shot(page, 'menu', project);
  await item.click();
  await confirmResume(page);

  await expect(pill(page)).toHaveText('Recording resumed');
  await moreButton(page).click();
  await expect(
    page.getByRole('menuitem', { name: 'Stop recording' })
  ).toBeVisible();
  await expect(
    page.getByRole('menuitem', { name: 'Resume recording' })
  ).toHaveCount(0);
});

test('resume recording: the owner stops and resumes recording again and again', async ({
  page,
}, testInfo) => {
  const phone = testInfo.project.name === 'phone';
  await open(page, 'recording=owner');
  await expect(pill(page)).toHaveText('Recording', { timeout: 30_000 });
  for (let round = 0; round < 2; round += 1) {
    if (phone) await stopPill(page).tap();
    else await stopPill(page).click();
    await page
      .getByRole('dialog')
      .getByRole('button', { name: 'Stop recording' })
      .click();
    await expect(resumePill(page)).toBeVisible();
    if (phone) await resumePill(page).tap();
    else await resumePill(page).click();
    await confirmResume(page);
    await expect(stopPill(page)).toBeVisible();
  }
});

test('resume recording: cancelling the confirm leaves it stopped', async ({
  page,
}) => {
  await openStoppedAsOwner(page);
  await resumePill(page).click();
  const dialog = page.getByRole('dialog', { name: 'Resume recording?' });
  await dialog.getByRole('button', { name: 'Cancel' }).click();
  await expect(dialog).toBeHidden();
  await expect(resumePill(page)).toBeVisible();
});

test('resume recording: a resume that fails stays stopped and says so', async ({
  page,
}, testInfo) => {
  const phone = testInfo.project.name === 'phone';
  await openStoppedAsOwner(page, 'recordingResume=fail');
  if (phone) await resumePill(page).tap();
  else await resumePill(page).click();
  await confirmResume(page);
  await expect(
    page.getByText('The recording couldn’t be resumed. Try again.')
  ).toBeVisible();
  await expect(resumePill(page)).toBeVisible();
});

test('resume recording: a resume the room heard of that fails leaves the owner on Resume', async ({
  page,
}, testInfo) => {
  const project = testInfo.project.name;
  const phone = project === 'phone';
  await openStoppedAsOwner(page, 'recordingResume=rollback');
  if (phone) await resumePill(page).tap();
  else await resumePill(page).click();
  await confirmResume(page);

  // Everyone heard of the resume, then of the stop that undid it.
  await expect(
    page.getByText('The recording couldn’t be resumed. Try again.')
  ).toBeVisible();
  await expect(pill(page)).toHaveText('Recording stopped');
  await expect(resumePill(page)).toBeVisible();
  await expect(stopPill(page)).toHaveCount(0);
  await shot(page, 'rollback', project);

  // Try again works from the same pill.
  if (phone) await resumePill(page).tap();
  else await resumePill(page).click();
  await expect(
    page.getByRole('dialog', { name: 'Resume recording?' })
  ).toBeVisible();
});

test('resume recording: other participants get the Recording pill back when it resumes, and no resume', async ({
  page,
}, testInfo) => {
  const project = testInfo.project.name;
  await open(page, 'recording=participant&stopped=true');
  await expect(page.locator('[data-call-participant-stage]')).toBeVisible({
    timeout: 30_000,
  });
  // Joined while stopped: no pill, and nothing to resume.
  await expect(pill(page)).toHaveCount(0);
  await expect(resumePill(page)).toHaveCount(0);

  // The owner resumes it elsewhere, without asking consent.
  await page.evaluate(() =>
    window.dispatchEvent(
      new CustomEvent('fixture-recording-resumed', { detail: false })
    )
  );

  await expect(pill(page)).toHaveText('Recording resumed');
  await expect(pill(page)).toHaveRole('status');
  await expect(page.getByRole('dialog', NOTICE)).toHaveCount(0);
  await shot(page, 'participant-pill', project);
  await expect(pill(page)).toHaveText('Recording', { timeout: 10_000 });
});

test('resume recording asks a participant who never agreed again, before anything is published', async ({
  page,
}, testInfo) => {
  const project = testInfo.project.name;
  // Joined while stopped, so nobody asked; they turn their microphone on.
  await open(page, 'recording=participant&stopped=true&consent=ask');
  // The call bar's microphone; a modal notice hides it from the tree.
  const microphone = page
    .getByRole('group', { name: 'Microphone', includeHidden: true })
    .first();
  const micButton = (name: string) =>
    microphone.getByRole('button', { name, exact: true, includeHidden: true });
  await expect(micButton('Unmute microphone')).toBeAttached({
    timeout: 30_000,
  });
  await micButton('Unmute microphone').click();
  await expect(micButton('Mute microphone')).toBeAttached();

  // The owner, who asks consent, resumes it elsewhere.
  await page.evaluate(() =>
    window.dispatchEvent(
      new CustomEvent('fixture-recording-resumed', { detail: true })
    )
  );

  const notice = page.getByRole('dialog', NOTICE);
  await expect(notice).toBeVisible();
  // Their microphone went off before the recorder could hear it.
  await expect(micButton('Unmute microphone')).toBeAttached();
  await expect(micButton('Mute microphone')).toHaveCount(0);
  await shot(page, 'consent-again', project);

  // Agreeing turns back on what they had on.
  await notice.getByRole('button', { name: 'Agree' }).click();
  await expect(notice).toBeHidden();
  await expect(micButton('Mute microphone')).toBeAttached();
  await expect(pill(page)).toHaveText('Recording', { timeout: 10_000 });
});

test('resume recording does not ask a participant who agreed earlier', async ({
  page,
}) => {
  await open(page, 'recording=participant&consent=ask');
  const notice = page.getByRole('dialog', NOTICE);
  await expect(notice).toBeVisible({ timeout: 30_000 });
  await notice.getByRole('button', { name: 'Agree' }).click();
  await expect(notice).toBeHidden();
  const mute = page.getByRole('button', {
    name: 'Mute microphone',
    exact: true,
  });
  await expect(mute.first()).toBeAttached();

  await page.evaluate(() =>
    window.dispatchEvent(new Event('fixture-recording-stopped'))
  );
  await page.evaluate(() =>
    window.dispatchEvent(
      new CustomEvent('fixture-recording-resumed', { detail: true })
    )
  );

  await expect(pill(page)).toHaveText('Recording resumed');
  await expect(notice).toHaveCount(0);
  await expect(mute.first()).toBeAttached();
});
