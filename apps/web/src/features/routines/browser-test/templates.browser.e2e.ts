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

    test('a suggestion is kept from its own editor, or all at once', async ({
      page,
    }) => {
      await page.goto(FIXTURE, { waitUntil: 'networkidle' });
      const suggested = review(page).getByRole('group', {
        name: 'Suggested by Ana Ruiz',
      });
      await expect(suggested.getByRole('listitem')).toHaveCount(7);

      const steps = page.getByRole('region', { name: 'Steps' });
      await steps
        .getByLabel('Tone: Brief, suggested by the template. Keep or change it')
        .click();
      await page.getByText('Bullet points', { exact: true }).click();
      await page.getByRole('button', { name: 'Save' }).click();
      await expect(
        steps.getByLabel('Tone: Bullet points. Change it')
      ).toBeVisible();
      await expect(suggested.getByRole('listitem')).toHaveCount(6);

      await review(page)
        .getByRole('button', { name: 'Keep all suggestions' })
        .click();
      await expect(suggested).toHaveCount(0);
      await expect(
        steps.getByLabel('Days to look back: 7. Change it')
      ).toBeVisible();
    });

    test('once everything is picked, Create makes the viewer’s routine', async ({
      page,
    }) => {
      await page.goto(`${FIXTURE}?stage=mapped`, { waitUntil: 'networkidle' });
      await expect(review(page).getByRole('status')).toHaveText(
        'Ready to create'
      );
      await page.getByRole('button', { name: 'Create routine' }).click();
      await expect(page.getByText('From a template')).toBeVisible();
      await expect(page.getByRole('region', { name: 'Trigger' })).toContainText(
        'growth-weekly'
      );
    });
  });
}
