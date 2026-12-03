import path from 'node:path';
import { expect, type Page, test } from '@playwright/test';

const fixture = '/src/features/block-form/browser-test/index.html';
const screenshots = process.env.FORM_SCREENSHOT_DIR;

async function capture(page: Page, name: string) {
  if (screenshots)
    await page.screenshot({
      path: path.join(screenshots, `${name}.png`),
      fullPage: true,
    });
}

async function answerName(page: Page) {
  await page.getByLabel(/^Name/).fill('Ada Lovelace');
}

for (const viewport of [
  { name: 'desktop', width: 1280, height: 820 },
  { name: 'phone', width: 390, height: 844 },
]) {
  test(`a preview's booking step names its restart apart from the times' retry on ${viewport.name}`, async ({
    page,
  }) => {
    await page.setViewportSize(viewport);
    await page.goto(fixture);
    await answerName(page);
    await page.getByRole('button', { name: 'Continue to booking' }).click();
    await expect(
      page.getByText(
        'Preview: browse the real availability. Nothing is booked.'
      )
    ).toBeVisible();

    await page.getByRole('button', { name: 'Fail loading times' }).click();
    await page.getByRole('button', { name: 'Next month' }).click();
    await page.getByRole('button', { name: /\b15, \d{4}$/ }).click();
    await expect(page.getByRole('alert')).toHaveText(
      'Availability could not be loaded. Please retry or contact the host.'
    );
    const retry = page.getByRole('button', { name: 'Try again' });
    const startOver = page.getByRole('button', { name: 'Start over' });
    await expect(retry).toHaveCount(1);
    await expect(startOver).toHaveCount(1);
    await startOver.scrollIntoViewIfNeeded();
    await capture(page, `preview-times-failed-${viewport.name}`);

    await retry.click();
    await expect(
      page.getByRole('button', { name: /^2:00\sPM$/ })
    ).toBeVisible();
    await expect(page.getByRole('alert')).toHaveCount(0);
    await expect(startOver).toHaveCount(1);

    await startOver.click();
    await expect(page.getByLabel(/^Name/)).toHaveValue('');
    await expect(
      page.getByRole('button', { name: 'Continue to booking' })
    ).toBeVisible();
    await expect(startOver).toHaveCount(0);
  });
}

test('Preview complete offers Start over, which returns to an empty first page', async ({
  page,
}) => {
  await page.setViewportSize({ width: 1280, height: 820 });
  await page.goto(`${fixture}?form=plain`);
  await answerName(page);
  await page.getByRole('button', { name: 'Submit' }).click();
  await expect(page.getByText('Preview complete.')).toBeVisible();
  await expect(page.getByRole('button', { name: 'Try again' })).toHaveCount(0);
  await capture(page, 'preview-complete');

  await page.getByRole('button', { name: 'Start over' }).click();
  await expect(page.getByLabel(/^Name/)).toHaveValue('');
  await expect(page.getByRole('button', { name: 'Submit' })).toBeVisible();
});
