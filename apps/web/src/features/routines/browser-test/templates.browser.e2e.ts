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

    test('a template opens with every value it couldn’t fill in required', async ({
      page,
    }) => {
      await page.goto(FIXTURE, { waitUntil: 'networkidle' });
      const missing = page.getByRole('region', {
        name: 'Fill in 5 values to create it',
      });
      await expect(missing.getByRole('button')).toHaveText([
        'Launch plan',
        'Missing channel in the instructions',
        'Channels it watches',
        'Values it watches for',
        'When it runs',
      ]);
      // The card says how much was filled in, and lists the same values.
      await expect(review(page).getByRole('status')).toHaveText(
        '10 template values inferred from your workspace, 5 require your attention'
      );
      await expect(review(page).getByRole('button')).toHaveCount(5);
      // Neither Create creates while anything is missing.
      await expect(
        review(page).getByRole('button', { name: 'Create routine' })
      ).toHaveCount(0);
      await expect(
        page.getByRole('button', { name: 'Create routine' })
      ).toBeDisabled();

      // Each field shows red, and the private channel is a placeholder named
      // by its kind only.
      await expect(page.locator('[data-missing-field]')).toHaveCount(5);
      await expect(
        page.getByRole('region', { name: 'Steps' }).getByText('Missing channel')
      ).toBeVisible();
      await expect(page.getByText('design-crit')).toHaveCount(0);
      await expect(
        page
          .getByRole('region', { name: 'Steps' })
          .getByLabel('Who to tell: the chosen person. Change it')
      ).toContainText('Sam Patel');
    });

    test('a missing value in the list shows its field', async ({ page }) => {
      await page.goto(FIXTURE, { waitUntil: 'networkidle' });
      await page
        .getByRole('region', { name: 'Fill in 5 values to create it' })
        .getByRole('button', { name: 'Missing channel in the instructions' })
        .click();
      const field = page.locator('[data-missing-field="missing-1"]');
      await expect(field).toBeInViewport();
      expect(
        await field.evaluate((element) => element.getAnimations().length)
      ).toBeGreaterThan(0);
    });

    test('a template whose every value was filled in creates from its card', async ({
      page,
    }) => {
      await page.goto(`${FIXTURE}?access=all`, { waitUntil: 'networkidle' });
      await expect(page.locator('[data-missing-field]')).toHaveCount(0);
      await expect(review(page).getByRole('status')).toHaveText(
        'All 14 template values inferred from your workspace'
      );
      await review(page)
        .getByRole('button', { name: 'Create routine' })
        .click();
      await expect(page.getByText('From a template')).toBeVisible();
    });

    test('once every value is filled in, Create makes the viewer’s routine', async ({
      page,
    }) => {
      await page.goto(`${FIXTURE}?stage=mapped`, { waitUntil: 'networkidle' });
      await expect(page.getByRole('region', { name: /^Fill in/ })).toHaveCount(
        0
      );
      await expect(review(page).getByRole('status')).toHaveText(
        '10 template values inferred from your workspace, 5 filled in by you'
      );
      await page.getByRole('button', { name: 'Create routine' }).last().click();
      await expect(page.getByText('From a template')).toBeVisible();
      const posted = await page.evaluate(() =>
        String(Reflect.get(window, 'posted'))
      );
      expect(posted).toContain('0192f0c4-7d1e-7a40-9c1e-2b9a6f3d1a02');
      expect(posted).not.toContain('"blockName":"missing"');
      expect(posted).not.toContain('design-crit');
    });
  });
}
