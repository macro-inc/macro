import { expect, type Page, test } from '@playwright/test';

const FIXTURE =
  '/src/lib/core/component/LexicalMarkdown/component/misc/browser-test/block-actions.html';

async function open(page: Page, theme = 'light') {
  await page.emulateMedia({ reducedMotion: 'reduce' });
  await page.route(/^https?:\/\/(?!localhost)/, (route) => route.abort());
  await page.goto(`${FIXTURE}?theme=${theme}`);
  const editor = page.getByRole('textbox', { name: 'Document content' });
  await expect(editor.getByText('First paragraph')).toBeVisible({
    timeout: 60_000,
  });
  return editor;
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
  await expect(menu).toHaveCSS('width', '230px');
  await expect(handle).toHaveCSS('width', '24px');
  await expect(handle).toHaveCSS('height', '24px');
  await expect(first).toHaveClass(/md-block-menu-selected/);
  await menu.getByRole('menuitem', { name: 'Duplicate' }).click();
  await expect(editor.locator(':scope > p')).toHaveText([
    'First paragraph',
    'First paragraph',
    'Second paragraph',
  ]);
  await expect(editor).toBeFocused();

  const copy = first.nth(1);
  if (hasTouch) {
    await copy.tap();
  } else {
    await copy.hover();
  }
  if (hasTouch) {
    await handle.tap();
  } else {
    await handle.click();
  }
  await menu.getByRole('menuitem', { name: 'Delete' }).click();
  await expect(first).toHaveCount(1);
  await expect(editor).toBeFocused();

  await page.keyboard.press('ControlOrMeta+z');
  await expect(first).toHaveCount(2);
  await page.keyboard.press('ControlOrMeta+z');
  await expect(first).toHaveCount(1);
  await page.keyboard.press('ControlOrMeta+Shift+z');
  await expect(first).toHaveCount(2);
  await page.keyboard.press('ControlOrMeta+Shift+z');
  await expect(first).toHaveCount(1);
});

test('convert a keyboard-selected range through the submenu and comment on a whole block', async ({
  page,
  hasTouch,
}) => {
  test.skip(hasTouch, 'Keyboard-only interaction uses a hardware keyboard');
  const editor = await open(page, 'dark');
  await editor.focus();
  await page.keyboard.press('ControlOrMeta+Home');
  for (let i = 0; i < 20; i++) {
    await page.keyboard.press('Shift+ArrowRight');
  }
  await expect
    .poll(() => page.evaluate(() => getSelection()?.toString()))
    .toMatch(/First paragraph\s+Sec/);
  await page.keyboard.press('ControlOrMeta+/');
  const menu = page.getByRole('menu', { name: 'Block actions' });
  const turnInto = menu.getByRole('menuitem', { name: 'Turn into' });
  await expect(turnInto).toBeFocused();
  await page.keyboard.press('ArrowRight');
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
