import { expect, type Page, test } from '@playwright/test';

const FIXTURE = '/src/features/routines/browser-test/templates.html';

const DEVICES = [
  { name: 'desktop', viewport: { width: 1440, height: 900 }, touch: false },
  { name: 'phone', viewport: { width: 390, height: 844 }, touch: true },
];

function review(page: Page) {
  return page.getByRole('region', { name: 'From Ana Ruiz’s template' });
}

const UPDATE = `${FIXTURE}?view=update`;

function offer(page: Page) {
  return page.getByRole('region', {
    name: 'An update to Weekly launch digest is available',
  });
}

function updateReview(page: Page) {
  return page.getByRole('region', {
    name: 'Update from Ana Ruiz’s template',
  });
}

/** What the page asked the scheduler's template update routes. */
function calls(page: Page) {
  return page.evaluate(() =>
    JSON.parse(JSON.stringify(Reflect.get(window, 'templateUpdateCalls') ?? []))
  ) as Promise<{ call: string; body?: unknown }[]>;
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
        'Channels it watches',
        'Agent for step 2',
        'Projects it watches',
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
      await expect(page.locator('[data-missing-field]')).toHaveCount(6);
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

    test('a missing value in the list shows its fields', async ({ page }) => {
      await page.goto(FIXTURE, { waitUntil: 'networkidle' });
      await page
        .getByRole('region', { name: 'Fill in 5 values to create it' })
        .getByRole('button', { name: 'Channels it watches' })
        .click();
      // The channel is in the instructions and the trigger: both flash.
      const placeholder = page.locator('[data-missing-field="missing-1"]');
      await expect(placeholder).toBeInViewport();
      const flashing = await page
        .locator('[data-missing-field]')
        .evaluateAll(
          (elements) =>
            elements.filter((element) => element.getAnimations().length).length
        );
      expect(flashing).toBe(2);
    });

    test('one of the author’s items in two places is picked once', async ({
      page,
    }) => {
      await page.goto(FIXTURE, { waitUntil: 'networkidle' });
      const trigger = page.getByRole('region', { name: 'Trigger' });
      await trigger.getByRole('button', { name: /^Which channels/ }).click();
      await page.getByRole('button', { name: 'growth-weekly' }).click();
      // The placeholder in the instructions is now the same channel.
      const steps = page.getByRole('region', { name: 'Steps' });
      await expect(steps.getByText('Missing channel')).toHaveCount(0);
      const ask = steps.getByRole('group', { name: 'Ask AI' });
      await ask.getByRole('button', { expanded: false }).first().click();
      await expect(ask.getByText('growth-weekly')).toBeVisible();
      await expect(
        page
          .getByRole('region', { name: 'Fill in 4 values to create it' })
          .getByRole('button')
      ).toHaveText([
        'Launch plan',
        'Agent for step 2',
        'Projects it watches',
        'When it runs',
      ]);
    });

    test('an item picked in the trigger fills the open instructions', async ({
      page,
    }) => {
      // A single agent's instructions are open from the start.
      await page.goto(`${FIXTURE}?steps=agent`, { waitUntil: 'networkidle' });
      const steps = page.getByRole('region', { name: 'Steps' });
      await expect(
        steps.locator('[data-missing-field="missing-1"]')
      ).toBeVisible();
      const trigger = page.getByRole('region', { name: 'Trigger' });
      await trigger.getByRole('button', { name: /^Which channels/ }).click();
      await page.getByRole('button', { name: 'growth-weekly' }).click();
      // The open editor shows the channel now, without a reload.
      await expect(
        page.locator('[data-missing-field="missing-1"]')
      ).toHaveCount(0);
      await expect(steps.getByText('growth-weekly')).toBeVisible();
    });

    test('an agent the viewer can’t run is required until they pick one', async ({
      page,
    }) => {
      await page.goto(FIXTURE, { waitUntil: 'networkidle' });
      const who = page.locator('[data-missing-field]').filter({
        hasText: 'Choose an agent',
      });
      await expect(who).toHaveCount(1);
      await expect(page.getByText('Launch helper')).toHaveCount(0);
      await who.getByRole('button', { name: 'Choose an agent' }).click();
      await expect(
        review(page).getByRole('button', { name: 'Agent for step 2' })
      ).toHaveCount(0);
      await expect(page.locator('[data-missing-field]')).toHaveCount(5);
      await expect(page.getByText('Sam’s assistant')).toBeVisible();
    });

    test('a template whose every value was filled in creates from its card', async ({
      page,
    }) => {
      await page.goto(`${FIXTURE}?access=all`, { waitUntil: 'networkidle' });
      await expect(page.locator('[data-missing-field]')).toHaveCount(0);
      // An agent the viewer can run is kept.
      const ask = page.getByRole('group', { name: 'Ask AI' });
      await ask.getByRole('button', { expanded: false }).first().click();
      await expect(ask.getByText('Launch helper')).toBeVisible();
      await expect(review(page).getByRole('status')).toHaveText(
        'All 15 template values inferred from your workspace'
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

    test('the owner is offered the template’s new version, and Ignore hides it', async ({
      page,
    }) => {
      await page.goto(UPDATE, { waitUntil: 'networkidle' });
      await expect(offer(page)).toBeVisible();
      await offer(page).getByRole('button', { name: 'Ignore' }).click();
      await expect(offer(page)).toHaveCount(0);
      expect(
        (await calls(page)).filter((call) => call.call === 'ignore')
      ).toEqual([{ call: 'ignore', body: { version: 2 } }]);
    });

    test('a refused Ignore brings the update back and says so', async ({
      page,
    }) => {
      await page.goto(`${UPDATE}&ignore=fail`, { waitUntil: 'networkidle' });
      await offer(page).getByRole('button', { name: 'Ignore' }).click();
      await expect(page.getByText('Could not ignore the update')).toBeVisible();
      await expect(offer(page)).toBeVisible();
    });

    test('nothing is offered without a newer version, or with sharing off', async ({
      page,
    }) => {
      await page.goto(`${UPDATE}&update=none`, { waitUntil: 'networkidle' });
      await expect(page.getByText('Owned by')).toBeVisible();
      await expect(offer(page)).toHaveCount(0);

      await page.goto(`${UPDATE}&flag=off`, { waitUntil: 'networkidle' });
      await expect(page.getByText('Owned by')).toBeVisible();
      await expect(offer(page)).toHaveCount(0);
      expect(await calls(page)).toEqual([]);
    });

    test('reviewing an update keeps the routine’s values and requires what is new', async ({
      page,
    }) => {
      await page.goto(UPDATE, { waitUntil: 'networkidle' });
      await offer(page).getByRole('button', { name: 'Review update' }).click();
      const missing = page.getByRole('region', {
        name: 'Fill in 1 value to update it',
      });
      await expect(missing.getByRole('button')).toHaveText(['Roadmap']);
      await expect(
        page.getByRole('button', { name: 'Update routine' })
      ).toBeDisabled();
      await expect(page.locator('[data-missing-field]')).toHaveCount(1);
      // The owner's picks and scope stay; the dropped knob is gone.
      const steps = page.getByRole('region', { name: 'Steps' });
      // The new instructions' channel is the one the owner picked once for
      // the trigger and the instructions.
      const ask = page.getByRole('group', { name: 'Ask AI' });
      await ask.getByRole('button', { expanded: false }).first().click();
      await expect(ask.getByText('#growth-weekly')).toBeVisible();
      await expect(steps.getByText('Spring launch plan').first()).toBeVisible();
      await expect(page.getByText('Shortest update')).toHaveCount(0);
      await expect(page.getByText('Spring launch').first()).toBeVisible();

      // Cancel leaves the routine as it was, still offered the update.
      await page.getByRole('button', { name: 'Cancel' }).click();
      await expect(offer(page)).toBeVisible();
      expect((await calls(page)).filter((call) => call.call !== 'get')).toEqual(
        []
      );
    });

    test('Update routine accepts the version for this routine, and creates none', async ({
      page,
    }) => {
      await page.goto(`${UPDATE}&stage=filled`, { waitUntil: 'networkidle' });
      await offer(page).getByRole('button', { name: 'Review update' }).click();
      await expect(page.getByRole('region', { name: /^Fill in/ })).toHaveCount(
        0
      );
      await expect(updateReview(page).getByRole('status')).toHaveText(
        'Your values are kept wherever the update still has them'
      );
      await page.getByRole('button', { name: 'Update routine' }).last().click();
      await expect(page.getByText('Owned by')).toBeVisible();
      await expect(offer(page)).toHaveCount(0);

      const sent = (await calls(page)).filter((call) => call.call !== 'get');
      expect(sent.map((call) => call.call)).toEqual(['accept']);
      const body = JSON.stringify(sent[0]?.body);
      expect(sent[0]?.body).toMatchObject({
        version: 2,
        routine: { name: 'Sam’s launch digest' },
      });
      expect(body).toContain('roadmap');
      expect(body).toContain('document-mine');
      expect(body).toContain('0192f0c4-7d1e-7a40-9c1e-2b9a6f3d1a02');
      expect(body).toContain('0192f0c4-7d1e-7a40-9c1e-2b9a6f3d1a06');
      expect(body).not.toContain('minLength');
      expect(body).not.toContain('"blockName":"missing"');
    });
  });
}

// Screenshots of a template update, offered, reviewed and accepted, on
// desktop and phone in both themes, when this names a directory.
const SHOTS = process.env.ROUTINE_TEMPLATE_UPDATE_SCREENSHOT_DIR;

test.describe('template update screenshots', () => {
  test.skip(!SHOTS, 'ROUTINE_TEMPLATE_UPDATE_SCREENSHOT_DIR is not set');
  for (const device of DEVICES)
    for (const theme of ['light', 'dark'])
      test(`${device.name} ${theme}`, async ({ browser }) => {
        const context = await browser.newContext({
          viewport: device.viewport,
          hasTouch: device.touch,
        });
        const page = await context.newPage();
        const shot = (name: string) =>
          page.screenshot({
            path: `${SHOTS}/${name}-${device.name}-${theme}.png`,
          });

        await page.goto(`${UPDATE}&theme=${theme}`, {
          waitUntil: 'networkidle',
        });
        await expect(offer(page)).toBeVisible();
        await shot('popup');

        await offer(page)
          .getByRole('button', { name: 'Review update' })
          .click();
        await expect(updateReview(page)).toBeVisible();
        await shot('review');

        await page.goto(`${UPDATE}&theme=${theme}&stage=filled`, {
          waitUntil: 'networkidle',
        });
        await offer(page)
          .getByRole('button', { name: 'Review update' })
          .click();
        await page
          .getByRole('button', { name: 'Update routine' })
          .last()
          .click();
        await expect(offer(page)).toHaveCount(0);
        await expect(page.getByText('Owned by')).toBeVisible();
        await shot('accepted');
        await context.close();
      });
});
