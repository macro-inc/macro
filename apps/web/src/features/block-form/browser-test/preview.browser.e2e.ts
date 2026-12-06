import path from 'node:path';
import { expect, type Page, test } from '@playwright/test';

const fixture = '/src/features/block-form/browser-test/index.html';
const screenshots = process.env.FORM_SCREENSHOT_DIR;

async function capture(page: Page, name: string) {
  if (screenshots)
    await page.screenshot({ path: path.join(screenshots, `${name}.png`) });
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
    await page.getByLabel(/\b15, \d{4}$/).click();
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

test.describe('on a phone', () => {
  test.use({ hasTouch: true, isMobile: true });

  test("a booking step's times, fields and buttons fit a finger", async ({
    page,
  }) => {
    // The narrowest common phone: the days have the least room there.
    await page.setViewportSize({ width: 360, height: 1600 });
    await page.goto(fixture);
    await answerName(page);
    await page.getByRole('button', { name: 'Continue to booking' }).click();
    await page.getByRole('button', { name: 'Next month' }).click();
    await page.getByLabel(/\b15, \d{4}$/).click();
    const times = page.getByRole('button', { name: /^\d{1,2}:\d{2}\s[AP]M$/ });
    await expect(times.first()).toBeVisible();
    const controls = [
      page.getByRole('button', { name: 'Timezone', exact: true }),
      page.getByRole('button', { name: 'Next month' }),
      page.getByRole('button', { name: 'Refresh' }),
      times,
    ];
    for (const control of controls) {
      await expect(control.first()).toBeVisible();
      for (const one of await control.all())
        expect(
          (await one.boundingBox())?.height,
          `${control}`
        ).toBeGreaterThanOrEqual(44);
    }
    const days = page.locator(
      '[role="gridcell"]:not([disabled]):not([aria-disabled="true"])'
    );
    await expect(days.first()).toBeVisible();
    for (const day of await days.all()) {
      const box = await day.boundingBox();
      expect(box?.width, 'day width').toBeGreaterThanOrEqual(44);
      expect(box?.height, 'day height').toBeGreaterThanOrEqual(44);
    }
    await capture(page, 'booking-step-times-phone');

    await page.getByRole('button', { name: /^2:00\sPM$/ }).click();
    for (const control of [
      page.getByRole('button', { name: /Choose another time/ }),
      page.getByLabel('Email address'),
      page.getByRole('button', { name: 'Booking is off in preview' }),
      page.getByRole('button', { name: 'Start over' }),
    ]) {
      await expect(control).toBeVisible();
      expect(
        (await control.boundingBox())?.height,
        `${control}`
      ).toBeGreaterThanOrEqual(44);
    }
    await capture(page, 'booking-step-details-phone');
  });

  test("Preview complete's Start over fits a finger", async ({ page }) => {
    await page.setViewportSize({ width: 360, height: 844 });
    await page.goto(`${fixture}?form=plain`);
    await answerName(page);
    await page.getByRole('button', { name: 'Submit' }).click();
    const startOver = page.getByRole('button', { name: 'Start over' });
    await expect(startOver).toBeVisible();
    expect((await startOver.boundingBox())?.height).toBeGreaterThanOrEqual(44);
  });
});

test("a refused booking on a form's booking step gives the keyboard back to its details", async ({
  page,
}) => {
  await page.setViewportSize({ width: 1280, height: 820 });
  await page.goto(`${fixture}?form=live`);
  await answerName(page);
  await page
    .getByRole('button', { name: /^(Submit|Continue to booking)$/ })
    .click();
  await expect(
    page.getByText('Your response is saved. Choose a time to finish.')
  ).toBeVisible();
  await page.getByRole('button', { name: 'Next month' }).click();
  await page.getByLabel(/\b15, \d{4}$/).click();
  await page.getByRole('button', { name: /^2:00\sPM$/ }).click();
  await page.getByLabel(/^Name/).fill('Ada Lovelace');
  const email = page.getByLabel('Email address');
  await email.fill('ada@example.com');
  await email.press('Enter');
  await expect(page.getByRole('alert')).toHaveText(/Check your details/);
  await expect(email).toBeFocused();
  await capture(page, 'booking-step-refused-focus-desktop');
});

test("a time taken first on a form's booking step goes back to its times", async ({
  page,
}) => {
  await page.setViewportSize({ width: 1280, height: 820 });
  await page.goto(`${fixture}?form=taken`);
  await answerName(page);
  await page
    .getByRole('button', { name: /^(Submit|Continue to booking)$/ })
    .click();
  await page.getByRole('button', { name: 'Next month' }).click();
  await page.getByLabel(/\b15, \d{4}$/).click();
  await page.getByRole('button', { name: /^2:00\sPM$/ }).click();
  await page.getByLabel(/^Name/).fill('Ada Lovelace');
  const email = page.getByLabel('Email address');
  await email.fill('ada@example.com');
  await email.press('Enter');

  const alert = page.getByRole('alert');
  await expect(alert).toHaveText(
    'That time is no longer available. Choose another time.'
  );
  await expect(alert).toBeFocused();
  await expect(page.getByRole('button', { name: /^2:00\sPM$/ })).toHaveCount(0);
  await capture(page, 'booking-step-time-taken-desktop');
  await page.getByRole('button', { name: /^3:00\sPM$/ }).click();
  await expect(alert).toHaveCount(0);
  await expect(page.getByLabel(/^Name/)).toHaveValue('Ada Lovelace');
  await expect(email).toHaveValue('ada@example.com');
});
