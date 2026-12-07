import { expect, type Page, test } from '@playwright/test';

async function commandK(page: Page, query: string) {
  await page.goto(`/?command-menu&eligible${query}`);
  await page
    .getByRole('button', { name: 'Open Command K', exact: true })
    .click();
  const search = page.getByPlaceholder('Search...', { exact: true });
  await expect(search).toBeFocused();
  return { dialog: page.getByRole('dialog'), search };
}

test('keeps a search written in operators a search, however long', async ({
  page,
}) => {
  const { dialog, search } = await commandK(page, '');
  const composer = dialog.getByRole('textbox', {
    name: 'Your input',
    exact: true,
  });
  // Plain words this long open the composer, so it has loaded and would take
  // the operators at once if they counted.
  await search.fill('find the launch plan from the offsite last week');
  await expect(composer).toBeVisible();
  await composer.press('ControlOrMeta+a');
  await composer.press('Backspace');
  await expect(search).toHaveValue('');
  await search.fill('type:task assignee:me status:in_progress');
  await expect(search).toHaveValue('type:task assignee:me status:in_progress');
  await expect(composer).not.toBeVisible();
  await expect(
    dialog.getByRole('option', { name: /Search for/ }).first()
  ).toBeVisible();
});

test('shows a draft title as typed, without Markdown escapes', async ({
  page,
}) => {
  const { dialog, search } = await commandK(page, '&classification=task');
  await search.fill('Fix the snake_case parser in the build pipeline');
  const input = dialog.getByRole('textbox', {
    name: 'Your input',
    exact: true,
  });
  await expect(input).toBeFocused();
  await expect(
    dialog.getByRole('textbox', { name: 'Title', exact: true })
  ).toHaveText('Fix the snake_case parser in the build pipeline');
});

test('keeps the typed words in Search for when extraction fails', async ({
  page,
}) => {
  const { dialog, search } = await commandK(page, '&extract-fail');
  await search.fill('find the frogs doc that teo shared with me last week');
  const query = dialog.getByRole('textbox', {
    name: 'Search for',
    exact: true,
  });
  await expect(
    dialog.getByText('Automatic suggestions are unavailable', { exact: false })
  ).toBeVisible();
  await expect(query).toHaveText(
    'find the frogs doc that teo shared with me last week'
  );
  await expect(page.getByTestId('global-search-requests')).toContainText(
    '"query":"find the frogs doc that teo shared with me last week"'
  );
});

/** Opens Command K again from the page, as Cmd+K would. */
async function reopen(page: Page) {
  await page
    .getByRole('button', { name: 'Open Command K', exact: true })
    .click();
  return page.getByRole('dialog');
}

test('brings a search closed with Escape back, selected, when Command K opens again', async ({
  page,
}) => {
  const { dialog, search } = await commandK(page, '');
  await search.fill('Scope');
  await search.press('Escape');
  await expect(dialog).toBeHidden();

  await reopen(page);
  const again = page.getByPlaceholder('Search...', { exact: true });
  await expect(again).toBeFocused();
  await expect(again).toHaveValue('Scope');
  expect(
    await again.evaluate((element: HTMLTextAreaElement) => [
      element.selectionStart,
      element.selectionEnd,
    ])
  ).toEqual([0, 'Scope'.length]);

  // Typing replaces it.
  await page.keyboard.type('Atlas');
  await expect(again).toHaveValue('Atlas');
});

test('brings an edited Search for back after Escape closes its suggestions, then Command K', async ({
  page,
}) => {
  const { dialog, search } = await commandK(page, '');
  const text = 'search messages from julia about budget';
  await search.fill(text);
  const query = dialog.getByRole('textbox', {
    name: 'Search for',
    exact: true,
  });
  await expect(query).toHaveText('type:channel from:julia@macro.com budget');
  await query.fill('type:channel budget from:');
  const rows = dialog.getByRole('listbox', {
    name: 'Search operators',
    exact: true,
  });
  await expect(rows.getByRole('option').first()).toBeVisible();

  await page.keyboard.press('Escape');
  await expect(rows).toHaveCount(0);
  await expect(dialog).toBeVisible();
  await page.keyboard.press('Escape');
  await expect(dialog).toBeHidden();

  const again = await reopen(page);
  const input = again.getByRole('textbox', { name: 'Your input', exact: true });
  await expect(input).toBeFocused();
  await expect(input).toHaveText(text);
  await expect(
    again.getByRole('textbox', { name: 'Search for', exact: true })
  ).toHaveText('type:channel budget from:');
  expect(await page.evaluate(() => window.getSelection()?.toString())).toBe(
    text
  );
});

test('reads a restored draft afresh once typing replaces its selected text', async ({
  page,
}) => {
  const { dialog, search } = await commandK(page, '');
  await search.fill('search messages from julia about budget');
  const query = dialog.getByRole('textbox', {
    name: 'Search for',
    exact: true,
  });
  await expect(query).toHaveText('type:channel from:julia@macro.com budget');
  await query.fill('type:channel budget from:');
  await page.keyboard.press('Escape');
  await page.keyboard.press('Escape');
  await expect(dialog).toBeHidden();

  const again = await reopen(page);
  const input = again.getByRole('textbox', { name: 'Your input', exact: true });
  await expect(input).toBeFocused();
  await page.keyboard.type('search all recent messages from julia');

  await expect(input).toHaveText('search all recent messages from julia');
  await expect(
    again.getByRole('textbox', { name: 'Search for', exact: true })
  ).toHaveText('type:channel from:julia@macro.com');
});

/** Leaves a draft whose Search for was edited by hand, and opens it again. */
async function reopenEditedDraft(page: Page) {
  const { dialog, search } = await commandK(page, '');
  await search.fill('search messages from julia about budget');
  const query = dialog.getByRole('textbox', {
    name: 'Search for',
    exact: true,
  });
  await expect(query).toHaveText('type:channel from:julia@macro.com budget');
  await query.fill('type:channel budget from:');
  await page.keyboard.press('Escape');
  await page.keyboard.press('Escape');
  await expect(dialog).toBeHidden();

  const again = await reopen(page);
  const input = again.getByRole('textbox', { name: 'Your input', exact: true });
  await expect(input).toBeFocused();
  return {
    input,
    query: again.getByRole('textbox', { name: 'Search for', exact: true }),
  };
}

test('reads a restored draft afresh when pasted text replaces its selected text, however alike', async ({
  page,
}) => {
  const { input, query } = await reopenEditedDraft(page);
  await input.evaluate((element, text) => {
    const data = new DataTransfer();
    data.setData('text/plain', text);
    element.dispatchEvent(
      new ClipboardEvent('paste', {
        clipboardData: data,
        bubbles: true,
        cancelable: true,
      })
    );
  }, 'search messages from julia about forecast');

  await expect(input).toHaveText('search messages from julia about forecast');
  await expect(query).toHaveText('type:channel from:julia@macro.com forecast');
});

test("keeps a restored draft's fields when its first edit leaves the rest of its text", async ({
  page,
}) => {
  const { input, query } = await reopenEditedDraft(page);
  await page.keyboard.press('End');
  await page.keyboard.type(' today');

  await expect(input).toHaveText(
    'search messages from julia about budget today'
  );
  await expect(query).toHaveText('type:channel budget from:');
});

test("keeps a restored draft's fields when its selected text is formatted", async ({
  page,
}) => {
  const { input, query } = await reopenEditedDraft(page);
  await page.keyboard.press('ControlOrMeta+b');

  await expect(input.locator('strong, b')).toHaveText(
    'search messages from julia about budget'
  );
  await expect(query).toHaveText('type:channel budget from:');
});

/** The format bar's Bold button. */
function formatBar(page: Page) {
  return page.locator('button[aria-label="Bold"]');
}

/** Reopens an edited draft, its text selected without the format bar. */
async function reopenWithoutFormatBar(page: Page) {
  const draft = await reopenEditedDraft(page);
  // The bar follows a selection after 100 ms.
  await page.waitForTimeout(500);
  await expect(formatBar(page)).toBeHidden();
  return draft;
}

test('shows the format bar over a restored composer once the person changes its selection', async ({
  page,
}) => {
  await reopenWithoutFormatBar(page);
  await page.keyboard.press('Shift+ArrowLeft');
  await expect(formatBar(page)).toBeVisible();
});

test('shows the format bar over a restored composer when the person selects all of it', async ({
  page,
}) => {
  await reopenWithoutFormatBar(page);
  await page.keyboard.press('ControlOrMeta+a');
  await expect(formatBar(page)).toBeVisible();
});

test('shows the format bar over a restored composer when the person double-clicks a word', async ({
  page,
}) => {
  const { input } = await reopenWithoutFormatBar(page);
  await input.getByText('messages', { exact: false }).dblclick({
    position: { x: 80, y: 8 },
  });
  expect(await page.evaluate(() => window.getSelection()?.toString())).toBe(
    'messages'
  );
  await expect(formatBar(page)).toBeVisible();
});

test('keeps the format bar closed when a restored composer is formatted from the keyboard', async ({
  page,
}) => {
  const { input } = await reopenWithoutFormatBar(page);
  await page.keyboard.press('ControlOrMeta+b');
  await expect(input.locator('strong, b')).toHaveText(
    'search messages from julia about budget'
  );
  await page.waitForTimeout(500);
  await expect(formatBar(page)).toBeHidden();
});

test('keeps the format bar closed when a restored composer with mixed formatting is formatted from the keyboard', async ({
  page,
}) => {
  const { dialog, search } = await commandK(page, '');
  await search.fill('search messages from julia about **budget**');
  const input = dialog.getByRole('textbox', {
    name: 'Your input',
    exact: true,
  });
  await expect(input.locator('strong, b')).toHaveText('budget');
  await page.mouse.click(5, 5);
  await expect(dialog).toBeHidden();

  const again = await reopen(page);
  const restored = again.getByRole('textbox', {
    name: 'Your input',
    exact: true,
  });
  await expect(restored.locator('strong, b')).toHaveText('budget');
  await page.waitForTimeout(500);
  await expect(formatBar(page)).toBeHidden();

  // Bolding all of it merges the plain and bold text into one node.
  await page.keyboard.press('ControlOrMeta+b');
  await expect(restored.locator('strong, b')).toHaveText(
    'search messages from julia about budget'
  );
  await page.waitForTimeout(500);
  await expect(formatBar(page)).toBeHidden();

  await page.keyboard.press('Shift+ArrowLeft');
  await expect(formatBar(page)).toBeVisible();
});

test('closes the format bar on the first Escape and Command K on the next', async ({
  page,
}) => {
  const { dialog, search } = await commandK(page, '');
  const text = 'search messages from julia about budget';
  await search.fill(text);
  const input = dialog.getByRole('textbox', {
    name: 'Your input',
    exact: true,
  });
  await expect(input).toBeFocused();
  await expect(
    dialog.getByRole('textbox', { name: 'Search for', exact: true })
  ).toHaveText('type:channel from:julia@macro.com budget');
  await page.keyboard.press('ControlOrMeta+a');
  await expect(formatBar(page)).toBeVisible();

  await page.keyboard.press('Escape');
  await expect(formatBar(page)).toBeHidden();
  await expect(dialog).toBeVisible();
  await expect(input).toBeFocused();
  await expect(input).toHaveText(text);

  await page.keyboard.press('Escape');
  await expect(dialog).toBeHidden();
  const again = await reopen(page);
  await expect(
    again.getByRole('textbox', { name: 'Your input', exact: true })
  ).toHaveText(text);
});

test('formats the composer from the format bar and its menus with the mouse', async ({
  page,
}) => {
  const { dialog, search } = await commandK(page, '');
  const text = 'search messages from julia about budget';
  await search.fill(text);
  await expect(
    dialog.getByRole('textbox', { name: 'Search for', exact: true })
  ).toHaveText('type:channel from:julia@macro.com budget');
  const input = dialog.getByRole('textbox', {
    name: 'Your input',
    exact: true,
  });
  await expect(input).toBeFocused();
  await page.keyboard.press('ControlOrMeta+a');
  await formatBar(page).click();
  await expect(input.locator('strong, b')).toHaveText(text);

  const bar = page.locator('[role="toolbar"]');
  await bar.locator('button[aria-haspopup]').first().click();
  await page.locator('button[aria-label="Strikethrough"]').click();
  // The open menu hides the dialog, and the bar in it, from the
  // accessibility tree.
  const composerText = page.locator(
    '[role="dialog"] [aria-label="Your input"] [data-lexical-text]'
  );
  await expect(composerText).toHaveCSS('text-decoration-line', 'line-through');

  await page.keyboard.press('Escape');
  await expect(page.locator('button[aria-label="Strikethrough"]')).toBeHidden();
  await expect(dialog).toBeVisible();
  await expect(input).toBeFocused();

  await bar.locator('button', { hasText: 'Body' }).click();
  await page.getByRole('menuitemradio', { name: 'Quote' }).click();
  await expect(input.locator('blockquote')).toHaveText(text);
  await expect(dialog).toBeVisible();
  await expect(input).toBeFocused();
});

test('brings a search back with the Search for it had, inferring nothing again', async ({
  page,
}) => {
  const { dialog, search } = await commandK(page, '');
  const extracted = 'type:channel from:julia@macro.com budget';
  await search.fill('search messages from julia about budget');
  await expect(
    dialog.getByRole('textbox', { name: 'Search for', exact: true })
  ).toHaveText(extracted);
  await page.keyboard.press('Escape');
  await expect(dialog).toBeHidden();
  const inferences = page.getByTestId('command-inference-count');
  const before = await inferences.textContent();

  await page.evaluate(() => {
    const seen: string[] = [];
    Object.assign(window, { searchForSeen: seen });
    new MutationObserver(() => {
      const value = document.querySelector(
        '[role="dialog"] [aria-label="Search for"]'
      )?.textContent;
      if (value !== undefined && seen.at(-1) !== value) seen.push(value);
    }).observe(document.body, {
      subtree: true,
      childList: true,
      characterData: true,
    });
  });
  const again = await reopen(page);
  await expect(
    again.getByRole('textbox', { name: 'Search for', exact: true })
  ).toHaveText(extracted);
  await page.waitForTimeout(1000);
  expect(
    await page.evaluate(
      () => (window as unknown as { searchForSeen: string[] }).searchForSeen
    )
  ).toEqual([extracted]);
  await expect(inferences).toHaveText(before ?? '');
});

async function openLinkEditor(page: Page) {
  const { dialog, search } = await commandK(page, '');
  const text = 'search messages from julia about budget';
  await search.fill(text);
  await expect(
    dialog.getByRole('textbox', { name: 'Search for', exact: true })
  ).toHaveText('type:channel from:julia@macro.com budget');
  await page.keyboard.press('ControlOrMeta+a');
  await page.getByRole('button', { name: 'Insert Link', exact: true }).click();
  const url = page.getByPlaceholder('https://example.com');
  await url.click();
  return {
    dialog,
    text,
    url,
    input: dialog.getByRole('textbox', { name: 'Your input', exact: true }),
  };
}

test("links the composer's text from the format bar with the mouse", async ({
  page,
}) => {
  const { dialog, text, url, input } = await openLinkEditor(page);
  await url.fill('https://example.com/budget');
  await page.keyboard.press('Enter');
  await expect(input.locator('a')).toHaveAttribute(
    'href',
    'https://example.com/budget'
  );
  await expect(input.locator('a')).toHaveText(text);
  await expect(dialog).toBeVisible();
});

test('closes the link editor, then the format bar, then Command K on Escape', async ({
  page,
}) => {
  const { dialog, url, input } = await openLinkEditor(page);
  await page.keyboard.press('Escape');
  await expect(url).toBeHidden();
  await expect(formatBar(page)).toBeVisible();
  await expect(input).toBeFocused();
  await page.keyboard.press('Escape');
  await expect(formatBar(page)).toBeHidden();
  await expect(dialog).toBeVisible();
  await page.keyboard.press('Escape');
  await expect(dialog).toBeHidden();
});

test('keeps the extracted Search for while formatting leaves the words as they were', async ({
  page,
}) => {
  // A second extraction would take a minute, showing the typed words meanwhile.
  const { dialog, search } = await commandK(page, '&later-extract-delay=60000');
  await search.fill('search messages from julia about budget');
  const query = dialog.getByRole('textbox', {
    name: 'Search for',
    exact: true,
  });
  await expect(query).toHaveText('type:channel from:julia@macro.com budget');
  const input = dialog.getByRole('textbox', {
    name: 'Your input',
    exact: true,
  });
  await page.keyboard.press('ControlOrMeta+a');
  await page.keyboard.press('ControlOrMeta+b');
  await expect(input.locator('strong, b')).toHaveText(
    'search messages from julia about budget'
  );

  await page.waitForTimeout(500);
  await expect(query).toHaveText('type:channel from:julia@macro.com budget');
});

test('extracts Search for again when an edit changes the words', async ({
  page,
}) => {
  const { dialog, search } = await commandK(page, '');
  await search.fill('search messages from julia about budget');
  const query = dialog.getByRole('textbox', {
    name: 'Search for',
    exact: true,
  });
  await expect(query).toHaveText('type:channel from:julia@macro.com budget');
  await page.keyboard.press('End');
  for (let i = 0; i < 'budget'.length; i++) {
    await page.keyboard.press('Backspace');
  }
  await page.keyboard.type('forecast');

  await expect(query).toHaveText('type:channel from:julia@macro.com forecast');
});

test('opens a cleared restored composer afresh when the same text comes back', async ({
  page,
}) => {
  const { input } = await reopenEditedDraft(page);
  await page.keyboard.press('Backspace');
  await expect(input).toBeHidden();
  const search = page.getByPlaceholder('Search...', { exact: true });
  await expect(search).toHaveValue('');

  await search.fill('search messages from julia about budget');
  await expect(
    page
      .getByRole('dialog')
      .getByRole('textbox', { name: 'Search for', exact: true })
  ).toHaveText('type:channel from:julia@macro.com budget');
});

test.describe('with an input method on Firefox', () => {
  // Lexical, reading the user agent, starts a composition over a selection by
  // putting a no-break space in its place, as on Firefox and Safari.
  test.use({
    userAgent:
      'Mozilla/5.0 (X11; Linux x86_64; rv:140.0) Gecko/20100101 Firefox/140.0',
  });

  test('keeps the restored composer open while a composition starts over its text, and closes it when one ends with nothing typed', async ({
    page,
  }) => {
    const { input } = await reopenEditedDraft(page);
    await input.evaluate((element) =>
      element.dispatchEvent(
        new CompositionEvent('compositionstart', { data: '', bubbles: true })
      )
    );
    // Lexical's placeholder, then the zero-width space it ends composing text with.
    await expect
      .poll(() => input.evaluate((element) => element.textContent))
      .toBe('\u00a0\u200b');
    await expect(input).toBeVisible();
    await expect(input).toBeFocused();

    await input.evaluate((element) => {
      element.dispatchEvent(
        new CompositionEvent('compositionend', { data: '', bubbles: true })
      );
      element.dispatchEvent(
        new InputEvent('input', {
          inputType: 'insertCompositionText',
          data: null,
          bubbles: true,
        })
      );
    });
    await expect(input).toBeHidden();
    await expect(
      page.getByPlaceholder('Search...', { exact: true })
    ).toHaveValue('');
  });

  test('keeps none of the text a composition replaced when Command K closes during it', async ({
    page,
  }) => {
    const { input } = await reopenEditedDraft(page);
    await input.evaluate((element) =>
      element.dispatchEvent(
        new CompositionEvent('compositionstart', { data: '', bubbles: true })
      )
    );
    await expect
      .poll(() => input.evaluate((element) => element.textContent))
      .toBe('\u00a0\u200b');
    await page.mouse.click(5, 5);
    await expect(page.getByRole('dialog')).toBeHidden();

    await reopen(page);
    await expect(
      page.getByPlaceholder('Search...', { exact: true })
    ).toHaveValue('');
  });
});

test('opens empty after a search was acted on', async ({ page }) => {
  const { dialog, search } = await commandK(page, '');
  await search.fill('Scope');
  await search.press('Escape');
  await reopen(page);
  const again = page.getByPlaceholder('Search...', { exact: true });
  await expect(again).toHaveValue('Scope');
  await again.press('Enter');
  await expect(dialog).toBeHidden();

  await reopen(page);
  await expect(page.getByPlaceholder('Search...', { exact: true })).toHaveValue(
    ''
  );
});
