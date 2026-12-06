import { expect, type Locator, type Page, test } from '@playwright/test';

const FIXTURE =
  '/src/lib/core/component/LexicalMarkdown/component/misc/browser-test/toggles.html';

const SHOTS = process.env.TOGGLE_SCREENSHOTS;

async function open(page: Page, theme: 'light' | 'dark' = 'light') {
  await page.route(/^https?:\/\/(?!localhost)/, (route) => route.abort());
  const editor = page.getByRole('textbox', { name: 'Document content' });
  await expect(async () => {
    await page.goto(`${FIXTURE}?theme=${theme}`);
    await expect(editor.locator('.md-toggle')).toHaveCount(2, {
      timeout: 30_000,
    });
  }).toPass({ timeout: 120_000 });
  return editor;
}

function toggle(editor: Locator, title: string) {
  return editor.locator('.md-toggle', {
    has: editor.page().locator('.md-toggle-summary', { hasText: title }),
  });
}

async function moveCaret(page: Page, target: Locator, key: 'End' | 'Home') {
  await target.click();
  await page.keyboard.press(key);
  await page.evaluate(() => new Promise(requestAnimationFrame));
}

test.describe('toggle blocks', () => {
  test.skip(({ isMobile }) => isMobile, 'Desktop editing keys');

  test('hides mixed content, moves the caret on close and undoes open state', async ({
    page,
  }) => {
    const errors: string[] = [];
    page.on('pageerror', (error) => errors.push(error.message));
    const editor = await open(page);
    const block = toggle(editor, 'Project checklist');
    const title = block.locator('.md-toggle-summary');
    const paragraph = block.getByText('Review the proposed changes.');
    const list = block.getByText('Verify the layout');
    const image = block.getByAltText('Preview');
    await expect(paragraph).toBeVisible();
    await expect(list).toBeVisible();
    await expect(image).toBeVisible();
    await expect
      .poll(() =>
        image.evaluate((element: HTMLImageElement) => element.naturalWidth)
      )
      .toBeGreaterThan(0);
    if (SHOTS) await editor.screenshot({ path: `${SHOTS}/toggles-light.png` });

    const collapse = block.getByRole('button', { name: 'Collapse toggle' });
    await expect(collapse).toHaveAttribute('aria-expanded', 'true');
    await collapse.click();
    await expect(title).toBeVisible();
    await expect(paragraph).toBeHidden();
    await expect(list).toBeHidden();
    await expect(image).toBeHidden();
    const expand = block.getByRole('button', { name: 'Expand toggle' });
    await expect(expand).toHaveAttribute('aria-expanded', 'false');
    await expand.click();

    await moveCaret(page, paragraph, 'End');
    await page.keyboard.press('ControlOrMeta+Enter');
    await expect(paragraph).toBeHidden();
    await expect
      .poll(() =>
        title.evaluate((element) => {
          const selection = window.getSelection();
          return (
            !!selection?.anchorNode &&
            element.contains(selection.anchorNode) &&
            selection.anchorOffset === 'Project checklist'.length
          );
        })
      )
      .toBe(true);
    await expect(page.getByTestId('markdown')).toContainText(
      '<details>\n<summary>Project checklist</summary>'
    );

    await page.keyboard.press('ControlOrMeta+z');
    await expect(paragraph).toBeVisible();
    await expect(page.getByTestId('markdown')).toContainText(
      '<details open>\n<summary>Project checklist</summary>'
    );
    expect(errors).toEqual([]);
  });

  test('Enter splits an open title and creates a sibling below a closed title', async ({
    page,
  }) => {
    const editor = await open(page);
    const openBlock = toggle(editor, 'Project checklist');
    await moveCaret(page, openBlock.locator('.md-toggle-summary'), 'Home');
    for (let offset = 0; offset < 'Project '.length; offset++) {
      await page.keyboard.press('ArrowRight');
    }
    await page.evaluate(() => new Promise(requestAnimationFrame));
    await page.keyboard.press('Enter');
    const first = toggle(editor, 'Project');
    await expect(first.locator('.md-toggle-summary')).toHaveText('Project');
    await expect(first.locator(':scope > p').first()).toHaveText('checklist');

    const closed = toggle(editor, 'Previous release');
    await moveCaret(page, closed.locator('.md-toggle-summary'), 'End');
    await page.keyboard.press('Enter');
    await page.keyboard.type('Next release');
    const next = toggle(editor, 'Next release');
    await expect(next).toHaveAttribute('data-open', 'true');
    await expect(next.locator(':scope > p')).toHaveCount(0);
    await expect(editor.locator('.md-toggle .md-toggle-summary')).toHaveText([
      'Project',
      'Previous release',
      'Next release',
    ]);
  });

  test('Backspace unwraps in place and the markdown shortcuts stay distinct', async ({
    page,
  }) => {
    const editor = await open(page);
    const closed = toggle(editor, 'Previous release');
    await moveCaret(page, closed.locator('.md-toggle-summary'), 'Home');
    await page.keyboard.press('Backspace');
    await expect(closed).toHaveCount(0);
    await expect(editor.locator(':scope > p')).toHaveText([
      'Previous release',
      'Archived notes.',
      'Draft title',
      'Draft body',
    ]);

    await moveCaret(page, editor.getByText('Draft body'), 'End');
    await page.keyboard.press('Enter');
    await page.keyboard.type('>> ');
    await expect(editor.locator('.md-toggle')).toHaveCount(2);
    await page.keyboard.type('Shortcut toggle');
    const created = toggle(editor, 'Shortcut toggle');
    await expect(created).toHaveAttribute('data-open', 'true');
    await expect(page.getByTestId('markdown')).toContainText(
      '<summary>Shortcut toggle</summary>'
    );
    await moveCaret(page, editor.getByText('Draft body'), 'End');
    await page.keyboard.press('Enter');
    await page.keyboard.type('> Quote still works');
    await expect(editor.locator('blockquote')).toHaveText('Quote still works');
  });

  test('turns selected blocks into one toggle', async ({ page }) => {
    const editor = await open(page);
    await moveCaret(page, editor.getByText('Draft title'), 'Home');
    await page.keyboard.press('Shift+ArrowDown');
    await page.keyboard.press('Shift+End');
    await page.evaluate(() => new Promise(requestAnimationFrame));
    await page.getByRole('button', { name: 'Turn into toggle' }).click();
    const created = toggle(editor, 'Draft title');
    await expect(created.locator('p')).toHaveText('Draft body');
    await page.keyboard.type('!');
    await expect(created.locator('.md-toggle-summary')).toHaveText(
      'Draft title!'
    );
  });

  test('read-only keeps an inert caret and print reveals the body', async ({
    page,
  }) => {
    const editor = await open(page, 'dark');
    const closed = toggle(editor, 'Previous release');
    const archived = closed.getByText('Archived notes.');
    if (SHOTS) await editor.screenshot({ path: `${SHOTS}/toggles-dark.png` });
    await page.getByRole('button', { name: 'Toggle read-only' }).click();
    await expect(closed.getByRole('button')).toHaveCount(0);
    const caret = closed.locator('.md-toggle-chevron svg');
    await expect(caret).toBeVisible();
    await caret.click();
    await expect(archived).toBeHidden();
    await page.emulateMedia({ media: 'print' });
    await expect(archived).toBeVisible();
    await expect(closed).toHaveAttribute('data-open', 'false');
  });
});
