import { expect, type Page, test } from '@playwright/test';

const fixture = '/tests/functional/crm-shared-mailboxes/index.html';

async function openFixture(page: Page, search = '') {
  await page.routeWebSocket('**', (socket) => socket.close());
  await page.route('https://**', (route) => route.abort());
  await page.route('**/__macro_dev/**', (route) => route.abort());
  await page.goto(`${fixture}${search}`);
}

const removeButton = (page: Page, address: string) =>
  page.getByRole('button', { name: `Remove what ${address} added` });

test('every shared mailbox has its own Remove, which asks with its counts and returns focus', async ({
  page,
}) => {
  await openFixture(page);

  for (const address of [
    'priya@northwind.example',
    'sales@northwind.example',
    'diego@northwind.example',
  ]) {
    await expect(removeButton(page, address)).toBeVisible();
  }
  await expect(page.getByRole('button', { name: /^Options for / })).toHaveCount(
    0
  );
  await expect(page.getByText('Stopped sharing', { exact: true })).toHaveCount(
    1
  );
  await expect(page.getByText('Shares with CRM', { exact: true })).toHaveCount(
    2
  );

  const priya = removeButton(page, 'priya@northwind.example');
  await priya.click();
  const dialog = page.getByRole('dialog');
  await expect(
    dialog.getByText(
      'Remove the 12 companies and 31 people only priya@northwind.example added?'
    )
  ).toBeVisible();
  await expect(
    dialog.getByText('This also stops sharing from this mailbox.', {
      exact: false,
    })
  ).toBeVisible();
  await page.keyboard.press('Escape');
  await expect(dialog).toHaveCount(0);
  await expect(priya).toBeFocused();

  const diego = removeButton(page, 'diego@northwind.example');
  await diego.focus();
  await page.keyboard.press('Enter');
  await expect(
    dialog.getByText(
      'Remove the 6 companies and 14 people only diego@northwind.example added?'
    )
  ).toBeVisible();
  await expect(
    dialog.getByText('This also stops sharing from this mailbox.', {
      exact: false,
    })
  ).toHaveCount(0);
  await dialog.getByRole('button', { name: 'Remove', exact: true }).click();
  await expect(page.locator('[data-removed="link-diego"]')).toHaveCount(1);
  await expect(
    page.locator('[data-feedback="Moved 6 companies and 14 people to Trash."]')
  ).toHaveCount(1);
  await expect(dialog).toHaveCount(0);
  await expect(diego).toBeFocused();
});

test('Remove waits on its counts and keeps focus when nothing is left to remove', async ({
  page,
}) => {
  await openFixture(page, '?hold=1&empty=link-sales');

  const sales = removeButton(page, 'sales@northwind.example');
  await sales.focus();
  await page.keyboard.press('Enter');
  await expect(sales).toBeDisabled();
  await expect(removeButton(page, 'priya@northwind.example')).toBeDisabled();

  await page
    .getByRole('button', { name: 'Finish counting' })
    .dispatchEvent('click');
  await expect(
    page.locator(
      '[data-feedback="Nothing only this mailbox added is left to remove."]'
    )
  ).toHaveCount(1);
  await expect(page.getByRole('dialog')).toHaveCount(0);
  await expect(sales).toBeEnabled();
  await expect(sales).toBeFocused();
});

test('Remove leaves focus where the person moved it while counting', async ({
  page,
}) => {
  await openFixture(page, '?hold=1&empty=link-sales');

  const sales = removeButton(page, 'sales@northwind.example');
  await sales.focus();
  await page.keyboard.press('Enter');
  await expect(sales).toBeDisabled();

  const finish = page.getByRole('button', { name: 'Finish counting' });
  await finish.focus();
  await page.keyboard.press('Enter');
  await expect(
    page.locator(
      '[data-feedback="Nothing only this mailbox added is left to remove."]'
    )
  ).toHaveCount(1);
  await expect(sales).toBeEnabled();
  await expect(finish).toBeFocused();
});

test.describe('on a phone', () => {
  test.use({
    viewport: { width: 390, height: 844 },
    hasTouch: true,
    isMobile: true,
  });

  test('each row taps straight to the confirmation, at touch size', async ({
    page,
  }) => {
    await openFixture(page);

    const diego = removeButton(page, 'diego@northwind.example');
    await expect(diego).toBeVisible();
    const box = await diego.boundingBox();
    expect(box?.height ?? 0).toBeGreaterThanOrEqual(44);

    await diego.tap();
    await expect(
      page
        .getByRole('dialog')
        .getByText(
          'Remove the 6 companies and 14 people only diego@northwind.example added?'
        )
    ).toBeVisible();
  });
});
