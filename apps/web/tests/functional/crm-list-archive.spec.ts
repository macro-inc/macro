import { expect, type Locator, type Page, test } from '@playwright/test';

const fixture = '/tests/functional/crm-list-archive/index.html';

test.beforeEach(async ({ page }) => {
  await page.routeWebSocket('**', (socket) => socket.close());
  await page.route('https://**', (route) => route.abort());
  await page.route('**/__macro_dev/**', (route) => route.abort());
});

for (const device of ['phone', 'desktop'] as const) {
  test.describe(device, () => {
    if (device === 'phone') {
      test.use({ viewport: { width: 390, height: 844 }, hasTouch: true });
    } else {
      test.use({ viewport: { width: 1280, height: 800 }, hasTouch: false });
    }

    const press = (button: Locator) =>
      device === 'phone' ? button.tap() : button.click();
    const writes = (page: Page) => page.locator('[data-writes]');

    test('a list archive stays in progress until the server answers, and a refused one can be tried again', async ({
      page,
    }) => {
      await page.goto(fixture);
      await page.getByRole('button', { name: 'Archive Acme' }).focus();
      await page.keyboard.press('Enter');

      const dialog = page.getByRole('dialog', { name: 'Archive company?' });
      await expect(dialog).toContainText('Archive Acme for your team.');
      const confirm = dialog.getByRole('button', { name: 'Archive' });
      await press(confirm);
      await expect(writes(page)).toHaveText('1');
      await expect(confirm).toBeDisabled();
      if (device === 'desktop') {
        await expect(confirm).toHaveAttribute('aria-busy', 'true');
      }
      await page.keyboard.press('Escape');
      await expect(dialog).toBeVisible();

      await page.locator('[data-refuse]').dispatchEvent('click');
      await expect(dialog.getByRole('alert')).toHaveText(
        'Could not save the change. Try again or cancel.'
      );
      await expect(confirm).toBeEnabled();
      await expect(
        page.locator('[data-record="co-acme"][data-hidden]')
      ).toHaveCount(0);

      if (device === 'desktop') {
        await expect(confirm).toBeFocused();
        await page.keyboard.press('Enter');
      } else {
        await press(confirm);
      }
      await expect(writes(page)).toHaveText('2');
      await expect(dialog.getByRole('alert')).toHaveCount(0);
      await expect(confirm).toBeDisabled();
      await page.locator('[data-answer]').dispatchEvent('click');
      await expect(dialog).toHaveCount(0);
      await expect(page.locator('[data-record="co-acme"]')).toHaveAttribute(
        'data-hidden',
        ''
      );
      await expect(page.locator('[data-record="co-globex"]')).toHaveAttribute(
        'data-focused',
        ''
      );
      await expect(
        page.getByRole('button', { name: 'Archive Globex' })
      ).toBeFocused();
    });

    test('cancelling a refused list archive gives the keyboard back to its row', async ({
      page,
    }) => {
      await page.goto(fixture);
      await press(page.getByRole('button', { name: 'Archive Acme' }));
      const dialog = page.getByRole('dialog', { name: 'Archive company?' });
      await press(dialog.getByRole('button', { name: 'Archive' }));
      await expect(writes(page)).toHaveText('1');
      await page.locator('[data-refuse]').dispatchEvent('click');
      await expect(dialog.getByRole('alert')).toBeVisible();

      await press(dialog.getByRole('button', { name: 'Cancel' }));
      await expect(dialog).toHaveCount(0);
      await expect(
        page.getByRole('button', { name: 'Archive Acme' })
      ).toBeFocused();
      await expect(
        page.locator('[data-record="co-acme"][data-hidden]')
      ).toHaveCount(0);
    });

    test('a list restore stays in progress until the server answers', async ({
      page,
    }) => {
      await page.goto(fixture);
      await press(page.getByRole('button', { name: 'Restore Initech' }));

      const dialog = page.getByRole('dialog', { name: 'Restore company?' });
      const confirm = dialog.getByRole('button', { name: 'Restore' });
      await press(confirm);
      await expect(confirm).toBeDisabled();
      await expect(dialog).toBeVisible();
      await page.locator('[data-answer]').dispatchEvent('click');
      await expect(dialog).toHaveCount(0);
      await expect(
        page.locator('[data-record="co-initech"][data-hidden]')
      ).toHaveCount(0);
    });

    test('one confirmation archives a selection of companies, and trying again sends only the refused ones', async ({
      page,
    }) => {
      await page.goto(fixture);
      for (const name of ['Acme', 'Globex', 'Umbrella'])
        await press(page.getByRole('checkbox', { name: `Select ${name}` }));
      const selection = page.getByRole('region', { name: 'Selection' });
      await expect(selection.getByRole('button')).toHaveText(['Archive']);
      await press(selection.getByRole('button', { name: 'Archive' }));

      const dialog = page.getByRole('dialog');
      await expect(dialog).toHaveAccessibleName('Archive 3 companies?');
      const confirm = dialog.getByRole('button', { name: 'Archive' });
      await press(confirm);
      await expect(writes(page)).toHaveText('2');
      await expect(confirm).toBeDisabled();
      await page.locator('[data-answer]').dispatchEvent('click');
      await expect(writes(page)).toHaveText('3');
      await page.locator('[data-refuse]').dispatchEvent('click');
      await page.locator('[data-answer]').dispatchEvent('click');

      await expect(dialog.getByRole('alert')).toHaveText(
        'Could not save 1 record. Try again or cancel.'
      );
      await expect(dialog).toHaveAccessibleName('Archive company?');
      await expect(dialog).toContainText('Archive Globex for your team.');
      await expect(page.locator('[data-record][data-hidden]')).toHaveCount(5);
      await expect(
        page.locator('[data-record="co-globex"][data-hidden]')
      ).toHaveCount(0);

      await press(confirm);
      await expect(writes(page)).toHaveText('4');
      await page.locator('[data-answer]').dispatchEvent('click');
      await expect(dialog).toHaveCount(0);
      for (const id of ['co-acme', 'co-globex', 'co-umbrella'])
        await expect(page.locator(`[data-record="${id}"]`)).toHaveAttribute(
          'data-hidden',
          ''
        );
      await expect(selection).toHaveCount(0);
    });

    test('a selection offers Archive for its shown records and Restore for its archived ones, never across companies and people', async ({
      page,
    }) => {
      await page.goto(fixture);
      await press(page.getByRole('checkbox', { name: 'Select Acme' }));
      await press(page.getByRole('checkbox', { name: 'Select Initech' }));
      const selection = page.getByRole('region', { name: 'Selection' });
      await expect(selection.getByRole('button')).toHaveText([
        'Archive',
        'Restore',
      ]);

      await press(selection.getByRole('button', { name: 'Restore' }));
      const dialog = page.getByRole('dialog');
      await expect(dialog).toHaveAccessibleName('Restore company?');
      await expect(dialog).toContainText('Restore Initech');
      await press(dialog.getByRole('button', { name: 'Cancel' }));
      await expect(dialog).toHaveCount(0);

      await press(page.getByRole('checkbox', { name: 'Select Ada' }));
      await expect(selection.getByRole('button')).toHaveCount(0);
    });

    test('restoring people leaves one archived with their company and says why', async ({
      page,
    }) => {
      await page.goto(fixture);
      await press(page.getByRole('checkbox', { name: 'Select Bo' }));
      await press(page.getByRole('checkbox', { name: 'Select Cy' }));
      const selection = page.getByRole('region', { name: 'Selection' });
      await press(selection.getByRole('button', { name: 'Restore' }));

      const dialog = page.getByRole('dialog');
      await expect(dialog).toHaveAccessibleName('Restore 2 people?');
      await press(dialog.getByRole('button', { name: 'Restore' }));
      await expect(writes(page)).toHaveText('1');
      await page.locator('[data-answer]').dispatchEvent('click');
      await expect(dialog).toHaveCount(0);
      await expect(
        page.locator('[data-record="ct-bo"][data-hidden]')
      ).toHaveCount(0);
      await expect(page.locator('[data-record="ct-cy"]')).toHaveAttribute(
        'data-hidden',
        ''
      );
      await expect(
        page.getByText(
          '1 person is archived with their company. Restore the company first.'
        )
      ).toBeVisible();
    });

    test("one tap on the confirmation archives a company from its row's actions sheet", async ({
      page,
    }) => {
      test.skip(
        device === 'desktop',
        'The actions sheet is the phone row menu'
      );
      await page.goto(fixture);
      await press(page.getByRole('button', { name: 'Actions for Acme' }));
      const sheet = page.getByRole('dialog', { name: 'Entity actions' });
      await press(sheet.getByRole('button', { name: 'Archive' }));

      const dialog = page.getByRole('dialog', { name: 'Archive company?' });
      await press(dialog.getByRole('button', { name: 'Archive' }));
      await expect(writes(page)).toHaveText('1');
      await expect(sheet).toHaveCount(0);
      await page.locator('[data-answer]').dispatchEvent('click');
      await expect(dialog).toHaveCount(0);
      await expect(page.locator('[data-record="co-acme"]')).toHaveAttribute(
        'data-hidden',
        ''
      );
    });
  });
}
