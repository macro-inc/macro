import { expect, type Page, test } from '@playwright/test';

async function open(page: Page) {
  await page.routeWebSocket('**', (socket) => socket.close());
  await page.route('https://**', (route) => route.abort());
  await page.route('**/__macro_dev/**', (route) => route.abort());
  await page.goto('/tests/functional/database-cell-saving/index.html');
}

async function rename(page: Page, from: string, to: string) {
  await page.getByRole('button', { name: `Name: ${from}` }).click();
  const input = page.getByRole('textbox', { name: 'Edit Name' });
  await input.fill(to);
  await input.press('Enter');
}

const cell = (page: Page, name: RegExp) =>
  page
    .getByRole('gridcell')
    .filter({ has: page.getByRole('button', { name }) });

test('a table cell shows it is saving until the write is saved', async ({
  page,
}) => {
  await open(page);
  await rename(page, 'Acme renewal', 'Acme renewal 2026');
  const edited = cell(page, /^Name: Acme renewal 2026/);
  await expect(edited).toHaveAttribute('aria-busy', 'true');
  const [row, column] = await edited.evaluate((element) => [
    element.getAttribute('data-grid-row'),
    element.getAttribute('data-grid-column'),
  ]);
  // The editor replaces the cell's button, so find the cell by its place.
  const saving = page.locator(
    `[role="gridcell"][data-grid-row="${row}"][data-grid-column="${column}"]`
  );
  await expect(saving.locator('> :first-child')).toHaveCSS('opacity', '0.6');
  await expect(cell(page, /^Stage: Lead/).first()).not.toHaveAttribute(
    'aria-busy'
  );
  await saving.getByRole('button').click();
  await expect(page.getByRole('textbox', { name: 'Edit Name' })).toBeVisible();
  await expect(saving.locator('> :first-child')).toHaveCSS('opacity', '1');
  await page.keyboard.press('Escape');
  await expect(saving.locator('> :first-child')).toHaveCSS('opacity', '0.6');
  await page.evaluate(() => Reflect.get(window, 'releaseWrites')());
  await expect(saving).not.toHaveAttribute('aria-busy');
  await expect(saving.locator('> :first-child')).toHaveCSS('opacity', '1');
});

for (const action of ['Retry', 'Dismiss save error']) {
  test(`${action} on a refused edit returns focus to its cell`, async ({
    page,
  }) => {
    await open(page);
    await page.evaluate(() => Reflect.set(window, 'failWrites', true));
    await rename(page, 'Globex pilot', 'Globex rollout');
    await expect(page.getByText('Could not save Name.')).toBeVisible();
    const button = page.getByRole('button', { name: action });
    await expect(button).toBeEnabled();
    await button.focus();
    await page.keyboard.press('Enter');
    const edited = cell(page, /^Name: Globex/);
    await expect
      .poll(() =>
        edited.evaluate((element) => element.contains(document.activeElement))
      )
      .toBe(true);
  });
}

test('a table sends each edit while the edit before it is read back', async ({
  page,
}) => {
  await open(page);
  await page.evaluate(() => {
    Reflect.set(window, 'answerWrites', true);
    Reflect.set(window, 'holdReads', true);
  });
  await rename(page, 'Acme renewal', 'Acme renewal 2026');
  // Enter saves and opens the next record's Name.
  const editor = page.getByRole('textbox', { name: 'Edit Name' });
  await editor.fill('Globex rollout');
  await editor.press('Enter');
  await page.keyboard.press('Escape');
  await rename(page, 'Acme renewal 2026', 'Acme renewal 2027');
  await page.keyboard.press('Escape');
  await expect
    .poll(() => page.evaluate(() => Reflect.get(window, 'writesSent')))
    .toBe(3);
  const acme = cell(page, /^Name: Acme renewal 2027/);
  const globex = cell(page, /^Name: Globex rollout/);
  await expect(acme).toHaveAttribute('aria-busy', 'true');
  await expect(globex).toHaveAttribute('aria-busy', 'true');
  await page.evaluate(() => {
    Reflect.set(window, 'holdReads', false);
    Reflect.get(window, 'releaseReads')();
  });
  await expect(acme).not.toHaveAttribute('aria-busy');
  await expect(globex).not.toHaveAttribute('aria-busy');
});

test('Discard draft leaves focus on a cell the arrow keys move from', async ({
  page,
}) => {
  await open(page);
  await page.evaluate(() => Reflect.set(window, 'loseCreates', true));
  await page.getByRole('button', { name: /^Name: Empty/ }).click();
  const input = page.getByRole('textbox', { name: 'Edit Name' });
  await input.fill('Initech trial');
  await input.press('Enter');
  await expect(page.getByText('This row may already be saved.')).toBeVisible();
  const discard = page.getByRole('button', { name: 'Discard draft' });
  await expect(discard).toBeEnabled();
  await discard.focus();
  await page.keyboard.press('Enter');
  await expect(page.getByText('This row may already be saved.')).toBeHidden();
  const focusedCell = () =>
    page.evaluate(
      () =>
        document.activeElement
          ?.closest('[role="gridcell"]')
          ?.getAttribute('data-grid-row') ?? null
    );
  await expect.poll(focusedCell).not.toBeNull();
  const before = await focusedCell();
  await page.keyboard.press('ArrowUp');
  await expect.poll(focusedCell).toBe(String(Number(before) - 1));
});

for (const device of ['desktop keyboard', 'phone touch'] as const) {
  test.describe(device, () => {
    if (device === 'phone touch')
      test.use({ viewport: { width: 390, height: 844 }, hasTouch: true });

    test('focus lands on a cell when the refresh notice clears', async ({
      page,
    }) => {
      await open(page);
      await page.evaluate(() => Reflect.set(window, 'failRefreshes', true));
      await rename(page, 'Acme renewal', 'Acme expansion');
      await page.evaluate(() => Reflect.get(window, 'releaseWrites')());
      const notice = page.getByText('The latest data could not be refreshed.');
      await expect(notice).toBeVisible();
      await page.evaluate(() => Reflect.set(window, 'failRefreshes', false));
      const refresh = page.getByRole('button', { name: 'Refresh' });
      if (device === 'phone touch') await refresh.tap();
      else {
        await refresh.focus();
        await page.keyboard.press('Enter');
      }
      await expect(notice).toBeHidden();
      const focusedRow = () =>
        page.evaluate(
          () =>
            document.activeElement
              ?.closest('[role="gridcell"]')
              ?.getAttribute('data-grid-row') ?? null
        );
      await expect.poll(focusedRow).not.toBeNull();
      if (device === 'desktop keyboard') {
        const before = await focusedRow();
        await page.keyboard.press('ArrowUp');
        await expect.poll(focusedRow).toBe(String(Number(before) - 1));
      }
    });
  });
}
