import { expect, type Locator, type Page, test } from '@playwright/test';

const fixture = '/tests/functional/crm-contact-email/index.html';

/** Waits two frames so Chromium has rendered the saving state, which is when it drops focus from a disabled control. */
async function expectFocusedWhileSaving(page: Page, button: Locator) {
  await expect(button).toHaveAttribute('data-disabled', '');
  await page.evaluate(
    () =>
      new Promise((resolve) =>
        requestAnimationFrame(() => requestAnimationFrame(resolve))
      )
  );
  await expect(button).toBeFocused();
  await expect(button).toHaveAttribute('aria-disabled', 'true');
  await page.evaluate(() =>
    (window as Window & { releaseSave?: () => void }).releaseSave?.()
  );
}

/**
 * The page's standalone email editor focuses its field shortly after load;
 * wait for that so it does not take focus from the list under test.
 */
async function waitForEditorFocus(page: Page) {
  await expect(
    page
      .getByRole('region', { name: 'Contact email editor' })
      .getByRole('textbox')
  ).toBeFocused();
}

test.beforeEach(async ({ page }) => {
  await page.routeWebSocket('**', (socket) => socket.close());
  await page.route('https://**', (route) => route.abort());
  await page.route('**/__macro_dev/**', (route) => route.abort());
  await page.goto(fixture);
});

test('ContactEmailList renders primary first with no Primary badge and Make primary moves the address to the top while keeping focus', async ({
  page,
}) => {
  const section = page.getByRole('region', { name: 'Contact email list' });
  const group = section.getByRole('group', { name: 'Email' });
  const addressButtons = group.getByRole('button', {
    name: /^Email options for /,
  });
  await expect(addressButtons).toHaveText([
    'first@example.com',
    'second@example.com',
    'third@example.com',
  ]);
  await expect(group).not.toContainText('Primary');
  await expect(
    group.getByRole('button', { name: 'Make first@example.com primary' })
  ).toHaveCount(0);
  await expect(
    group.getByRole('button', { name: 'Make second@example.com primary' })
  ).toHaveCount(1);
  await expect(
    group.getByRole('button', { name: 'Make third@example.com primary' })
  ).toHaveCount(1);

  const thirdAddress = group.getByRole('button', {
    name: 'Email options for third@example.com',
  });
  await thirdAddress.hover();
  await group
    .getByRole('button', { name: 'Make third@example.com primary' })
    .click();

  await expect(addressButtons).toHaveText([
    'third@example.com',
    'second@example.com',
    'first@example.com',
  ]);
  await expect(
    group.getByRole('button', { name: 'Make third@example.com primary' })
  ).toHaveCount(0);
  await expect(
    group.getByRole('button', { name: 'Make first@example.com primary' })
  ).toHaveCount(1);
  await expect(thirdAddress).toBeFocused();
});

test('ContactEmailEditor renders the primary address first with no Primary badge', async ({
  page,
}) => {
  const section = page.getByRole('region', { name: 'Contact email editor' });
  const list = section.getByRole('list', { name: 'Email' });
  await expect(list.getByRole('listitem')).toHaveText([
    'first@example.com',
    'second@example.com',
  ]);
  await expect(list).not.toContainText('Primary');
  await expect(
    list.getByRole('button', { name: 'Make first@example.com primary' })
  ).toHaveCount(0);
  await expect(
    list.getByRole('button', { name: 'Make second@example.com primary' })
  ).toHaveCount(1);
});

test('Add email lets Home and End move the caret in the address', async ({
  page,
}) => {
  await page
    .getByRole('region', { name: 'Contact email list' })
    .getByRole('button', { name: 'Add email', exact: true })
    .click();
  const input = page.getByRole('textbox', { name: 'Email' });
  await expect(input).toBeFocused();

  await page.keyboard.type('am@example');
  await page.keyboard.press('Home');
  await page.keyboard.type('s');
  await page.keyboard.press('End');
  await page.keyboard.type('.com');
  await expect(input).toHaveValue('sam@example.com');

  await page.keyboard.press('Shift+Home');
  await page.keyboard.type('x');
  await expect(input).toHaveValue('x');
});

test('CompanyDomainList renders the primary domain first with no Primary badge', async ({
  page,
}) => {
  const section = page.getByRole('region', { name: 'Company domain list' });
  const group = section.getByRole('group', { name: 'Domains' });
  const domainButtons = group.getByRole('button', {
    name: /^Domain options for /,
  });
  await expect(domainButtons).toHaveText([
    'primary.example',
    'secondary.example',
  ]);
  await expect(group).not.toContainText('Primary');
});

test('CompanyDomainList opens each domain’s website in a new tab and copies its link, by pointer and by keyboard', async ({
  page,
  context,
}) => {
  await context.route(/^https:\/\/(primary|secondary)\.example\//, (route) =>
    route.fulfill({ contentType: 'text/html', body: '<title>Website</title>' })
  );
  const group = page
    .getByRole('region', { name: 'Company domain list' })
    .getByRole('group', { name: 'Domains' });
  const copiedLinks = page.getByTestId('copied-links');

  await group
    .getByRole('button', { name: 'Domain options for secondary.example' })
    .hover();
  const openSecondary = group.getByRole('link', {
    name: 'Open secondary.example',
  });
  await expect(openSecondary).toHaveAttribute(
    'href',
    'https://secondary.example'
  );
  const secondarySite = context.waitForEvent('page');
  await openSecondary.click();
  await expect(await secondarySite).toHaveURL('https://secondary.example/');
  const copySecondary = group.getByRole('button', {
    name: 'Copy link to secondary.example',
  });
  await copySecondary.click();
  await expect(copiedLinks).toHaveText('https://secondary.example');
  await expect(copySecondary.locator('[data-copy-feedback]')).toHaveCount(1);

  await group
    .getByRole('button', { name: 'Domain options for primary.example' })
    .focus();
  await page.keyboard.press('Tab');
  await expect(
    group.getByRole('button', { name: 'Remove primary.example' })
  ).toBeFocused();
  await page.keyboard.press('Tab');
  await expect(
    group.getByRole('link', { name: 'Open primary.example' })
  ).toBeFocused();
  const primarySite = context.waitForEvent('page');
  await page.keyboard.press('Enter');
  await expect(await primarySite).toHaveURL('https://primary.example/');
  await page.keyboard.press('Tab');
  await expect(
    group.getByRole('button', { name: 'Copy link to primary.example' })
  ).toBeFocused();
  await page.keyboard.press('Enter');
  await expect(copiedLinks).toHaveText(
    'https://secondary.example https://primary.example'
  );
});

test.describe('on a phone', () => {
  test.use({
    viewport: { width: 390, height: 844 },
    hasTouch: true,
    isMobile: true,
  });

  test('CompanyDomainList shows each domain’s Open website and Copy link without hover', async ({
    page,
  }) => {
    await page.evaluate(() =>
      document.documentElement.setAttribute('data-touch-device', 'true')
    );
    const group = page
      .getByRole('region', { name: 'Company domain list' })
      .getByRole('group', { name: 'Domains' });

    for (const domain of ['primary.example', 'secondary.example']) {
      await expect(
        group.getByRole('link', { name: `Open ${domain}` })
      ).toBeVisible();
      await expect(
        group.getByRole('button', { name: `Copy link to ${domain}` })
      ).toBeVisible();
    }
    await group
      .getByRole('button', { name: 'Copy link to secondary.example' })
      .tap();
    await expect(page.getByTestId('copied-links')).toHaveText(
      'https://secondary.example'
    );
  });
});

for (const [device, viewport] of [
  ['phone', { width: 390, height: 844 }],
  ['tablet', { width: 820, height: 1180 }],
] as const) {
  test.describe(`${device} value sheets`, () => {
    test.use({ viewport, hasTouch: true, isMobile: true });

    for (const { region, value, add, sheet, field } of [
      {
        region: 'Contact email list',
        value: 'Email options for first@example.com',
        add: 'Add email',
        sheet: 'Email',
        field: 'Email',
      },
      {
        region: 'Company domain list',
        value: 'Domain options for primary.example',
        add: 'Add domain',
        sheet: 'Domains',
        field: 'Domain',
      },
    ] as const) {
      test(`${device} ${region} sheet holds focus itself, from a value or ${add}, so its field raises no keyboard`, async ({
        page,
      }) => {
        const list = page.getByRole('region', { name: region });
        for (const opener of [value, add]) {
          await list.getByRole('button', { name: opener, exact: true }).tap();
          const dialog = page.getByRole('dialog', { name: sheet });
          const input = dialog.getByRole('textbox', { name: field });
          await expect(input).toBeVisible();
          await expect(dialog).toBeFocused();
          await expect(input).not.toBeFocused();
          await page.keyboard.press('Escape');
          await expect(dialog).toHaveCount(0);
        }
      });
    }
  });
}

/** Waits for every sheet to finish sliding, as a person would. */
const settled = (page: Page) =>
  expect(page.locator('[data-transitioning]')).toHaveCount(0);

for (const [device, viewport] of [
  ['phone', { width: 390, height: 844 }],
  ['tablet', { width: 820, height: 1180 }],
] as const) {
  test.describe(`${device} Show details`, () => {
    test.use({ viewport, hasTouch: true, isMobile: true });

    test.beforeEach(async ({ page }) => {
      await page.goto(`${fixture}?details=1`);
      await page.evaluate(() =>
        document.documentElement.setAttribute('data-touch-device', 'true')
      );
      await page.getByRole('button', { name: 'Show details' }).tap();
      await expect(
        page.getByRole('dialog', { name: 'Item details' })
      ).toBeFocused();
      await settled(page);
    });

    const focusInside = (locator: Locator) =>
      locator.evaluate((element) => element.contains(document.activeElement));

    for (const { opener, name, field } of [
      { opener: 'Add email', name: 'Email', field: 'Email' },
      {
        opener: 'Domain options for primary.example',
        name: 'Domains',
        field: 'Domain',
      },
    ] as const) {
      test(`${device} Escape in the ${name} dialog from ${opener} closes only that dialog`, async ({
        page,
      }) => {
        const details = page.getByRole('dialog', { name: 'Item details' });
        const trigger = details.getByRole('button', {
          name: opener,
          exact: true,
        });
        const dialog = page.getByRole('dialog', { name, exact: true });

        await trigger.focus();
        await page.keyboard.press('Enter');
        await expect(dialog).toBeFocused();
        await settled(page);
        await page.keyboard.press('Escape');
        await expect(dialog).toHaveCount(0);
        await expect(trigger).toBeFocused();
        await expect(details).toBeVisible();

        await trigger.tap();
        await settled(page);
        const input = dialog.getByRole('textbox', { name: field });
        await input.tap();
        await expect(input).toBeFocused();
        await page.keyboard.press('Escape');
        await expect(dialog).toHaveCount(0);
        await expect.poll(() => focusInside(details)).toBe(true);
        await expect(details).toBeVisible();
      });
    }

    test(`${device} Escape in the company dialog from Show details closes only that dialog`, async ({
      page,
    }) => {
      const details = page.getByRole('dialog', { name: 'Item details' });
      const trigger = details.getByRole('button', {
        name: 'Change contact company',
      });
      await trigger.focus();
      await page.keyboard.press('Enter');
      const dialog = page.getByRole('dialog', { name: 'Company' });
      const remove = dialog.getByRole('button', { name: 'Remove company' });
      await settled(page);
      await remove.focus();
      await expect(remove).toBeFocused();
      await page.keyboard.press('Escape');
      await expect(dialog).toHaveCount(0);
      await expect(trigger).toBeFocused();
      await expect(details).toBeVisible();
    });

    test(`${device} Cancel closes the company dialog of a company that can only be removed`, async ({
      page,
    }) => {
      const details = page.getByRole('dialog', { name: 'Item details' });
      await details
        .getByRole('button', { name: 'Change contact company' })
        .tap();
      const dialog = page.getByRole('dialog', { name: 'Company' });
      await settled(page);
      await expect(
        dialog.getByRole('button', { name: 'Remove company' })
      ).toBeVisible();
      await dialog.getByRole('button', { name: 'Cancel' }).tap();
      await expect(dialog).toHaveCount(0);
      await expect(details).toBeVisible();
    });
  });
}

test('keeps keyboard focus on Remove while an address remove saves and after it is refused', async ({
  page,
}) => {
  await page.goto(`${fixture}?refuse=HTTP_ERROR&hold`);
  const group = page
    .getByRole('region', { name: 'Contact email list' })
    .getByRole('group', { name: 'Email' });
  const remove = group.getByRole('button', {
    name: 'Remove second@example.com',
  });

  await waitForEditorFocus(page);
  await remove.focus();
  await page.keyboard.press('Enter');

  await expectFocusedWhileSaving(page, remove);
  await expect(group.getByRole('alert')).toHaveText('error');
  await expect(remove).toBeFocused();
});

test('moves keyboard focus to Add email as soon as a removed address leaves the list', async ({
  page,
}) => {
  await page.goto(`${fixture}?refresh=hold`);
  const group = page
    .getByRole('region', { name: 'Contact email list' })
    .getByRole('group', { name: 'Email' });
  const remove = group.getByRole('button', {
    name: 'Remove second@example.com',
  });
  const add = group.getByRole('button', { name: 'Add email', exact: true });

  await waitForEditorFocus(page);
  await remove.focus();
  await page.keyboard.press('Enter');
  await expect(remove).toHaveCount(0);
  await expect(add).toBeFocused();
  await expect(add).toHaveAttribute('aria-disabled', 'true');

  await page.evaluate(() =>
    (window as Window & { releaseSave?: () => void }).releaseSave?.()
  );
  await expect(add).toBeFocused();
});

test('leaves focus where it was moved while a removed address saves', async ({
  page,
}) => {
  await page.goto(`${fixture}?refresh=hold`);
  const group = page
    .getByRole('region', { name: 'Contact email list' })
    .getByRole('group', { name: 'Email' });
  const remove = group.getByRole('button', {
    name: 'Remove second@example.com',
  });
  const other = group.getByRole('button', {
    name: 'Remove third@example.com',
  });

  await waitForEditorFocus(page);
  await remove.focus();
  await page.keyboard.press('Enter');
  await expect(remove).toHaveCount(0);
  await other.focus();

  await page.evaluate(() =>
    (window as Window & { releaseSave?: () => void }).releaseSave?.()
  );
  await expect(other).not.toHaveAttribute('aria-disabled');
  await expect(other).toBeFocused();
});

test('keeps keyboard focus on Add while an address saves and after it is refused', async ({
  page,
}) => {
  await page.goto(`${fixture}?refuse=HTTP_ERROR&hold`);
  const editor = page.getByRole('region', { name: 'Contact email editor' });
  const form = editor.getByRole('form', { name: 'Add email', exact: true });
  const input = form.getByRole('textbox');
  // The editor focuses the field once it opens; wait so that focus is not
  // taken back from Add.
  await expect(input).toBeFocused();
  await input.fill('new@example.com');
  // Located by its form: the button reads Saving… while the save runs.
  const add = form.locator('button[type="submit"]');

  await add.focus();
  await page.keyboard.press('Enter');

  await expectFocusedWhileSaving(page, add);
  await expect(editor.getByRole('alert')).toHaveText('error');
  await expect(add).toBeFocused();
});
