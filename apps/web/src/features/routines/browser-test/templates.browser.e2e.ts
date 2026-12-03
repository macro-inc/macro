import { expect, type Page, test } from '@playwright/test';

const FIXTURE = '/src/features/routines/browser-test/templates.html';

const DEVICES = [
  { name: 'desktop', viewport: { width: 1440, height: 900 }, touch: false },
  { name: 'phone', viewport: { width: 390, height: 844 }, touch: true },
];

function review(page: Page) {
  return page.getByRole('region', { name: 'From Ana Ruiz’s template' });
}

for (const device of DEVICES) {
  test.describe(device.name, () => {
    test.use({ viewport: device.viewport, hasTouch: device.touch });

    test('the card offers only View template, or Open routine to its author', async ({
      page,
    }) => {
      await page.goto(`${FIXTURE}?view=card`, { waitUntil: 'networkidle' });
      const card = page.getByRole('article');
      await expect(card.getByRole('button')).toHaveText(['View template']);

      await page.goto(`${FIXTURE}?view=card&own=1`, {
        waitUntil: 'networkidle',
      });
      await expect(card.getByRole('button')).toHaveText(['Open routine']);
    });

    test('a template opens as a draft that waits for the viewer’s own picks', async ({
      page,
    }) => {
      await page.goto(FIXTURE, { waitUntil: 'networkidle' });
      await expect(review(page).getByRole('status')).toHaveText(
        'Pick 2 things of yours to create it'
      );
      await expect(
        page.getByRole('button', { name: 'Create routine' })
      ).toBeDisabled();

      // The author's private items are emptied, and the author's person knob
      // names the viewer.
      const steps = page.getByRole('region', { name: 'Steps' });
      await expect(
        steps.getByLabel('Launch plan: not set. Set it')
      ).toBeVisible();
      await expect(page.getByRole('region', { name: 'Trigger' })).toContainText(
        'Choose channels'
      );
      await expect(
        steps.getByLabel('Who to tell: the chosen person. Change it')
      ).toContainText('Sam Patel');
    });

    test('a template whose every value was filled in creates from its card', async ({
      page,
    }) => {
      await page.goto(`${FIXTURE}?access=all`, { waitUntil: 'networkidle' });
      // The author's values are the routine's, with nothing to accept.
      await expect(
        page
          .getByRole('region', { name: 'Steps' })
          .getByLabel('Tone: Brief. Change it')
      ).toBeVisible();
      await review(page)
        .getByRole('button', { name: 'Create routine' })
        .click();
      await expect(page.getByText('From a template')).toBeVisible();
    });

    test('once everything is picked, Create makes the viewer’s routine', async ({
      page,
    }) => {
      await page.goto(`${FIXTURE}?stage=mapped`, { waitUntil: 'networkidle' });
      await expect(review(page).getByRole('status')).toHaveCount(0);
      await page.getByRole('button', { name: 'Create routine' }).last().click();
      await expect(page.getByText('From a template')).toBeVisible();
      await expect(page.getByRole('region', { name: 'Trigger' })).toContainText(
        'growth-weekly'
      );
    });
  });
}
