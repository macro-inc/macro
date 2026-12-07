import { expect, type Locator, type Page, test } from '@playwright/test';

const FIXTURE =
  '/src/lib/core/component/LexicalMarkdown/component/misc/browser-test/callouts.html';

const SHOTS = process.env.CALLOUT_SCREENSHOTS;

async function open(page: Page, theme: 'light' | 'dark' = 'light') {
  await page.route(/^https?:\/\/(?!localhost)/, (route) => route.abort());
  const editor = page.getByRole('textbox', { name: 'Document content' });
  // A busy dev server can drop a module request; load the page again.
  await expect(async () => {
    await page.goto(`${FIXTURE}?theme=${theme}`);
    await expect(editor.locator('.md-callout')).toHaveCount(3, {
      timeout: 30_000,
    });
  }).toPass({ timeout: 120_000 });
  return editor;
}

const callout = (editor: Locator, text: string) =>
  editor.locator('.md-callout', { hasText: text });

const markdown = (page: Page) => page.getByTestId('markdown');

/**
 * Moves the caret with a key and waits a frame, so Lexical has read the new
 * DOM selection (it syncs on `selectionchange`) before the next key.
 */
async function moveCaret(page: Page, key: 'End' | 'Home') {
  await page.keyboard.press(key);
  await page.evaluate(() => new Promise(requestAnimationFrame));
}

/** Put the caret at the end of a block's text. */
async function caretAtEnd(page: Page, block: Locator) {
  await block.click();
  await moveCaret(page, 'End');
}

test.describe('callouts', () => {
  test.skip(({ isMobile }) => isMobile, 'Desktop interactions');

  test('imports alerts and changes tone from the icon', async ({ page }) => {
    const errors: string[] = [];
    page.on('pageerror', (error) => errors.push(error.message));
    const editor = await open(page);
    const warning = callout(editor, 'Back up the workspace');
    await expect(warning).toHaveAttribute('data-tone', 'warning');
    // Paragraphs and lists stay inside one callout.
    await expect(warning.locator('ul li')).toHaveCount(2);
    if (SHOTS) await page.screenshot({ path: `${SHOTS}/callouts-light.png` });

    const trigger = page.getByRole('button', {
      name: 'Callout style: Warning',
    });
    // The icon sits in the callout's left padding, left of the text.
    const [iconBox, textBox] = [
      await trigger.boundingBox(),
      await warning.locator('p').first().boundingBox(),
    ];
    expect(iconBox!.x + iconBox!.width).toBeLessThanOrEqual(textBox!.x);

    await caretAtEnd(page, warning.locator('p').first());
    await trigger.click();
    const success = page.getByRole('menuitemradio', { name: 'Success' });
    await expect(success).toBeVisible();
    if (SHOTS) await page.screenshot({ path: `${SHOTS}/tone-menu.png` });
    await success.click();
    await expect(warning).toHaveAttribute('data-tone', 'success');
    await expect(markdown(page)).toContainText(
      '> [!TIP]\n> Back up the workspace'
    );

    // Focus is back in the text, so Undo restores the tone straight away.
    await expect(editor).toBeFocused();
    await page.keyboard.press('ControlOrMeta+z');
    await expect(warning).toHaveAttribute('data-tone', 'warning');

    // From the keyboard, Enter on the icon opens the menu without editing.
    const before = await markdown(page).textContent();
    await trigger.focus();
    await page.keyboard.press('Enter');
    await expect(success).toBeVisible();
    await page.keyboard.press('Escape');
    await expect(success).toBeHidden();
    await expect(markdown(page)).toHaveText(before ?? '');
    expect(errors).toEqual([]);
  });

  test('Enter twice leaves, Backspace at the start unwraps', async ({
    page,
  }) => {
    const editor = await open(page);
    const tip = callout(editor, 'Press Enter twice');
    await caretAtEnd(page, tip.locator('p').first());
    await page.keyboard.press('Enter');
    await page.keyboard.type('Second line');
    await expect(tip.locator('p')).toHaveCount(2);
    await page.keyboard.press('Enter');
    await page.keyboard.press('Enter');
    await page.keyboard.type('Outside');
    await expect(tip.locator('p')).toHaveCount(2);
    await expect(tip).not.toContainText('Outside');
    await expect(markdown(page)).toContainText(
      '> [!TIP]\n> Press Enter twice to leave a callout.\n>\n> Second line\n\nOutside'
    );

    const note = callout(editor, 'Callouts store');
    await note.locator('p').first().click();
    await moveCaret(page, 'Home');
    await page.keyboard.press('Backspace');
    await expect(editor.locator('.md-callout')).toHaveCount(2);
    await expect(markdown(page)).toContainText(
      '\n\nCallouts store as GitHub alerts.\n'
    );
  });

  test('turns blocks into a callout and back', async ({ page }) => {
    const editor = await open(page);
    const plain = editor.locator(':scope > p', {
      hasText: 'Turn me into a callout',
    });
    await caretAtEnd(page, plain);
    await page.getByRole('button', { name: 'Turn into callout' }).click();
    const created = callout(editor, 'Turn me into a callout');
    await expect(created).toHaveAttribute('data-tone', 'info');
    await expect(markdown(page)).toContainText(
      '> [!NOTE]\n> Turn me into a callout'
    );
    // The caret stays in the text: typing continues inside the callout.
    await page.keyboard.type('!');
    await expect(created).toContainText('Turn me into a callout!');

    await page.getByRole('button', { name: 'Turn into text' }).click();
    await expect(editor.locator('.md-callout')).toHaveCount(3);
    await expect(
      editor.locator(':scope > p', { hasText: 'Turn me into a callout!' })
    ).toHaveCount(1);
  });

  test('read-only callouts show the icon without a menu', async ({ page }) => {
    const editor = await open(page);
    await page.getByRole('button', { name: 'Toggle read-only' }).click();
    await expect(
      page.getByRole('button', { name: /^Callout style/ })
    ).toHaveCount(0);
    await expect(callout(editor, 'Back up').locator('svg')).toHaveCount(1);
  });

  test('dark theme', async ({ page }) => {
    const editor = await open(page, 'dark');
    await expect(callout(editor, 'Back up')).toBeVisible();
    if (SHOTS) await page.screenshot({ path: `${SHOTS}/callouts-dark.png` });
  });
});
