import { mkdirSync } from 'node:fs';
import { expect, type Page, test } from '@playwright/test';

const SHOTS = process.env.RESUME_RECORDING_SCREENSHOT_DIR;

async function shot(page: Page, name: string, project: string) {
  if (!SHOTS) return;
  mkdirSync(SHOTS, { recursive: true });
  await page.waitForTimeout(400);
  await page.screenshot({ path: `${SHOTS}/record-${name}-${project}.png` });
}

const partPosition = (page: Page) =>
  page.evaluate(() => window.recordingFixture.partPosition());
const parts = (page: Page) =>
  page.getByRole('radiogroup', { name: 'Recording parts' });

test('a recording stopped and resumed plays as parts, with its gaps in the transcript', async ({
  page,
}, testInfo) => {
  await page.goto('/');
  await expect(parts(page)).toBeVisible({ timeout: 60_000 });
  await expect(parts(page).getByRole('radio')).toHaveCount(3);
  for (const name of ['Part 1', 'Part 2', 'Part 3'])
    await expect(parts(page).getByRole('radio', { name })).toBeAttached();
  const gaps = page.locator('[data-call-recording-gap]');
  await expect(gaps).toHaveCount(2);
  // Each gap sits between what was said before the stop and after the resume.
  const order = await page
    .locator('[data-call-recording-gap], [data-call-transcript-row]')
    .evaluateAll((rows) =>
      rows.map((row) =>
        row.hasAttribute('data-call-recording-gap') ? 'gap' : 'said'
      )
    );
  expect(order).toEqual([
    'said',
    'said',
    'gap',
    'said',
    'said',
    'gap',
    'said',
    'said',
  ]);
  await expect(gaps.first()).toContainText('Recording paused');
  await shot(page, 'parts', testInfo.project.name);
});

test('choosing a part or a line said in another part plays that part', async ({
  page,
}) => {
  await page.goto('/');
  await expect(parts(page)).toBeVisible({ timeout: 60_000 });
  expect(await partPosition(page)).toBe(0);

  await parts(page).getByText('Part 2', { exact: true }).click();
  await expect.poll(() => partPosition(page)).toBe(1);

  await page.getByText('I will send the notes.').click();
  await expect.poll(() => partPosition(page)).toBe(2);
  await expect(
    parts(page).getByRole('radio', { name: 'Part 3' })
  ).toBeChecked();
  // Said 6 s after part 3 started.
  await expect
    .poll(() => page.evaluate(() => window.recordingFixture.time()))
    .toBeGreaterThan(5);
});

test('Download saves the part that plays', async ({ page }, testInfo) => {
  await page.goto('/');
  await expect(parts(page)).toBeVisible({ timeout: 60_000 });
  const download = (number: number) =>
    page.getByRole('button', { name: `Download part ${number}` });
  await expect(download(1)).toBeVisible();

  await parts(page).getByText('Part 2', { exact: true }).click();
  await expect.poll(() => partPosition(page)).toBe(1);
  await expect(download(2)).toBeVisible();
  await shot(page, 'download-part', testInfo.project.name);

  const saved = page.waitForEvent('download');
  await download(2).click();
  expect((await saved).suggestedFilename()).toBe('Weekly sync Part 2.webm');
});

test('a recording its owner deleted partway says so where the transcript was', async ({
  page,
}, testInfo) => {
  await page.goto('/?deleted');
  const deleted = page.getByText(
    'Everything recorded and transcribed before then is gone.'
  );
  await expect(deleted).toBeVisible({ timeout: 60_000 });
  await expect(deleted).toContainText('Recording deleted');
  await expect(parts(page)).toHaveCount(0);
  await expect(page.locator('[data-call-transcript-row]')).toHaveCount(0);
  await shot(page, 'deleted', testInfo.project.name);
});
