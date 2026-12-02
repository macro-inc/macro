import { expect, type Page, test } from '@playwright/test';

const PATH =
  '/src/features/channel/Call/discussion/browser-test/call-overlay.html?consent=ask&chat=off&work=off';
const NOTICE = { name: 'This call is recorded and transcribed' };

test.beforeEach(async ({ page }, testInfo) => {
  test.skip(
    testInfo.project.name !== 'desktop',
    'Hold-to-talk is a desktop keyboard shortcut.'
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

/** Holds Space for about a second, with the keyboard's auto-repeat. */
async function holdSpace(page: Page) {
  await page.keyboard.down('Space');
  for (let i = 0; i < 10; i++) {
    await page.waitForTimeout(100);
    await page.keyboard.down('Space');
  }
  await page.keyboard.up('Space');
}

test('recording consent: Space never answers the notice for the participant', async ({
  page,
}, testInfo) => {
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
