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

/** Holds Space for about a second, with the keyboard's auto-repeat. */
async function holdSpace(page: Page) {
  await page.keyboard.down('Space');
  for (let i = 0; i < 10; i++) {
    await page.waitForTimeout(100);
    await page.keyboard.down('Space');
  }
  await page.keyboard.up('Space');
}

const recordingPill = (page: Page) =>
  page.locator('[data-call-recording-indicator]');

test('recording consent: Space never answers the notice for the participant', async ({
  page,
}, testInfo) => {
  test.skip(
    testInfo.project.name !== 'desktop',
    'Hold-to-talk is a desktop keyboard shortcut.'
  );
  await page.goto(PATH);
  const notice = page.getByRole('dialog', NOTICE);
  await expect(notice).toBeVisible();

  // A freshly opened notice holds focus itself, so Space picks no option.
  const focused = () =>
    page.evaluate(() => ({
      tag: document.activeElement?.tagName,
      inNotice: !!document.activeElement?.closest('[role="dialog"]'),
    }));
  await expect.poll(focused).toEqual({ tag: 'DIV', inNotice: true });
  await page.keyboard.press('Space');
  await page.waitForTimeout(300);
  await expect(notice).toBeVisible();

  // Stay muted, then hold Space on the stage to talk: the notice opens on
  // release and stays open.
  await notice.getByRole('button', { name: 'Stay muted' }).click();
  await expect(notice).toBeHidden();
  // As a click on the stage background does: the call root takes focus.
  await page.locator('[data-call-layout]').focus();
  await holdSpace(page);
  await expect(notice).toBeVisible();
  await page.waitForTimeout(500);
  await expect(notice).toBeVisible();
  await expect.poll(focused).toEqual({ tag: 'DIV', inNotice: true });
  // The microphone stayed off (the modal hides the controls from roles).
  await expect(
    page.locator('button[aria-label="Unmute microphone"]').first()
  ).toBeVisible();
  await page.screenshot({ path: testInfo.outputPath('space-notice.png') });

  // Agreeing turns on the microphone the participant tried to use.
  await notice.getByRole('button', { name: 'Agree' }).click();
  await expect(notice).toBeHidden();
  await expect(
    page.getByRole('button', { name: 'Mute microphone' }).first()
  ).toBeVisible();
});

test('recording consent: a call that asks shows the notice and the Recording pill', async ({
  page,
}, testInfo) => {
  await page.goto(PATH);
  const notice = page.getByRole('dialog', NOTICE);
  await expect(notice).toBeVisible();
  await expect(notice.getByRole('button', { name: 'Agree' })).toBeInViewport({
    ratio: 1,
  });
  await page.screenshot({
    path: testInfo.outputPath(`consent-notice-${testInfo.project.name}.png`),
  });

  await notice.getByRole('button', { name: 'Agree' }).click();
  await expect(notice).toBeHidden();
  await expect(recordingPill(page)).toBeVisible();
  await page.screenshot({
    path: testInfo.outputPath(`recording-pill-${testInfo.project.name}.png`),
  });
});

test('recording consent: after Stay muted, turning on the camera asks again and Agree turns on only the camera', async ({
  page,
}) => {
  await page.goto(PATH);
  const notice = page.getByRole('dialog', NOTICE);
  await notice.getByRole('button', { name: 'Stay muted' }).click();
  await expect(notice).toBeHidden();

  await page.getByRole('button', { name: 'Turn on camera' }).first().click();
  await expect(notice).toBeVisible();
  await notice.getByRole('button', { name: 'Agree' }).click();
  await expect(notice).toBeHidden();

  await expect(
    page.getByRole('button', { name: 'Turn off camera' }).first()
  ).toBeVisible();
  // Stay muted dropped the microphone the participant joined with.
  await expect(
    page.getByRole('button', { name: 'Unmute microphone' }).first()
  ).toBeVisible();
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
