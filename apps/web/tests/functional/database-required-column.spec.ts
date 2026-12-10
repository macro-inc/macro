import { expect, type Page, test } from '@playwright/test';

async function open(page: Page) {
  await page.routeWebSocket('**', (socket) => socket.close());
  await page.route('https://**', (route) => route.abort());
  await page.route('**/__macro_dev/**', (route) => route.abort());
  await page.goto('/tests/functional/database-required-column/index.html');
}

const writes = (page: Page) =>
  page.evaluate(() => structuredClone(Reflect.get(window, 'writes')));

async function expectWaitingForCompany(page: Page) {
  const notes = page.getByRole('button', { name: /^Notes: Kickoff/ });
  await expect(notes).toBeVisible();
  const cell = page.getByRole('gridcell').filter({ has: notes });
  await expect(cell).not.toHaveAttribute('aria-busy');
  // A saving cell dims its content, the cell's first child.
  await expect(cell.locator('> :first-child')).toHaveCSS('opacity', '1');
  await expect(
    page.getByRole('button', { name: /^Company: Required/ })
  ).toBeVisible();
  await expect(page.getByRole('alert')).toHaveCount(0);
  expect(await writes(page)).toEqual([]);
}

test.describe('desktop keyboard', () => {
  test.use({ viewport: { width: 1280, height: 800 } });

  test('a new row waits for its Company and keeps what was typed', async ({
    page,
  }) => {
    await open(page);
    await page.getByRole('button', { name: /^Notes: Empty/ }).click();
    await page.keyboard.type('Kickoff');
    await page.keyboard.press('Enter');
    await page.keyboard.press('Escape');
    await expectWaitingForCompany(page);
    await page.getByRole('button', { name: /^Company: Required/ }).focus();
    await page.keyboard.type('Globex');
    await page.keyboard.press('Enter');
    await expect
      .poll(() => writes(page))
      .toEqual([
        { kind: 'create', values: { notes: 'Kickoff', company: 'Globex' } },
      ]);
    await expect(
      page.getByRole('button', { name: /^Company: Required/ })
    ).toHaveCount(0);
  });
});

test.describe('desktop mouse', () => {
  test.use({ viewport: { width: 1280, height: 800 } });

  test('an emptied new row keeps focus through its own picker and goes once focus moves on', async ({
    page,
  }) => {
    await open(page);
    await page.getByRole('button', { name: /^Notes: Empty/ }).click();
    await page.keyboard.type('Oops');
    await page.keyboard.press('Enter');
    await page.keyboard.press('Escape');
    const typed = page.getByRole('button', { name: /^Notes: Oops/ });
    const rowId = await typed.evaluate((element) =>
      element.closest('[data-grid-row-id]')?.getAttribute('data-grid-row-id')
    );
    const row = page.locator(`[data-grid-row-id="${rowId}"]`);
    await typed.focus();
    await page.keyboard.press('Backspace');
    await expect(
      row.getByRole('button', { name: /^Notes: Empty/ })
    ).toBeFocused();
    await expect(row.getByText('Required')).toHaveCount(0);
    const stage = row.getByRole('button', { name: /^Stage:/ });
    await stage.click();
    await page.getByRole('option', { name: 'Won' }).click();
    await expect(stage).toHaveAccessibleName(/^Stage: Won/);
    await expect(stage).toBeFocused();
    await stage.click();
    await page.getByRole('button', { name: /clear/i }).click();
    await expect(stage).not.toHaveAccessibleName(/Won/);
    await expect(stage).toBeFocused();
    await page.keyboard.press('ArrowLeft');
    await page.keyboard.press('ArrowDown');
    await expect(row).toHaveCount(0);
    // Arriving in the blank row opens its editor, as before.
    await expect(
      page.getByRole('textbox', { name: 'Edit Notes' })
    ).toBeFocused();
    expect(await writes(page)).toEqual([]);
  });
});

test.describe('phone touch', () => {
  test.use({ viewport: { width: 390, height: 844 }, hasTouch: true });

  test('a new row waits for its Company and keeps what was typed', async ({
    page,
  }) => {
    await open(page);
    await page.getByRole('button', { name: /^Notes: Empty/ }).tap();
    await page.getByRole('textbox', { name: 'Edit Notes' }).fill('Kickoff');
    await page.keyboard.press('Enter');
    await page.keyboard.press('Escape');
    await expectWaitingForCompany(page);
    await page.getByRole('button', { name: /^Company: Required/ }).tap();
    await page.getByRole('textbox', { name: 'Edit Company' }).fill('Globex');
    await page.keyboard.press('Enter');
    await expect
      .poll(() => writes(page))
      .toEqual([
        { kind: 'create', values: { notes: 'Kickoff', company: 'Globex' } },
      ]);
  });
});
