import { expect, type Page, test } from '@playwright/test';

const FIXTURE =
  '/src/features/channel/Call/discussion/browser-test/call-overlay.html?chat=off&work=off';
/** A call whose owner asks participants to agree before they're recorded. */
const PATH = `${FIXTURE}&consent=ask`;
const NOTICE = { name: 'This call is recorded and transcribed' };

test.beforeEach(async ({ page }) => {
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

const recordingPill = (page: Page) =>
  page.locator('[data-call-recording-pill], [data-call-recording-indicator]');
const join = (page: Page) =>
  page.getByRole('dialog', NOTICE).getByRole('button', { name: 'Join' });
const disconnect = (page: Page) =>
  page.getByRole('dialog', NOTICE).getByRole('button', { name: 'Disconnect' });
/** The call bar's microphone; a modal notice hides it from the tree. */
const micButton = (page: Page, name: string) =>
  page
    .getByRole('group', { name: 'Microphone', includeHidden: true })
    .first()
    .getByRole('button', { name, exact: true, includeHidden: true });

test('recording consent: the notice offers Join or Disconnect, and Join publishes the join defaults', async ({
  page,
}, testInfo) => {
  await page.goto(PATH);
  const notice = page.getByRole('dialog', NOTICE);
  await expect(notice).toBeVisible();
  await expect(notice).toContainText(
    'Join to be included in the recording and transcript, or disconnect to leave the call.'
  );
  await expect(notice.getByRole('button')).toHaveText(['Disconnect', 'Join']);
  await expect(page.getByText('Stay muted')).toHaveCount(0);
  await expect(page.getByText('Agree', { exact: true })).toHaveCount(0);
  // Nothing is published before Join.
  await expect(micButton(page, 'Unmute microphone')).toBeAttached();
  await expect(join(page)).toBeInViewport({ ratio: 1 });
  await page.screenshot({
    path: testInfo.outputPath(`consent-notice-${testInfo.project.name}.png`),
  });

  await join(page).click();
  await expect(notice).toBeHidden();
  // The fixture's join default: the microphone on, the camera off.
  await expect(micButton(page, 'Mute microphone')).toBeVisible();
  await expect(
    page.getByRole('button', { name: 'Turn on camera' }).first()
  ).toBeVisible();
  await expect(recordingPill(page)).toBeVisible();
});

test('recording consent: Disconnect leaves the call without publishing anything', async ({
  page,
}) => {
  await page.goto(PATH);
  const notice = page.getByRole('dialog', NOTICE);
  await expect(notice).toBeVisible();

  await disconnect(page).click();

  await expect(page.getByText('You left the call')).toBeVisible();
  await expect(notice).toHaveCount(0);
  await expect(micButton(page, 'Unmute microphone')).toBeAttached();
});

test('recording consent: the notice cannot be dismissed into a listen-only call', async ({
  page,
}, testInfo) => {
  const phone = testInfo.project.name === 'phone';
  await page.goto(PATH);
  const notice = page.getByRole('dialog', NOTICE);
  await expect(notice).toBeVisible();
  await expect(join(page)).toBeInViewport({ ratio: 1 });
  // No close button, on the dialog or the phone's sheet.
  await expect(notice.getByRole('button')).toHaveCount(2);

  // A freshly opened notice holds focus itself, so Space picks no option.
  const focused = () =>
    page.evaluate(() => ({
      tag: document.activeElement?.tagName,
      inNotice: !!document.activeElement?.closest('[role="dialog"]'),
    }));
  if (!phone) {
    await expect.poll(focused).toEqual({ tag: 'DIV', inNotice: true });
    await page.keyboard.press('Space');
    await page.keyboard.press('Enter');
  }
  await page.keyboard.press('Escape');
  // The backdrop, above the notice.
  if (phone) await page.touchscreen.tap(195, 40);
  else await page.mouse.click(20, 20);
  if (phone) {
    // A drag down on the sheet snaps back.
    const box = await notice.boundingBox();
    if (!box) throw new Error('notice has no box');
    await page.mouse.move(box.x + box.width / 2, box.y + 12);
    await page.mouse.down();
    await page.mouse.move(box.x + box.width / 2, box.y + 400, { steps: 8 });
    await page.mouse.up();
  }
  await page.waitForTimeout(500);

  await expect(notice).toBeVisible();
  await expect(join(page)).toBeInViewport({ ratio: 1 });
  await expect(page.getByText('You left the call')).toHaveCount(0);
  await expect(micButton(page, 'Unmute microphone')).toBeAttached();
});

test('recording consent: a recorded call that does not ask shows only the pill', async ({
  page,
}) => {
  await page.goto(FIXTURE);
  await expect(recordingPill(page)).toBeVisible();
  await expect(page.getByRole('dialog', NOTICE)).toHaveCount(0);
  // The microphone turns on without asking.
  await page.getByRole('button', { name: 'Unmute microphone' }).first().click();
  await expect(
    page.getByRole('button', { name: 'Mute microphone' }).first()
  ).toBeVisible();
  await expect(page.getByRole('dialog', NOTICE)).toHaveCount(0);
});

test('recording consent: a call that is not recorded shows no pill and asks nothing', async ({
  page,
}) => {
  await page.goto(`${FIXTURE}&recording=off&consent=ask`);
  await expect(page.locator('[data-call-layout]')).toBeVisible();
  await expect(recordingPill(page)).toHaveCount(0);
  await expect(page.getByRole('dialog', NOTICE)).toHaveCount(0);
});
