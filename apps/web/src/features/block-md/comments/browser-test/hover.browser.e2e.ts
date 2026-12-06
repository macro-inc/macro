import { expect, type Locator, test } from '@playwright/test';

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
  await page.goto('/src/features/block-md/comments/browser-test/hover.html');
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
  await page.goto(
    '/src/features/block-md/comments/browser-test/hover.html?disabled'
  );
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

test('narrow comment message actions fit beside the sender and timestamp', async ({
  page,
}) => {
  await page.clock.setFixedTime(new Date('2026-06-01T12:00:00Z'));
  await page.goto(
    '/src/features/block-md/comments/browser-test/hover-toolbar.html'
  );
  const message = page.locator('[data-message]');
  const header = message.locator('[data-message-slot="header"]');
  const sender = header.getByText('An author with a very long display name', {
    exact: true,
  });
  const timestamp = header.locator('time');
  const toolbar = page.getByRole('toolbar', { name: 'Message actions' });

  await message.hover();
  await expect(toolbar).toBeVisible();
  const [toolbarBox, headerBox, senderBox, timestampBox] = await Promise.all([
    visibleBox(toolbar),
    visibleBox(header),
    visibleBox(sender),
    visibleBox(timestamp),
  ]);

  expect(toolbarBox.x).toBeGreaterThanOrEqual(headerBox.x);
  expect(toolbarBox.y).toBeGreaterThanOrEqual(headerBox.y);
  expect(toolbarBox.x + toolbarBox.width).toBeLessThanOrEqual(
    headerBox.x + headerBox.width
  );
  expect(toolbarBox.y + toolbarBox.height).toBeLessThanOrEqual(
    headerBox.y + headerBox.height
  );
  expect(senderBox.x + senderBox.width).toBeLessThanOrEqual(toolbarBox.x);
  expect(
    await sender.evaluate((element) => element.scrollWidth)
  ).toBeGreaterThan(senderBox.width);

  const buttons = toolbar.getByRole('button');
  await expect(
    toolbar.getByRole('button', { name: 'More reactions' })
  ).toBeVisible();
  await expect(buttons).toHaveCount(5);
  for (const button of await buttons.all()) {
    expect((await visibleBox(button)).height).toBe(24);
  }

  test.fail(true, 'A full date can extend under the inline toolbar at 280px');
  expect(timestampBox.x + timestampBox.width).toBeLessThanOrEqual(toolbarBox.x);
});
