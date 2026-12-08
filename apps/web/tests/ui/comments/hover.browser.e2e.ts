import { expect, type Locator, type Page, test } from '@playwright/test';

test.beforeEach(async ({ page, baseURL, hasTouch }) => {
  test.skip(hasTouch, 'Comment hover uses a desktop pointer');
  await page.route('**/*', async (route) => {
    if (new URL(route.request().url()).origin === baseURL)
      await route.continue();
    else await route.abort();
  });
  await page.routeWebSocket('**/*', (socket) => socket.close());
});

test('hover links each comment card to its marked text', async ({ page }) => {
  await page.goto('/tests/ui/comments/hover.html');
  const editor = page.getByRole('textbox', { name: 'Document' });
  const firstMark = editor
    .locator('mark')
    .filter({ hasText: 'First commented range' });
  const secondMark = editor
    .locator('mark')
    .filter({ hasText: 'Second commented range' });
  const plainText = editor.getByText('Plain text', { exact: true });
  const firstCard = page.getByText('Comment first', { exact: true });
  const secondCard = page.getByText('Comment second', { exact: true });
  const restFill = await firstMark.evaluate(
    (mark) => getComputedStyle(mark).backgroundColor
  );
  const secondFill = await secondMark.evaluate(
    (mark) => getComputedStyle(mark).backgroundColor
  );
  const hoveredClass = /\bhovered\b/;

  await firstMark.getByText('First commented range', { exact: true }).hover();
  await expect(firstCard).toHaveAttribute('data-highlight', 'hovered');
  await expect(firstMark).toHaveClass(hoveredClass);
  await expect(secondCard).not.toHaveAttribute('data-highlight');
  await expect(secondMark).not.toHaveClass(hoveredClass);

  await plainText.hover();
  await expect(firstCard).not.toHaveAttribute('data-highlight');
  await expect(firstMark).not.toHaveClass(hoveredClass);

  await firstCard.hover();
  await expect(firstCard).toHaveAttribute('data-highlight', 'hovered');
  await expect(firstMark).toHaveClass(hoveredClass);
  await expect(firstMark).not.toHaveCSS('background-color', restFill);
  await expect(secondCard).not.toHaveAttribute('data-highlight');
  await expect(secondMark).not.toHaveClass(hoveredClass);
  await expect(secondMark).toHaveCSS('background-color', secondFill);

  await plainText.hover();
  await expect(firstCard).not.toHaveAttribute('data-highlight');
  await expect(firstMark).not.toHaveClass(hoveredClass);
  await expect(firstMark).toHaveCSS('background-color', restFill);
});

test('disabled comment hover ignores editor and card pointer events', async ({
  page,
}) => {
  await page.goto('/tests/ui/comments/hover.html?disabled');
  const mark = page
    .locator('mark')
    .filter({ hasText: 'First commented range' });
  const card = page.getByText('Comment first', { exact: true });

  await mark.hover();
  await expect(card).not.toHaveAttribute('data-highlight');
  await expect(mark).not.toHaveClass(/\bhovered\b/);

  await card.hover();
  await expect(card).not.toHaveAttribute('data-highlight');
  await expect(mark).not.toHaveClass(/\bhovered\b/);
});

async function visibleBox(locator: Locator) {
  const box = await locator.boundingBox();
  if (!box) throw new Error(`Missing box for ${locator}`);
  return box;
}

async function hoverHeader(page: Page, id: string) {
  await page.clock.setFixedTime(new Date('2026-06-01T12:00:00Z'));
  await page.goto('/tests/ui/comments/hover-toolbar.html');
  const message = page.locator(`[data-message-id="${id}"]`);
  const header = message.locator('[data-message-slot="header"]');
  const toolbar = message.getByRole('toolbar', { name: 'Message actions' });
  await message.hover();
  await expect(toolbar).toBeVisible();
  const [toolbarBox, headerBox] = await Promise.all([
    visibleBox(toolbar),
    visibleBox(header),
  ]);
  expect(toolbarBox.x).toBeGreaterThanOrEqual(headerBox.x);
  expect(toolbarBox.y).toBeGreaterThanOrEqual(headerBox.y);
  expect(toolbarBox.x + toolbarBox.width).toBeLessThanOrEqual(
    headerBox.x + headerBox.width
  );
  expect(toolbarBox.y + toolbarBox.height).toBeLessThanOrEqual(
    headerBox.y + headerBox.height
  );
  return { message, header, toolbar, toolbarBox };
}

test('narrow comment header keeps the sender name beside its actions', async ({
  page,
}) => {
  const { header, toolbar, toolbarBox } = await hoverHeader(
    page,
    'typical-name'
  );
  const sender = header.getByText('Morgan Ellison', { exact: true });
  const senderBox = await visibleBox(sender);

  // Only the reaction picker, Reply and the menu of the rest sit inline.
  await expect(toolbar.getByRole('button')).toHaveCount(3);
  await expect(
    toolbar.getByRole('button', { name: 'More reactions' })
  ).toBeVisible();
  await expect(toolbar.getByRole('button', { name: 'Reply' })).toBeVisible();
  await expect(
    toolbar.getByRole('button', { name: 'More actions' })
  ).toBeVisible();
  for (const button of await toolbar.getByRole('button').all()) {
    expect((await visibleBox(button)).height).toBe(24);
  }

  expect(senderBox.x + senderBox.width).toBeLessThanOrEqual(toolbarBox.x);
  expect(await sender.evaluate((element) => element.scrollWidth)).toBe(
    await sender.evaluate((element) => element.clientWidth)
  );
  const timestampBox = await visibleBox(header.locator('time'));
  expect(timestampBox.x + timestampBox.width).toBeLessThanOrEqual(toolbarBox.x);
});

test('a narrow header gives way to the actions without overlapping them', async ({
  page,
}) => {
  const { header, toolbarBox } = await hoverHeader(page, 'long-name');
  const sender = header.getByText('An author with a very long display name', {
    exact: true,
  });
  const senderBox = await visibleBox(sender);

  expect(senderBox.x + senderBox.width).toBeLessThanOrEqual(toolbarBox.x);
  expect(
    await sender.evaluate((element) => element.scrollWidth)
  ).toBeGreaterThan(senderBox.width);
});

test('the more actions menu holds the rest and keeps the toolbar open', async ({
  page,
}) => {
  const { message, toolbar } = await hoverHeader(page, 'typical-name');

  await toolbar.getByRole('button', { name: 'More actions' }).click();
  const menu = page.getByRole('menu');
  await expect(menu.getByRole('menuitem')).toHaveText([
    'Copy Link',
    'Copy Text',
    'Edit',
    'Delete',
  ]);

  // The open menu hides the page from assistive tech, so find the toolbar by
  // its attribute rather than its role.
  await page.mouse.move(1, 1);
  await expect(message.locator('[data-message-hover-actions]')).toBeVisible();
  await expect(menu).toBeVisible();

  await menu.getByRole('menuitem', { name: 'Edit' }).click();
  await expect(menu).toBeHidden();
  expect(await page.evaluate(() => (window as any).ranMessageActions)).toEqual([
    'edit:typical-name',
  ]);

  await message.hover();
  await toolbar.getByRole('button', { name: 'More actions' }).click();
  await page.mouse.move(1, 1);
  await page.keyboard.press('Escape');
  await expect(menu).toBeHidden();
  await expect(
    toolbar.getByRole('button', { name: 'More actions' })
  ).toBeFocused();

  // A copy closes the menu like the app's other copy items and hands focus
  // back, since it opens nothing to move focus into.
  await page.keyboard.press('Enter');
  await menu.getByRole('menuitem', { name: 'Copy Text' }).press('Enter');
  await expect(menu).toBeHidden();
  expect(await page.evaluate(() => (window as any).ranMessageActions)).toEqual([
    'edit:typical-name',
    'copy-text:typical-name',
  ]);
  await expect(
    toolbar.getByRole('button', { name: 'More actions' })
  ).toBeFocused();
});
