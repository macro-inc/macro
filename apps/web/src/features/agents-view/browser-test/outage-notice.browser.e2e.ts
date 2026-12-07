import { expect, test } from '@playwright/test';

// The integrations outage notice sits in the space above the greeting on the
// new-conversation page (`?outage`), so dismissing it never moves the composer.
test('dismissing the outage notice leaves the composer where it is', async ({
  page,
}) => {
  // The first load compiles the fixture: slow on a busy machine.
  test.setTimeout(90_000);
  // Never reach a real service; the layout needs none.
  await page.route(/^https?:\/\/(?!127\.0\.0\.1)/, (route) =>
    route.fulfill({ status: 404, json: {} })
  );
  await page.goto('/?outage');
  const notice = page.getByText(/upstream issue/);
  const composer = page.getByRole('textbox', { name: 'Message the agent' });
  await expect(notice).toBeVisible({ timeout: 60_000 });
  await expect(composer).toBeVisible();

  const before = await composer.boundingBox();
  await page.screenshot({ path: test.info().outputPath('notice-shown.png') });
  await page.getByRole('button', { name: 'Dismiss' }).click();
  await expect(notice).toHaveCount(0);
  const after = await composer.boundingBox();
  await page.screenshot({
    path: test.info().outputPath('notice-dismissed.png'),
  });

  expect(before).not.toBeNull();
  expect(after?.y).toBeCloseTo(before?.y ?? Number.NaN, 0);
});

// The notice's row keeps its size while the draft grows, as the greeting row
// did before the notice moved into it: a long draft overflows into the page's
// scroll instead of pushing the greeting and composer up.
test('a growing draft leaves the composer where it is', async ({ page }) => {
  test.setTimeout(90_000);
  await page.setViewportSize({ width: 1280, height: 560 });
  await page.route(/^https?:\/\/(?!127\.0\.0\.1)/, (route) =>
    route.fulfill({ status: 404, json: {} })
  );
  await page.goto('/?outage');
  const notice = page.getByText(/upstream issue/);
  const composer = page.getByRole('textbox', { name: 'Message the agent' });
  // The editor scrolls its own lines, so the greeting marks where it sits.
  const greeting = page.getByRole('heading', {
    name: 'What should we work on?',
  });
  await expect(notice).toBeVisible({ timeout: 60_000 });
  const before = await greeting.boundingBox();
  const editorBefore = await composer.boundingBox();

  await composer.click();
  for (let line = 1; line <= 10; line++) {
    await page.keyboard.type(`line ${line}`);
    if (line < 10) await page.keyboard.press('Shift+Enter');
  }
  await expect(composer).toContainText('line 10');
  const typed = await greeting.boundingBox();
  const editorTyped = await composer.boundingBox();
  await page.screenshot({ path: test.info().outputPath('long-draft.png') });
  await page.getByRole('button', { name: 'Dismiss' }).click();
  await expect(notice).toHaveCount(0);
  const dismissed = await greeting.boundingBox();

  expect(before).not.toBeNull();
  expect(editorTyped?.height).toBeGreaterThan(
    (editorBefore?.height ?? 0) + 100
  );
  expect(typed?.y).toBeCloseTo(before?.y ?? Number.NaN, 0);
  expect(dismissed?.y).toBeCloseTo(before?.y ?? Number.NaN, 0);
});
