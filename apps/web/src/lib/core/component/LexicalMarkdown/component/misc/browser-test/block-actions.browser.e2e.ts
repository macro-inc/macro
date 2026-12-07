import { expect, type Page, test } from '@playwright/test';

const FIXTURE =
  '/src/lib/core/component/LexicalMarkdown/component/misc/browser-test/block-actions.html';

async function open(page: Page, query = 'theme=light') {
  await page.emulateMedia({ reducedMotion: 'reduce' });
  await page.route(/^https?:\/\/(?!localhost)/, (route) => route.abort());
  await page.goto(`${FIXTURE}?${query}`);
  const editor = page.getByRole('textbox', { name: 'Document content' });
  await expect(editor.getByText('First paragraph')).toBeVisible({
    timeout: 60_000,
  });
  return editor;
}

async function openMenuOnFirstTwoParagraphs(page: Page) {
  const editor = page.getByRole('textbox', { name: 'Document content' });
  await editor.focus();
  await page.keyboard.press('ControlOrMeta+Home');
  for (let i = 0; i < 20; i++) {
    await page.keyboard.press('Shift+ArrowRight');
  }
  await expect
    .poll(() => page.evaluate(() => getSelection()?.toString()))
    .toMatch(/First paragraph\s+Sec/);
  await page.keyboard.press('ControlOrMeta+/');
}

test('click the handle, duplicate and delete independently, then undo and redo', async ({
  page,
  hasTouch,
}) => {
  const editor = await open(page);
  const first = editor.locator(':scope > p', { hasText: 'First paragraph' });
  const handle = page.getByRole('button', { name: 'Block actions' });
  if (hasTouch) {
    await first.tap();
  } else {
    await first.hover();
  }
  if (hasTouch) {
    await handle.tap();
  } else {
    await handle.click();
  }
  const menu = page.getByRole('menu', { name: 'Block actions' });
  await expect(menu).toBeVisible();
  await expect(menu).toHaveCSS('min-width', '230px');
  await expect(handle).toHaveCSS('width', hasTouch ? '36px' : '24px');
  await expect(handle).toHaveCSS('height', hasTouch ? '36px' : '24px');
  await expect(first).toHaveClass(/md-block-menu-selected/);
  await menu.getByRole('menuitem', { name: 'Duplicate' }).click();
  await expect(editor.locator(':scope > p')).toHaveText([
    'First paragraph',
    'First paragraph',
    'Second paragraph',
  ]);
  await expect(editor).toBeFocused();

  const second = editor.getByText('Second paragraph');
  if (hasTouch) {
    await second.tap();
  } else {
    await second.hover();
  }
  if (hasTouch) {
    await handle.tap();
  } else {
    await handle.click();
  }
  await menu.getByRole('menuitem', { name: 'Delete' }).click();
  const paragraphs = editor.locator(':scope > p');
  await expect(paragraphs).toHaveText(['First paragraph', 'First paragraph']);
  await expect(editor).toBeFocused();

  await page.keyboard.press('ControlOrMeta+z');
  await expect(paragraphs).toHaveText([
    'First paragraph',
    'First paragraph',
    'Second paragraph',
  ]);
  await page.keyboard.press('ControlOrMeta+z');
  await expect(paragraphs).toHaveText(['First paragraph', 'Second paragraph']);
  await page.keyboard.press('ControlOrMeta+Shift+z');
  await expect(paragraphs).toHaveText([
    'First paragraph',
    'First paragraph',
    'Second paragraph',
  ]);
  await page.keyboard.press('ControlOrMeta+Shift+z');
  await expect(paragraphs).toHaveText(['First paragraph', 'First paragraph']);
});

test('convert a keyboard-selected range through the submenu and comment on a whole block', async ({
  page,
  hasTouch,
}) => {
  test.skip(hasTouch, 'Keyboard-only interaction uses a hardware keyboard');
  const editor = await open(page, 'theme=dark');
  await openMenuOnFirstTwoParagraphs(page);
  const menu = page.getByRole('menu', { name: 'Block actions' });
  const turnInto = menu.getByRole('menuitem', { name: 'Turn into' });
  await expect(turnInto).toBeFocused();
  await expect(turnInto).toHaveAttribute('aria-expanded', 'false');
  await page.keyboard.press('ArrowRight');
  await expect(turnInto).toHaveAttribute('aria-expanded', 'true');
  await expect(turnInto.locator('svg')).toHaveCSS('rotate', '90deg');
  const normal = page.getByRole('menuitem', { name: 'Normal text' });
  await expect(normal).toBeFocused();
  await page.keyboard.press('ArrowDown');
  await page.keyboard.press('Enter');
  await expect(editor.getByRole('heading', { level: 1 })).toHaveText([
    'First paragraph',
    'Second paragraph',
  ]);

  await expect(editor).toBeFocused();
  await page.keyboard.press('ControlOrMeta+/');
  await page.keyboard.press('Escape');
  await expect(menu).toBeHidden();
  await expect(editor).toBeFocused();

  await editor.getByText('First item').hover();
  await page.getByRole('button', { name: 'Block actions' }).click();
  await menu.getByRole('menuitem', { name: 'Comment' }).click();
  await expect(
    editor.locator('mark').filter({ hasText: 'First item' })
  ).toHaveText('First item');
});

test('hovering a nested row targets its parent and preserves following siblings', async ({
  page,
  hasTouch,
}) => {
  test.skip(hasTouch, 'Block hover uses a mouse');
  const editor = await open(page);
  const nested = editor.getByText('Nested item', { exact: true });
  const parent = editor.getByText('First item', { exact: true });
  await nested.hover();
  const handle = page.getByRole('button', { name: 'Block actions' });
  await expect(handle).toBeVisible();
  await handle.hover();
  const tooltip = page.getByRole('tooltip');
  await expect(tooltip).toContainText('Block actions');
  await expect(tooltip).toContainText('/');
  await expect(tooltip).toContainText(/Ctrl|⌘/);
  const parentBox = await parent.boundingBox();
  const handleBox = await handle.boundingBox();
  if (!parentBox || !handleBox) throw new Error('Missing list geometry');
  expect(Math.abs(handleBox.y - parentBox.y)).toBeLessThan(6);

  await handle.click();
  await expect(editor.locator('.md-block-menu-selected')).toHaveText(
    'First item'
  );
  await page.getByRole('menuitem', { name: 'Delete' }).click();
  await expect(editor.locator('li')).toHaveText(['Second item', 'Third item']);
});

test('a remote insertion closes the menu before it can anchor a wider range', async ({
  page,
  hasTouch,
}) => {
  test.skip(hasTouch, 'Range selection uses a hardware keyboard');
  const editor = await open(page);
  await openMenuOnFirstTwoParagraphs(page);
  const menu = page.getByRole('menu', { name: 'Block actions' });
  await expect(menu.getByRole('menuitem', { name: 'Comment' })).toBeVisible();
  await expect(
    menu.getByRole('menuitem', { name: 'Copy link to block' })
  ).toBeVisible();
  await page
    .getByRole('button', { name: 'Insert remote paragraph' })
    .evaluate((button: HTMLButtonElement) => button.click());
  await expect(editor.locator(':scope > p')).toHaveText([
    'First paragraph',
    'Remote insertion',
    'Second paragraph',
  ]);
  await expect(menu).toBeHidden();
  await expect(editor.locator('.md-block-menu-selected')).toHaveCount(0);
});

test('a remote deletion restores editor focus from the menu', async ({
  page,
  hasTouch,
}) => {
  test.skip(hasTouch, 'Keyboard-only interaction uses a hardware keyboard');
  const editor = await open(page);
  await editor.getByText('First paragraph').click();
  await page.keyboard.press('ControlOrMeta+/');
  await expect(page.getByRole('menuitem', { name: 'Turn into' })).toBeFocused();
  await page.keyboard.press('ArrowRight');
  await expect(
    page.getByRole('menuitem', { name: 'Normal text' })
  ).toBeFocused();
  const remove = page.getByRole('button', {
    name: 'Remove first paragraph remotely',
  });
  await remove.evaluate((button: HTMLButtonElement) => button.click());
  await expect(page.getByRole('menu', { name: 'Block actions' })).toBeHidden();
  await expect(editor).toBeFocused();
  await expect(editor.locator(':scope > p')).toHaveText(['Second paragraph']);
});

test('the menu follows a scrolling block and closes once the block leaves the viewport', async ({
  page,
  hasTouch,
}) => {
  test.skip(hasTouch, 'Block hover uses a mouse');
  const editor = await open(page, 'scroll');
  await editor.getByText('First paragraph').hover();
  await page.getByRole('button', { name: 'Block actions' }).click();
  const menu = page.getByRole('menu', { name: 'Block actions' });
  await expect(menu).toBeVisible();
  const before = await menu.boundingBox();
  if (!before) throw new Error('Missing menu geometry');
  const main = page.getByRole('main');
  await main.evaluate((element) => element.scrollBy(0, 16));
  await expect
    .poll(async () => (await menu.boundingBox())?.y)
    .toBeCloseTo(before.y - 16, 0);
  await main.evaluate((element) => element.scrollBy(0, 500));
  await expect(menu).toBeHidden();
  await expect(editor.locator('.md-block-menu-selected')).toHaveCount(0);
});

test('a drop cannot reorder blocks after the editor becomes read-only', async ({
  page,
  hasTouch,
}) => {
  test.skip(hasTouch, 'Block dragging uses a mouse');
  const editor = await open(page);
  await editor.getByText('Second paragraph').hover();
  const handle = page.getByRole('button', { name: 'Block actions' });
  const first = editor.getByText('First paragraph');
  const firstBox = await first.boundingBox();
  if (!firstBox) throw new Error('Missing drop geometry');
  const dataTransfer = await page.evaluateHandle(() => new DataTransfer());
  await handle.dispatchEvent('dragstart', { dataTransfer });
  await first.dispatchEvent('dragover', {
    dataTransfer,
    clientX: firstBox.x + 12,
    clientY: firstBox.y + 2,
  });
  await expect
    .poll(() =>
      dataTransfer.evaluate((data) =>
        data.getData('application/x-lexical-drag-block')
      )
    )
    .toBeTruthy();

  await page
    .getByRole('button', { name: 'Make editor read-only' })
    .evaluate((button: HTMLButtonElement) => button.click());
  await first.dispatchEvent('drop', {
    dataTransfer,
    clientX: firstBox.x + 12,
    clientY: firstBox.y + 2,
  });
  await expect(editor).toHaveAttribute('contenteditable', 'false');
  await expect(editor.locator(':scope > p')).toHaveText([
    'First paragraph',
    'Second paragraph',
  ]);
});

test('movement past 4 px suppresses a click and dragging still reorders blocks', async ({
  page,
  hasTouch,
}) => {
  test.skip(hasTouch, 'Block dragging uses a mouse');
  const editor = await open(page);
  const first = editor.getByText('First paragraph');
  const second = editor.getByText('Second paragraph');
  await second.hover();
  const handle = page.getByRole('button', { name: 'Block actions' });
  const handleBox = await handle.boundingBox();
  const firstBox = await first.boundingBox();
  if (!handleBox || !firstBox) throw new Error('Missing drag geometry');

  await page.mouse.move(handleBox.x + 8, handleBox.y + 10);
  await page.mouse.down();
  await page.mouse.move(handleBox.x + 13, handleBox.y + 10);
  await page.mouse.up();
  await expect(page.getByRole('menu', { name: 'Block actions' })).toBeHidden();

  await second.hover();
  await expect(handle).toBeVisible();
  const source = await handle.boundingBox();
  if (!source) throw new Error('Missing drag handle');
  await page.mouse.move(
    source.x + source.width / 2,
    source.y + source.height / 2
  );
  await page.mouse.down();
  await page.mouse.move(firstBox.x + firstBox.width / 2, firstBox.y + 2, {
    steps: 8,
  });
  await page.mouse.move(firstBox.x + firstBox.width / 2 + 1, firstBox.y + 2);
  await page.mouse.up();
  await expect(editor.locator(':scope > p')).toHaveText([
    'Second paragraph',
    'First paragraph',
  ]);
});

test('copies a snippet location for the full paragraph', async ({
  page,
  context,
  hasTouch,
}) => {
  test.skip(hasTouch, 'Clipboard permissions are exercised on desktop');
  await context.grantPermissions(['clipboard-read', 'clipboard-write']);
  const editor = await open(page);
  await editor.getByText('Second paragraph').hover();
  await page.getByRole('button', { name: 'Block actions' }).click();
  await page.getByRole('menuitem', { name: 'Copy link to block' }).click();
  const url = await page.evaluate(() => navigator.clipboard.readText());
  expect(new URL(url).searchParams.get('location')).toMatch(/^[\w-]+\.0\.16$/);
});

test('Turn into wraps page blocks in a toggle list or one callout', async ({
  page,
  hasTouch,
}) => {
  test.skip(hasTouch, 'Keyboard-only interaction uses a hardware keyboard');
  const editor = await open(page);
  const menu = page.getByRole('menu', { name: 'Block actions' });
  const turnInto = menu.getByRole('menuitem', { name: 'Turn into' });

  // A list item would take its whole list along, so it offers neither.
  await editor.getByText('Second item').hover();
  await page.getByRole('button', { name: 'Block actions' }).click();
  await turnInto.hover();
  await expect(
    page.getByRole('menuitem', { name: 'Numbered list' })
  ).toBeVisible();
  await expect(page.getByRole('menuitem', { name: 'Toggle list' })).toHaveCount(
    0
  );
  await expect(page.getByRole('menuitem', { name: 'Callout' })).toHaveCount(0);
  await page.keyboard.press('Escape');
  await page.keyboard.press('Escape');
  await expect(menu).toBeHidden();

  await editor.getByText('First paragraph').click();
  await openMenuOnFirstTwoParagraphs(page);
  await turnInto.hover();
  await page.getByRole('menuitem', { name: 'Callout' }).click();
  const callout = editor.locator('.md-callout');
  await expect(callout).toHaveCount(1);
  await expect(callout.locator('p')).toHaveText([
    'First paragraph',
    'Second paragraph',
  ]);
  await expect(editor).toBeFocused();
  await page.keyboard.press('ControlOrMeta+z');
  await expect(callout).toHaveCount(0);

  // Several blocks make one toggle: the first titles it, the rest are its body.
  await openMenuOnFirstTwoParagraphs(page);
  await turnInto.hover();
  await page.getByRole('menuitem', { name: 'Toggle list' }).click();
  const toggle = editor.locator('.md-toggle');
  await expect(toggle).toHaveCount(1);
  await expect(toggle.locator('.md-toggle-summary')).toHaveText(
    'First paragraph'
  );
  await expect(toggle.locator('p')).toHaveText(['Second paragraph']);
  await expect(editor).toBeFocused();
  await page.keyboard.press('ControlOrMeta+z');
  await expect(toggle).toHaveCount(0);
  await expect(editor.locator(':scope > p')).toHaveText([
    'First paragraph',
    'Second paragraph',
  ]);

  // Undo restores the two-block selection; collapse it so the handle acts
  // on the hovered block alone.
  await editor.getByText('Second paragraph').click();
  await page.getByRole('button', { name: 'Block actions' }).click();
  await turnInto.hover();
  await page.getByRole('menuitem', { name: 'Toggle list' }).click();
  await expect(editor.locator('.md-toggle-summary')).toHaveText(
    'Second paragraph'
  );
  await expect(editor.locator(':scope > p')).toHaveText(['First paragraph']);
  await expect(editor).toBeFocused();
});
