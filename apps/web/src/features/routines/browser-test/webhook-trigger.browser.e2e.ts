import { expect, type Page, test } from '@playwright/test';

const FIXTURE = '/src/features/routines/browser-test/webhook.html';
const SHOTS = process.env.ROUTINE_TRIGGER_SCREENSHOTS;

const WIDTHS = [
  { name: 'desktop', viewport: { width: 1280, height: 860 }, touch: false },
  { name: 'phone', viewport: { width: 390, height: 844 }, touch: true },
];

async function shot(page: Page, width: string, name: string) {
  if (SHOTS) await page.screenshot({ path: `${SHOTS}/${name}-${width}.png` });
}

for (const width of WIDTHS) {
  test.describe(`at ${width.name} width`, () => {
    test.use({
      viewport: width.viewport,
      hasTouch: width.touch,
      isMobile: width.touch,
    });

    test.beforeEach(async ({ page }) => {
      // No services: anything but the fixture's own server is refused.
      await page.route('**/*', async (route) => {
        if (new URL(route.request().url()).hostname === 'localhost')
          await route.continue();
        else await route.fulfill({ status: 401, body: '{}' });
      });
      await page.goto(FIXTURE, { waitUntil: 'networkidle' });
      await expect(
        page.getByRole('button', { name: 'Add trigger' })
      ).toBeVisible();
    });

    test('a webhook trigger is added from its own group and gets a URL', async ({
      page,
    }) => {
      await page.getByRole('button', { name: 'Add trigger' }).click();
      await expect(
        page.getByRole('menuitem', { name: 'GitHub' })
      ).toBeVisible();
      await shot(page, width.name, 'menu');
      const group = page.getByRole('menuitem', { name: 'Webhooks' });
      await expect(group).toBeVisible();
      await group.click();
      await page.getByRole('menuitem', { name: /Webhook received/ }).click();

      const panel = page.getByRole('dialog', { name: 'Add trigger' });
      await expect(
        panel.getByText(/POSTs text, such as JSON, to this routine’s URL/)
      ).toBeVisible();
      await expect(panel.getByText('Only when the JSON body')).toBeVisible();
      // The server makes a URL only for a routine saved with the trigger.
      await expect(
        panel.getByText(/Add this trigger and save the routine/)
      ).toBeVisible();
      await expect(
        panel.getByRole('button', { name: 'Create URL' })
      ).toHaveCount(0);
      await shot(page, width.name, 'panel-new');

      await panel.getByRole('button', { name: 'Add trigger' }).click();
      await expect(
        page.getByRole('button', { name: 'Change Webhook received trigger' })
      ).toBeVisible();
      await shot(page, width.name, 'list');

      // The saved trigger reopens its panel, where its URL is made, replaced or
      // deleted.
      await page
        .getByRole('button', { name: 'URL for Webhook received' })
        .click();
      const saved = page.getByRole('dialog', { name: 'Edit trigger' });
      await expect(saved.getByText('Only when the JSON body')).toBeVisible();
      await saved.getByRole('button', { name: 'Create URL' }).click();
      const url = saved.getByRole('textbox', { name: 'Webhook URL' });
      await expect(url).toHaveValue(/\/scheduled-action\/hooks\/whk_\w+$/);
      await expect(saved.getByRole('textbox', { name: 'Secret' })).toHaveValue(
        /^mrw_\w+$/
      );
      await expect(saved.getByText(/won’t be shown again/)).toBeVisible();
      await expect(saved.getByText(/curl -X POST/)).toBeVisible();
      await expect(saved.getByText(/Authorization: Bearer mrw_/)).toBeVisible();
      await expect(saved.getByText(/application\/json/)).toBeVisible();
      // The URL, the secret and the curl example stay out of session replay.
      const hidden = saved.locator('.ph-no-capture');
      await expect(
        hidden.getByRole('textbox', { name: 'Secret' })
      ).toBeVisible();
      await expect(hidden.getByText(/curl -X POST/)).toBeVisible();
      // Nothing on the panel runs past a phone's width.
      const overflow = await saved.evaluate(
        (element) => element.scrollWidth - element.clientWidth
      );
      expect(overflow).toBeLessThanOrEqual(0);
      await shot(page, width.name, 'panel-created');
    });
  });
}
