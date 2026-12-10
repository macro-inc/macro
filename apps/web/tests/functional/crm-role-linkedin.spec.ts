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
