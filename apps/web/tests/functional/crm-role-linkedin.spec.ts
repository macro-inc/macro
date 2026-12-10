import { expect, type Locator, type Page, test } from '@playwright/test';

const fixture = '/tests/functional/crm-role-linkedin/index.html';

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
const tryAgain = 'Could not save this change. Try again.';

async function stubNetwork(page: Page) {
  await page.routeWebSocket('**', (socket) => socket.close());
  await page.route('https://**', (route) => route.abort());
  await page.route('**/__macro_dev/**', (route) => route.abort());
}

const fields = [
  {
    add: 'Add role',
    label: 'Role',
    value: 'Head of Sales',
    invalidMessage: 'Enter a role of up to 100 characters.',
  },
  {
    add: 'Add LinkedIn',
    label: 'LinkedIn',
    value: 'linkedin.com/in/example',
    invalidMessage:
      'Enter a LinkedIn profile link, such as linkedin.com/in/name.',
  },
] as const;

test.use({ locale: 'en-US' });

for (const field of fields) {
  test(`outlines the ${field.label} value only when a refused save says it is invalid, and keeps it`, async ({
    page,
  }) => {
    await stubNetwork(page);
    for (const [code, message, invalid] of [
      ['HTTP_ERROR', tryAgain, 'false'],
      ['FORBIDDEN', tryAgain, 'false'],
      ['BAD_REQUEST', field.invalidMessage, 'true'],
    ] as const) {
      await page.goto(`${fixture}?refuse=${code}`);
      await page.getByRole('button', { name: field.add, exact: true }).click();
      const input = page.getByRole('textbox', {
        name: field.label,
        exact: true,
      });
      await input.pressSequentially(field.value);
      await input.press('Enter');
      await expect(page.getByRole('alert')).toHaveText(message);
      await expect(input).toHaveAttribute('aria-invalid', invalid);
      await expect(input).toHaveValue(field.value);
    }
  });
}

for (const field of [
  { remove: 'Remove role', query: 'role=Owner' },
  {
    remove: 'Remove LinkedIn',
    query: `linkedin=${encodeURIComponent('linkedin.com/in/example')}`,
  },
] as const) {
  test(`keeps keyboard focus on ${field.remove} while a remove saves and after it is refused`, async ({
    page,
  }) => {
    await stubNetwork(page);
    await page.goto(`${fixture}?${field.query}&refuse=HTTP_ERROR&hold`);
    const remove = page.getByRole('button', {
      name: field.remove,
      exact: true,
    });

    await remove.focus();
    await page.keyboard.press('Enter');

    await expectFocusedWhileSaving(page, remove);
    await expect(page.getByRole('alert')).toHaveText(tryAgain);
    await expect(remove).toBeFocused();
  });
}

test.describe('LinkedIn field', () => {
  test.beforeEach(async ({ page }) => {
    await stubNetwork(page);
    await page.goto(fixture);
    await page
      .getByRole('button', { name: 'Add LinkedIn', exact: true })
      .click();
  });

  const input = (page: Page) =>
    page.getByRole('textbox', { name: 'LinkedIn', exact: true });

  test('checks the link from the first blur and never sends one the server would refuse', async ({
    page,
  }) => {
    const field = input(page);
    await expect(field).toHaveAttribute('placeholder', 'linkedin.com/in/name');
    await expect(field).toHaveAttribute('maxlength', '2048');

    await field.pressSequentially('example.com/in/ada');
    await expect(page.getByRole('alert')).toHaveCount(0);
    await expect(field).toHaveAttribute('aria-invalid', 'false');

    await page.keyboard.press('Tab');
    await expect(
      page.getByRole('button', { name: 'Save', exact: true })
    ).toBeFocused();
    await expect(page.getByRole('alert')).toHaveText(
      'Enter a LinkedIn profile link, such as linkedin.com/in/name.'
    );
    await expect(field).toHaveAttribute('aria-invalid', 'true');

    await page.keyboard.press('Enter');
    await expect(field).toBeFocused();
    await expect(page.getByTestId('linkedin-saves')).toHaveText('');

    await field.fill('linkedin.com/company/acme');
    await field.press('Enter');
    await expect(page.getByRole('alert')).toBeVisible();
    await expect(page.getByTestId('linkedin-saves')).toHaveText('');

    await field.fill('uk.linkedin.com/in/ada?trk=public');
    await expect(page.getByRole('alert')).toHaveCount(0);
    await expect(field).toHaveAttribute('aria-invalid', 'false');
    await field.press('Enter');
    await expect(page.getByTestId('linkedin-saves')).toHaveText(
      'uk.linkedin.com/in/ada?trk=public'
    );
  });

  test('refuses an empty link on Save without sending it', async ({ page }) => {
    await input(page).press('Enter');
    await expect(page.getByRole('alert')).toHaveText(
      'Enter a LinkedIn profile link, such as linkedin.com/in/name.'
    );
    await expect(input(page)).toHaveAttribute('aria-invalid', 'true');
    await expect(page.getByTestId('linkedin-saves')).toHaveText('');
  });

  test('drops spaces as they are typed or pasted, keeping the caret', async ({
    page,
  }) => {
    const field = input(page);
    await field.pressSequentially('linkedin.com/in/ a');
    await expect(field).toHaveValue('linkedin.com/in/a');
    await page.keyboard.insertText('d a ');
    await expect(field).toHaveValue('linkedin.com/in/ada');
    await page.keyboard.insertText('\u200B');
    await expect(field).toHaveValue('linkedin.com/in/ada');
    await page.keyboard.press('Home');
    await page.keyboard.insertText(' https:// ');
    await expect(field).toHaveValue('https://linkedin.com/in/ada');
    await page.keyboard.type('x');
    await expect(field).toHaveValue('https://xlinkedin.com/in/ada');
  });

  test('moves the caret with Home, End and the arrows', async ({ page }) => {
    const field = input(page);
    await field.pressSequentially('linkedin.com/in/ad');
    await page.keyboard.press('Home');
    await page.keyboard.type('www.');
    await page.keyboard.press('End');
    await page.keyboard.type('a');
    await page.keyboard.press('ArrowLeft');
    await page.keyboard.press('ArrowLeft');
    await page.keyboard.type('-');
    await expect(field).toHaveValue('www.linkedin.com/in/a-da');
  });
});

for (const field of fields) {
  test(`keeps keyboard focus on Save while a ${field.label} value saves and after it is refused`, async ({
    page,
  }) => {
    await stubNetwork(page);
    await page.goto(`${fixture}?refuse=HTTP_ERROR&hold`);
    await page.getByRole('button', { name: field.add, exact: true }).click();
    const input = page.getByRole('textbox', {
      name: field.label,
      exact: true,
    });
    // The editor focuses the field once it opens; wait so that focus is not
    // taken back from Save.
    await expect(input).toBeFocused();
    await input.pressSequentially(field.value);
    // Located by its form: the button reads Saving… while the save runs.
    const save = page
      .getByRole('form', { name: field.label, exact: true })
      .locator('button[type="submit"]');

    await save.focus();
    await page.keyboard.press('Enter');

    await expectFocusedWhileSaving(page, save);
    await expect(page.getByRole('alert')).toHaveText(tryAgain);
    await expect(save).toBeFocused();
  });
}

test('sends one LinkedIn save when Save or Enter is pressed again while it saves', async ({
  page,
}) => {
  await stubNetwork(page);
  await page.goto(`${fixture}?refuse=HTTP_ERROR&hold`);
  await page.getByRole('button', { name: 'Add LinkedIn', exact: true }).click();
  const input = page.getByRole('textbox', { name: 'LinkedIn', exact: true });
  await expect(input).toBeFocused();
  await input.pressSequentially('linkedin.com/in/example');
  const save = page
    .getByRole('form', { name: 'LinkedIn', exact: true })
    .locator('button[type="submit"]');

  await save.focus();
  await page.keyboard.press('Enter');
  await expect(save).toHaveAttribute('data-disabled', '');
  await page.keyboard.press('Enter');
  await input.press('Enter');
  await page.evaluate(() =>
    (window as Window & { releaseSave?: () => void }).releaseSave?.()
  );

  await expect(page.getByRole('alert')).toHaveText(tryAgain);
  await expect(page.getByTestId('linkedin-saves')).toHaveText(
    'linkedin.com/in/example'
  );
});
