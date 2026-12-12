import { expect, type JSHandle, type Page, test } from '@playwright/test';

test.beforeEach(async ({ page }) => {
  await page.routeWebSocket('**', (socket) => socket.close());
  await page.route('https://**', (route) => route.abort());
  await page.route('**/__macro_dev/**', (route) => route.abort());
});

const open = (page: Page, query = '') =>
  page.goto(`/tests/functional/outlook-teams-focus/index.html${query}`);

const callRow = (page: Page) => page.locator('[data-composer-call]');
const undo = (page: Page) => page.getByRole('button', { name: 'Undo' });

async function pressUndo(page: Page) {
  await expect(undo(page)).toBeVisible();
  await undo(page).focus();
  await page.keyboard.press('Enter');
  await expect(undo(page)).toHaveCount(0);
  await expect(callRow(page)).toBeFocused();
}

async function startReplacement(page: Page) {
  await page.getByRole('button', { name: 'Replace without meeting' }).click();
  return page.getByRole('dialog');
}

// Whether focus is in the dialog, sampled every frame while a step runs and
// settles.
function sampleFocusInDialog(page: Page) {
  return page.evaluateHandle(() => {
    const frames: boolean[] = [];
    const sample = () => {
      frames.push(Boolean(document.activeElement?.closest('[role="dialog"]')));
      if (frames.length < 120) requestAnimationFrame(sample);
    };
    requestAnimationFrame(sample);
    return frames;
  });
}

async function expectFocusNeverLeftTheDialog(frames: JSHandle<boolean[]>) {
  expect(await frames.evaluate((sampled) => sampled.length)).toBeGreaterThan(5);
  expect(await frames.evaluate((sampled) => sampled.every(Boolean))).toBe(true);
}

async function confirmReplacement(page: Page) {
  const dialog = await startReplacement(page);
  await dialog.getByRole('checkbox').check();
  await dialog.getByRole('button', { name: 'Replace event' }).focus();
  const frames = await sampleFocusInDialog(page);
  await page.keyboard.press('Enter');
  await expect(
    dialog.getByRole('group', { name: 'Replace Outlook event' })
  ).toBeFocused();
  return { dialog, frames };
}

test('Undo returns focus to the call row it restores', async ({ page }) => {
  await open(page);
  await callRow(page).click();
  await page.getByRole('menuitemradio', { name: /No meeting link/ }).click();
  await pressUndo(page);
});

const replacementChip = (page: Page) => page.getByTestId('replacement-chip');

test('Replace event hands focus to Done once the replacement completes', async ({
  page,
}) => {
  await open(page);
  const { dialog, frames } = await confirmReplacement(page);
  await expect(dialog.getByRole('button', { name: 'Done' })).toBeFocused();
  await expectFocusNeverLeftTheDialog(frames);
  await page.keyboard.press('Enter');
  await expect(dialog).toHaveCount(0);
  await expect(replacementChip(page)).toBeFocused();
});

test('a replacement still under way keeps focus on its next action', async ({
  page,
}) => {
  await open(page, '?progress');
  const { dialog, frames } = await confirmReplacement(page);
  const check = dialog.getByRole('button', { name: 'Check progress' });
  await expect(
    dialog.getByRole('button', { name: 'Continue replacement' })
  ).toBeFocused();
  await expectFocusNeverLeftTheDialog(frames);
  await check.focus();
  const checking = await sampleFocusInDialog(page);
  await page.keyboard.press('Enter');
  await expect(dialog.getByRole('button', { name: 'Done' })).toBeFocused();
  await expectFocusNeverLeftTheDialog(checking);
});

test('a preview reviewed again after a failure hands focus to its acknowledgement', async ({
  page,
}) => {
  await open(page, '?retry');
  const dialog = await startReplacement(page);
  await dialog.getByRole('button', { name: 'Review replacement' }).focus();
  const frames = await sampleFocusInDialog(page);
  await page.keyboard.press('Enter');
  await expect(dialog.getByRole('checkbox')).toBeFocused();
  await expectFocusNeverLeftTheDialog(frames);
});

test.describe('on a phone', () => {
  test.use({ viewport: { width: 390, height: 844 }, hasTouch: true });

  test('Undo returns focus to the call row', async ({ page }) => {
    await open(page, '?phone');
    await expect(page.locator('html')).toHaveAttribute(
      'data-touch-device',
      'true'
    );
    await callRow(page).click();
    await page.getByRole('button', { name: /No meeting link/ }).click();
    await pressUndo(page);
  });

  test('Replace event in the sheet hands focus to Done, then to the replacement', async ({
    page,
  }) => {
    await open(page, '?phone');
    const { dialog, frames } = await confirmReplacement(page);
    await expect(dialog.getByRole('button', { name: 'Done' })).toBeFocused();
    await expectFocusNeverLeftTheDialog(frames);
    await dialog.getByRole('button', { name: 'Done' }).tap();
    await expect(replacementChip(page)).toBeFocused();
  });
});
