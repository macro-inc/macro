import { join } from 'node:path';
import {
  HIGHLIGHT_COLOR_TOKENS,
  TEXT_COLOR_TOKENS,
} from '@macro-inc/lexical-core/textStyle';
import { expect, type Locator, type Page, test } from '@playwright/test';

const fixturePath =
  '/src/features/block-md/browser-test/selection-toolbar.html';
const firstParagraph = 'The selection toolbar follows this paragraph.';
const colorParagraph = 'Pick a text color here.';
const highlightParagraph = 'Try another highlight here.';
const centeredParagraph = 'Center this paragraph.';
const centeredHeading = 'Center this heading';
const listItem = 'A list item keeps its alignment.';
const colorButtonName = 'Text color and highlight';
const normalFormats = ['Underline', 'Strikethrough', 'Inline code'];
const overflowFormats = [
  'Superscript',
  'Subscript',
  'Copy link to snippet',
  'Clear formatting',
];

function documentEditor(page: Page) {
  return page.getByTestId('document-editor');
}

function exportedMarkdown(page: Page) {
  return page.getByTestId('document-markdown');
}

async function openFixture(page: Page, params: Record<string, string> = {}) {
  await page.goto(`${fixturePath}?${new URLSearchParams(params)}`);
  await expect(documentEditor(page)).toHaveAttribute(
    'contenteditable',
    'true',
    {
      timeout: 45_000,
    }
  );
  await expect(exportedMarkdown(page)).not.toBeEmpty();
}

function documentText(page: Page, text: string) {
  return documentEditor(page).getByText(text, { exact: true });
}

// Use real pointer input at the text range's caret coordinates, including
// when a styled range spans multiple DOM text nodes.
async function dragText(page: Page, start: Locator, end = start) {
  const startPoint = await start.evaluate((element) => {
    const range = document.createRange();
    range.selectNodeContents(element);
    range.collapse(true);
    const rect = range.getBoundingClientRect();
    if (!rect.height) {
      range.selectNodeContents(element);
      const first = range.getClientRects()[0];
      return { x: first.left, y: first.top + first.height / 2 };
    }
    return { x: rect.left, y: rect.top + rect.height / 2 };
  });
  const endPoint = await end.evaluate((element) => {
    const range = document.createRange();
    range.selectNodeContents(element);
    const last = Array.from(range.getClientRects()).at(-1);
    if (!last) throw new Error('Selection target has no rendered text');
    return { x: last.right, y: last.top + last.height / 2 };
  });
  await page.mouse.move(startPoint.x, startPoint.y);
  await page.mouse.down();
  await page.mouse.move(endPoint.x, endPoint.y, { steps: 12 });
}

async function selectText(page: Page, text: string) {
  await dragText(page, documentText(page, text));
  await page.mouse.up();
  await expect(page.getByRole('toolbar')).toBeVisible();
}

async function alignShortcut(page: Page) {
  await page.keyboard.press('ControlOrMeta+Shift+E');
}

function colorChoice(page: Page, group: 'Text' | 'Highlight', name: string) {
  return page
    .getByRole('menu')
    .getByRole('group', { name: group, exact: true })
    .getByRole('menuitemradio', { name, exact: true });
}

function styledText(page: Page, property: string, token: string) {
  return documentEditor(page).locator(`[style*="--md-${property}-${token}"]`);
}

function menuItems(page: Page) {
  return page.getByRole('menu').locator('[role^="menuitem"]');
}

test.use({ serviceWorkers: 'block' });

test.beforeEach(async ({ page, context, baseURL, isMobile, hasTouch }) => {
  test.skip(isMobile || hasTouch, 'Exercises the desktop selection toolbar.');
  await context.route('**/*', async (route) => {
    const url = new URL(route.request().url());
    if (url.origin === baseURL && !url.pathname.startsWith('/__macro_dev/')) {
      await route.continue();
    } else {
      await route.abort();
    }
  });
  await page.routeWebSocket('**/*', (socket) => socket.close());
});

test('1. waits for mouseup before showing the ordered toolbar above the selection', async ({
  page,
}) => {
  await openFixture(page);
  const toolbar = page.getByRole('toolbar');
  await dragText(page, documentText(page, firstParagraph));
  await expect
    .poll(() => page.evaluate(() => getSelection()?.toString()))
    .toBe(firstParagraph);

  // Observe through the entire settle interval while the button is still down.
  const appearedDuringDrag = await page.evaluate(
    () =>
      new Promise<boolean>((resolve) => {
        let appeared = !!document.querySelector('[role="toolbar"]');
        const observer = new MutationObserver(() => {
          appeared ||= !!document.querySelector('[role="toolbar"]');
        });
        observer.observe(document.body, { childList: true, subtree: true });
        setTimeout(() => {
          observer.disconnect();
          resolve(appeared);
        }, 225);
      })
  );
  expect(appearedDuringDrag).toBe(false);
  await page.evaluate(() => {
    window.addEventListener(
      'pointerup',
      () => {
        performance.mark('toolbar-selection-released');
        const observer = new MutationObserver(() => {
          if (!document.querySelector('[role="toolbar"]')) return;
          performance.measure('toolbar-settle', 'toolbar-selection-released');
          observer.disconnect();
        });
        observer.observe(document.body, { childList: true, subtree: true });
      },
      { once: true }
    );
  });
  await page.mouse.up();
  await expect(toolbar).toBeVisible();
  const settleTime = await page.evaluate(
    () => performance.getEntriesByName('toolbar-settle')[0]?.duration
  );
  expect(settleTime).toBeGreaterThanOrEqual(125);
  expect(settleTime).toBeLessThan(750);

  await expect
    .poll(async () => {
      const bounds = await toolbar.boundingBox();
      const selectionTop = await page.evaluate(
        () => getSelection()?.getRangeAt(0).getBoundingClientRect().top ?? 0
      );
      return !!bounds && bounds.y + bounds.height <= selectionTop;
    })
    .toBe(true);
  await expect(toolbar.getByRole('button')).toHaveCount(13);
  for (const [index, name] of [
    'AI edit',
    'Task',
    'Body',
    'Bold',
    'Italic',
    ...normalFormats,
    colorButtonName,
    'Align',
    'Insert link',
    'Comment',
    'More',
  ].entries()) {
    await expect(toolbar.getByRole('button').nth(index)).toHaveAccessibleName(
      name
    );
  }
  await toolbar.getByRole('button', { name: 'More' }).click();
  await expect(menuItems(page)).toHaveText(overflowFormats);
});

test('2. Escape dismisses until a different selection is made', async ({
  page,
}) => {
  await openFixture(page);
  const toolbar = page.getByRole('toolbar');
  await selectText(page, firstParagraph);
  await page.keyboard.press('Escape');
  await expect(toolbar).toBeHidden();
  await selectText(page, colorParagraph);
  await expect
    .poll(() => page.evaluate(() => getSelection()?.toString()))
    .toBe(colorParagraph);
});

test('3. color picks keep the menu open and round-trip through markdown', async ({
  page,
}) => {
  await openFixture(page);
  await selectText(page, colorParagraph);
  const defaultColor = await documentText(page, colorParagraph).evaluate(
    (element) => getComputedStyle(element).color
  );
  await page.getByRole('button', { name: colorButtonName }).click();
  await colorChoice(page, 'Text', 'Red').click();
  await expect(colorChoice(page, 'Text', 'Red')).toHaveAttribute(
    'aria-checked',
    'true'
  );
  await expect(styledText(page, 'text', 'red')).toHaveText(colorParagraph);
  await expect(styledText(page, 'text', 'red')).not.toHaveCSS(
    'color',
    defaultColor
  );
  await expect(exportedMarkdown(page)).toContainText(
    `<span data-color="red">${colorParagraph}</span>`
  );
  await colorChoice(page, 'Highlight', 'Blue').click();
  await expect(colorChoice(page, 'Highlight', 'Blue')).toHaveAttribute(
    'aria-checked',
    'true'
  );
  await expect(styledText(page, 'highlight', 'blue')).toHaveText(
    colorParagraph
  );
  const red = await styledText(page, 'text', 'red').evaluate(
    (element) => getComputedStyle(element).color
  );
  const blue = await styledText(page, 'highlight', 'blue').evaluate(
    (element) => getComputedStyle(element).backgroundColor
  );
  expect(blue).not.toBe('rgba(0, 0, 0, 0)');
  await expect(exportedMarkdown(page)).toContainText(
    `==<span data-color="red" data-highlight="blue">${colorParagraph}</span>==`
  );

  await openFixture(page, {
    markdown: (await exportedMarkdown(page).textContent()) ?? '',
  });
  await expect(styledText(page, 'text', 'red')).toHaveText(colorParagraph);
  await expect(styledText(page, 'highlight', 'blue')).toHaveText(
    colorParagraph
  );
  await expect(styledText(page, 'text', 'red')).toHaveCSS('color', red);
  await expect(styledText(page, 'highlight', 'blue')).toHaveCSS(
    'background-color',
    blue
  );
});

test('11. a press outside an open menu reaches what it presses', async ({
  page,
}) => {
  await openFixture(page);
  const toolbar = page.getByRole('toolbar');
  const outside = page.getByTestId('outside-button');

  // Esc closes only the menu and hands focus back to the editor.
  await selectText(page, colorParagraph);
  await page.getByRole('button', { name: colorButtonName }).click();
  await expect(page.getByRole('menu')).toBeVisible();
  await page.keyboard.press('Escape');
  await expect(page.getByRole('menu')).toBeHidden();
  await expect(toolbar).toBeVisible();
  await expect(documentEditor(page)).toBeFocused();

  // The first press outside closes menu and toolbar and lands on its target.
  await page.getByRole('button', { name: colorButtonName }).click();
  await expect(page.getByRole('menu')).toBeVisible();
  await outside.click();
  await expect(page.getByRole('menu')).toBeHidden();
  await expect(toolbar).toBeHidden();
  await expect(outside).toHaveAttribute('data-clicks', '1');
  await expect(outside).toBeFocused();

  // So does the block style menu's. (Each step selects other text: a press
  // inside a selection that is still there starts a text drag instead.)
  await selectText(page, highlightParagraph);
  await toolbar.getByRole('button', { name: 'Body' }).click();
  await expect(page.getByRole('menu')).toBeVisible();
  await outside.click();
  await expect(page.getByRole('menu')).toBeHidden();
  await expect(toolbar).toBeHidden();
  await expect(outside).toHaveAttribute('data-clicks', '2');
  await expect(outside).toBeFocused();

  // A press on blank space leaves focus out of the editor, so the next key
  // can't replace the selection.
  await selectText(page, colorParagraph);
  await page.getByRole('button', { name: colorButtonName }).click();
  await expect(page.getByRole('menu')).toBeVisible();
  await page.mouse.click(4, 4);
  await expect(page.getByRole('menu')).toBeHidden();
  await expect(toolbar).toBeHidden();
  await expect(documentEditor(page)).not.toBeFocused();
});

test('4. Shift+Mod+H starts with yellow and repeats the last menu pick', async ({
  page,
}) => {
  await openFixture(page);
  await selectText(page, colorParagraph);
  await page.keyboard.press('ControlOrMeta+Shift+H');
  await expect(documentEditor(page).locator('.md-highlight')).toHaveText(
    colorParagraph
  );
  await expect(exportedMarkdown(page)).toContainText(`==${colorParagraph}==`);

  await page.getByRole('button', { name: colorButtonName }).click();
  await colorChoice(page, 'Highlight', 'Green').click();
  await expect(styledText(page, 'highlight', 'green')).toHaveText(
    colorParagraph
  );
  await page.keyboard.press('Escape');

  await selectText(page, highlightParagraph);
  await page.keyboard.press('ControlOrMeta+Shift+H');
  await expect(styledText(page, 'highlight', 'green')).toHaveText([
    colorParagraph,
    highlightParagraph,
  ]);

  await page.keyboard.press('ControlOrMeta+Shift+H');
  await expect(styledText(page, 'highlight', 'green')).toHaveText(
    colorParagraph
  );
});

test('5. alignment shortcuts update paragraphs and headings, and skip list items', async ({
  page,
}) => {
  await openFixture(page);
  await dragText(
    page,
    documentText(page, centeredParagraph),
    documentText(page, centeredHeading)
  );
  await page.mouse.up();
  await expect(page.getByRole('toolbar')).toBeVisible();
  await alignShortcut(page);
  const paragraph = documentEditor(page)
    .locator('p')
    .filter({ hasText: centeredParagraph });
  const heading = documentEditor(page).getByRole('heading', {
    name: centeredHeading,
  });
  await expect(paragraph).toHaveCSS('text-align', 'center');
  await expect(heading).toHaveCSS('text-align', 'center');

  const align = page.getByRole('button', { name: 'Align', exact: true });
  await align.click();
  await expect(
    page.getByRole('menuitemradio', { name: /^Center/ })
  ).toHaveAttribute('aria-checked', 'true');
  await page.keyboard.press('Escape');
  await selectText(page, listItem);
  await expect(align).toBeDisabled();
  await expect(exportedMarkdown(page)).toContainText(
    `${centeredParagraph} <!-- md-align: center -->`
  );
  await expect(exportedMarkdown(page)).toContainText(
    `## ${centeredHeading} <!-- md-align: center -->`
  );

  await openFixture(page, {
    markdown: (await exportedMarkdown(page).textContent()) ?? '',
  });
  await expect(paragraph).toHaveCSS('text-align', 'center');
  await expect(heading).toHaveCSS('text-align', 'center');
});

/** The editor merges edits made within this window into one undo step. */
const HISTORY_MERGE_MS = 400;

test('6. Mod+Z undoes alignment, highlight, and color separately', async ({
  page,
}) => {
  const outlastHistoryMerge = () => page.waitForTimeout(HISTORY_MERGE_MS + 100);
  await openFixture(page);
  const before = await exportedMarkdown(page).textContent();
  await selectText(page, colorParagraph);
  await page.getByRole('button', { name: colorButtonName }).click();
  await colorChoice(page, 'Text', 'Red').click();
  const red = `<span data-color="red">${colorParagraph}</span>`;
  await expect(exportedMarkdown(page)).toContainText(red);
  await outlastHistoryMerge();
  await colorChoice(page, 'Highlight', 'Blue').click();
  const blue = `==<span data-color="red" data-highlight="blue">${colorParagraph}</span>==`;
  await expect(exportedMarkdown(page)).toContainText(blue);
  await outlastHistoryMerge();
  await page.keyboard.press('Escape');

  await selectText(page, colorParagraph);
  await alignShortcut(page);
  await expect(exportedMarkdown(page)).toContainText(
    `${blue} <!-- md-align: center -->`
  );
  await page.keyboard.press('ControlOrMeta+Z');
  await expect(exportedMarkdown(page)).not.toContainText(
    '<!-- md-align: center -->'
  );
  await expect(exportedMarkdown(page)).toContainText(blue);
  await page.keyboard.press('ControlOrMeta+Z');
  await expect(exportedMarkdown(page)).toContainText(red);
  await page.keyboard.press('ControlOrMeta+Z');
  await expect(exportedMarkdown(page)).toHaveText(before ?? '');
});

test('7. keyboard selection opens the toolbar and supports shortcuts', async ({
  page,
}) => {
  await openFixture(page);
  const toolbar = page.getByRole('toolbar');
  const editor = documentEditor(page);
  await page.keyboard.press('Tab');
  await expect(editor).toBeFocused();
  await page.keyboard.press('Home');
  for (let i = 0; i < 3; i++) {
    await page.keyboard.press('Shift+ArrowRight');
  }
  await expect(toolbar).toBeVisible();
  await page.keyboard.press('ControlOrMeta+Shift+H');
  await expect(editor.locator('.md-highlight')).toHaveText('The');
  await page.keyboard.press('ControlOrMeta+Shift+R');
  await expect(editor.locator('p').first()).toHaveCSS('text-align', 'right');
  await page.keyboard.press('ControlOrMeta+Shift+L');
  await expect(editor.locator('p').first()).not.toHaveCSS(
    'text-align',
    'right'
  );

  await expect(toolbar).toBeVisible();
  const tabStops = await toolbar
    .getByRole('button')
    .evaluateAll((buttons) =>
      buttons
        .filter(
          (button) =>
            button instanceof HTMLButtonElement && button.tabIndex >= 0
        )
        .map((button) => button.getAttribute('aria-label') ?? '')
    );
  expect(tabStops).toEqual(
    expect.arrayContaining(['Text color and highlight', 'Align', 'More'])
  );

  // Tab enters the toolbar; Esc from a button puts it away and returns focus
  // to the editor with the selection kept.
  await page.keyboard.press('Tab');
  await expect(toolbar.locator(':focus')).toHaveCount(1);
  await page.keyboard.press('Escape');
  await expect(toolbar).toBeHidden();
  await expect(editor).toBeFocused();
  expect(await page.evaluate(() => document.getSelection()?.toString())).toBe(
    'The'
  );

  // Esc from the editor puts a new selection's toolbar away and keeps focus
  // and the selection.
  await page.keyboard.press('Shift+ArrowRight');
  await expect(toolbar).toBeVisible();
  await page.keyboard.press('Escape');
  await expect(toolbar).toBeHidden();
  await expect(editor).toBeFocused();
  expect(await page.evaluate(() => document.getSelection()?.toString())).toBe(
    'The '
  );

  // A new selection brings it back; tabbing past its last button closes it.
  await page.keyboard.press('Shift+ArrowLeft');
  await expect(toolbar).toBeVisible();
  for (const _ of tabStops) await page.keyboard.press('Tab');
  await page.keyboard.press('Tab');
  await expect(toolbar).toBeHidden();
});

test('8. clear formatting removes inline styles and preserves links', async ({
  page,
}) => {
  const paragraph =
    'Before [***==<span data-color="red" data-highlight="blue">Styled link</span>==***](https://example.com) after.';
  await openFixture(page, { markdown: paragraph });
  const link = documentEditor(page).getByRole('link', { name: 'Styled link' });
  await expect(link.locator('.md-highlight')).toHaveText('Styled link');
  await expect(link.locator('[style*="--md-text-red"]')).toHaveText(
    'Styled link'
  );
  await expect(link.locator('.font-bold.italic')).toHaveText('Styled link');
  await selectText(page, 'Before Styled link after.');
  await page.getByRole('button', { name: 'More' }).click();
  await page.getByRole('menuitem', { name: 'Clear formatting' }).click();
  await expect(link).toHaveAttribute('href', 'https://example.com');
  await expect(
    link.locator('.md-highlight, .font-bold, .italic, [style*="--md-"]')
  ).toHaveCount(0);
});

test('9. a 480 px column keeps the toolbar inside and moves three controls into More', async ({
  page,
}) => {
  await openFixture(page, { narrow: '1' });
  await selectText(page, firstParagraph);
  const toolbar = page.getByRole('toolbar');
  const column = await documentEditor(page).boundingBox();
  if (!column) throw new Error('Document column is missing');
  expect(column.width).toBe(480);
  const bounds = await toolbar.boundingBox();
  if (!bounds) throw new Error('Toolbar bounds are missing');
  const right = bounds.x + bounds.width;
  expect
    .soft(bounds.x, 'Toolbar left edge in column')
    .toBeGreaterThanOrEqual(column.x);
  expect
    .soft(right, 'Toolbar right edge in column')
    .toBeLessThanOrEqual(column.x + column.width);
  expect
    .soft(bounds.x, 'Toolbar left edge in viewport')
    .toBeGreaterThanOrEqual(0);
  expect
    .soft(right, 'Toolbar right edge in viewport')
    .toBeLessThanOrEqual(page.viewportSize()!.width);
  for (const name of normalFormats) {
    await expect(toolbar.getByRole('button', { name })).toHaveCount(0);
  }
  await toolbar.getByRole('button', { name: 'More' }).click();
  await expect(menuItems(page)).toHaveText(
    ['Underline', 'Strikethrough', 'Inline code', ...overflowFormats].map(
      (label) => new RegExp(`^${label}`)
    )
  );
});

test('10. scrolling the selected text out of view hides the toolbar until it returns', async ({
  page,
}) => {
  await openFixture(page);
  await selectText(page, firstParagraph);
  const scroll = page.getByTestId('document-scroll');
  const toolbar = page.getByRole('toolbar');
  await scroll.evaluate((element) => {
    element.scrollTop = element.scrollHeight;
  });
  await expect(documentText(page, firstParagraph)).not.toBeInViewport();
  await expect(toolbar).toBeHidden();
  await scroll.evaluate((element) => {
    element.scrollTop = 0;
  });
  await expect(documentText(page, firstParagraph)).toBeInViewport();
  await expect(toolbar).toBeVisible();
});

for (const [theme, height] of [
  ['light', 720],
  ['dark', 720],
  ['light', 360],
] as const) {
  test(`12. toolbar menus stay inside a ${height} px tall viewport in ${theme} mode`, async ({
    page,
  }) => {
    await page.setViewportSize({ width: 1280, height });
    await openFixture(page, { theme });
    await selectText(page, centeredParagraph);
    const toolbar = page.getByRole('toolbar');
    const menu = page.getByRole('menu');
    for (const name of [colorButtonName, 'Body', 'Align', 'More']) {
      await toolbar.getByRole('button', { name, exact: true }).click();
      await expect(menu).toBeVisible();
      // Escape only closes the menu once it holds focus.
      await expect
        .poll(() => menu.evaluate((el) => el.contains(document.activeElement)))
        .toBe(true);
      const box = await menu.boundingBox();
      expect(box, name).not.toBeNull();
      expect(box?.y ?? -1, name).toBeGreaterThanOrEqual(0);
      expect((box?.y ?? 0) + (box?.height ?? 0), name).toBeLessThanOrEqual(
        height
      );
      await page.keyboard.press('Escape');
      await expect(menu).toBeHidden();
      await expect(documentEditor(page)).toBeFocused();
    }
    await toolbar.getByRole('button', { name: colorButtonName }).click();
    const lastHighlight = colorChoice(page, 'Highlight', 'Purple');
    await lastHighlight.click();
    await expect(lastHighlight).toHaveAttribute('aria-checked', 'true');
    await expect(lastHighlight).toBeInViewport({ ratio: 1 });
    const screenshotDir = process.env.MARKDOWN_TOOLBAR_SCREENSHOT_DIR;
    if (screenshotDir) {
      await page.screenshot({
        path: join(screenshotDir, `${theme}-color-${height}.png`),
        animations: 'disabled',
      });
    }
  });
}

for (const theme of ['light', 'dark']) {
  test(`captures the selection toolbar in ${theme} mode`, async ({ page }) => {
    test.setTimeout(120_000);
    const screenshotDir = process.env.MARKDOWN_TOOLBAR_SCREENSHOT_DIR;
    test.skip(
      !screenshotDir,
      'Set MARKDOWN_TOOLBAR_SCREENSHOT_DIR to capture proof.'
    );
    if (!screenshotDir) return;
    const capture = async (name: string) => {
      await page.screenshot({
        path: join(screenshotDir, `${theme}-${name}.png`),
        animations: 'disabled',
      });
    };

    await openFixture(page, { theme });
    await selectText(page, firstParagraph);
    await capture('toolbar');
    await page.getByRole('button', { name: colorButtonName }).click();
    await expect(page.getByRole('menu')).toBeVisible();
    await capture('color');

    await openFixture(page, { theme });
    await selectText(page, centeredParagraph);
    await alignShortcut(page);
    await page.getByRole('button', { name: 'Align', exact: true }).click();
    await expect(
      page.getByRole('menuitemradio', { name: /^Center/ })
    ).toHaveAttribute('aria-checked', 'true');
    await capture('align');

    await openFixture(page, { theme });
    await selectText(page, firstParagraph);
    await page.getByRole('button', { name: 'More' }).click();
    await expect(page.getByRole('menu')).toBeVisible();
    await capture('overflow');

    await openFixture(page, { theme, narrow: '1' });
    await selectText(page, firstParagraph);
    await expect(page.getByRole('button', { name: 'Underline' })).toHaveCount(
      0
    );
    await page.getByRole('button', { name: 'More' }).click();
    await expect(page.getByRole('menu')).toBeVisible();
    await capture('narrow');

    const textColors = TEXT_COLOR_TOKENS.map(
      (token) => `<span data-color="${token}">${token}</span>`
    );
    const highlights = HIGHLIGHT_COLOR_TOKENS.map((token) =>
      token === 'yellow'
        ? '==yellow=='
        : `==<span data-highlight="${token}">${token}</span>==`
    );
    await openFixture(page, {
      theme,
      markdown: `Text colors · ${textColors.join(' · ')}. Highlights · ${highlights.join(' · ')}.`,
    });
    await expect(documentEditor(page).locator('.md-highlight')).toHaveCount(
      HIGHLIGHT_COLOR_TOKENS.length
    );
    for (const token of TEXT_COLOR_TOKENS) {
      await expect(styledText(page, 'text', token)).toHaveText(token);
    }
    await capture('palette');
  });
}
