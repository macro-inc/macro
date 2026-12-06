import { expect, test } from '@playwright/test';

test('keeps the mobile editor focused as forms appear above it and Enter adds a line', async ({
  page,
}) => {
  await page.goto('/?mobile-search&eligible');
  await page
    .getByRole('button', { name: 'Open mobile search', exact: true })
    .tap();
  const input = page.getByRole('textbox', {
    name: 'Search or create',
    exact: true,
  });
  const original = await input.elementHandle();
  await input.fill('notification clicks are broken on iOS');
  const title = page.getByRole('textbox', { name: 'Title', exact: true });
  await expect(title).toBeVisible();
  await expect(input).toBeFocused();
  await expect(input).toHaveAttribute('enterkeyhint', 'enter');
  await input.press('End');
  await input.press('Enter');
  await input.pressSequentially('priority urgent');
  await expect(input).toHaveValue(
    'notification clicks are broken on iOS\npriority urgent'
  );
  expect(
    await original?.evaluate((element) => element === document.activeElement)
  ).toBe(true);
  await title.fill('Fix mobile notification routing');
  await input.fill(
    'notification clicks are broken on iOS\npriority urgent\nInclude Android\nInclude iOS\nInclude tablets\nCheck navigation\nAdd regression coverage'
  );
  await expect(title).toHaveText('Fix mobile notification routing');
  const description = page.getByRole('textbox', {
    name: 'Description',
    exact: true,
  });
  await description.fill(
    'Check notification routing on every device.\n'.repeat(40)
  );
  await page.evaluate(() =>
    document.documentElement.style.setProperty('--dvh', '5px')
  );
  await page.evaluate(() => new Promise(requestAnimationFrame));
  const fields = page.locator('[data-float-region="accessory"]');
  const fieldBounds = await fields.boundingBox();
  const inputBounds = await input.boundingBox();
  expect(fieldBounds!.y).toBeGreaterThanOrEqual(0);
  expect(fieldBounds!.y + fieldBounds!.height).toBeLessThanOrEqual(
    inputBounds!.y
  );
  expect(inputBounds!.y + inputBounds!.height).toBeLessThanOrEqual(500);
  const create = page.getByRole('button', { name: 'Create task', exact: true });
  await expect(create).toBeEnabled();
  await expect(create).toBeInViewport({ ratio: 1 });
  const card = page.locator('.universal-input-fields');
  const cardBounds = await card.boundingBox();
  const selector = page.getByLabel('Content type', { exact: true });
  const selectorBounds = await selector.boundingBox();
  const createBounds = await create.boundingBox();
  const content = page.getByRole('region', { name: 'Suggested fields' });
  const scrollTop = await content.evaluate((element) => element.scrollTop);
  await content.hover();
  await page.mouse.wheel(0, scrollTop ? -1000 : 1000);
  await expect(content).not.toHaveJSProperty('scrollTop', scrollTop);
  expect((await card.boundingBox())!.y).toBeCloseTo(cardBounds!.y);
  expect((await selector.boundingBox())!.y).toBeCloseTo(selectorBounds!.y);
  expect((await create.boundingBox())!.y).toBeCloseTo(createBounds!.y);
  await expect(selector).toBeInViewport({ ratio: 1 });
  await create.tap();
  await expect(page.getByTestId('command-submission-count')).toHaveText('1');
  await expect(page.getByTestId('last-command-submission')).toContainText(
    'Fix mobile notification routing'
  );
  await expect(input).toHaveValue('');
  await expect(input).toBeFocused();
  expect(await original?.evaluate((element) => element.isConnected)).toBe(true);
});

test('replaces the normal results and search starters with the card until the input is cleared', async ({
  page,
}) => {
  const failures: string[] = [];
  page.on('pageerror', (error) => failures.push(error.message));
  await page.goto('/?mobile-search&eligible&typed-search');
  await page
    .getByRole('button', { name: 'Open mobile search', exact: true })
    .tap();
  const input = page.getByRole('textbox', {
    name: 'Search or create',
    exact: true,
  });
  const starters = page.locator('header[aria-label="Search with"]');
  const results = page.getByRole('region', {
    name: 'Search results',
    exact: true,
  });
  await input.fill('John');
  await expect(starters).toBeVisible();
  await expect(results).toBeVisible();
  // A search checks no spelling; a draft does.
  await expect(input).toHaveAttribute('spellcheck', 'false');
  const original = await input.elementHandle();
  await input.fill('notification clicks are broken on iOS');
  await expect(
    page.getByRole('button', { name: 'Create task', exact: true })
  ).toBeEnabled();
  await expect(input).not.toHaveAttribute('spellcheck', 'false');
  await expect(starters).not.toBeVisible();
  await expect(results).not.toBeVisible();
  await input.fill('short');
  await expect(starters).not.toBeVisible();
  await expect(results).not.toBeVisible();
  expect(
    await original?.evaluate((element) => element === document.activeElement)
  ).toBe(true);
  await input.fill('');
  await expect(starters).toBeVisible();
  await expect(
    page.getByRole('button', { name: 'Create task', exact: true })
  ).not.toBeVisible();
  await expect(input).toBeFocused();
  expect(failures).toEqual([]);
});

test('keeps mobile email unsent until Send and submits the visible draft once', async ({
  page,
}) => {
  await page.goto('/?mobile-search&eligible');
  await page
    .getByRole('button', { name: 'Open mobile search', exact: true })
    .tap();
  const input = page.getByRole('textbox', {
    name: 'Search or create',
    exact: true,
  });
  await input.fill('Email John that I’ll be late today');
  const send = page.getByRole('button', { name: 'Send email', exact: true });
  await expect(send).toBeEnabled();
  await expect(page.getByTestId('command-submission-count')).toHaveText('0');
  await expect(
    page.getByRole('button', { name: 'Save as draft', exact: true })
  ).toBeEnabled();
  await expect(page.getByTestId('submit-shortcut')).not.toBeVisible();
  await send.scrollIntoViewIfNeeded();
  await send.tap();
  await expect(page.getByTestId('command-submission-count')).toHaveText('1');
  await expect(page.getByTestId('last-command-submission')).toContainText(
    'I’ll be late'
  );
  await expect(input).toHaveValue('');
  await expect(input).toBeFocused();
});

test('waits for IME composition before predicting from the mobile editor', async ({
  page,
}) => {
  await page.goto('/?mobile-search&eligible');
  await page
    .getByRole('button', { name: 'Open mobile search', exact: true })
    .tap();
  const input = page.getByRole('textbox', {
    name: 'Search or create',
    exact: true,
  });
  await input.evaluate((element) => {
    const textarea = element as HTMLTextAreaElement;
    textarea.dispatchEvent(
      new CompositionEvent('compositionstart', { bubbles: true })
    );
    textarea.value = 'notification clicks are broken on iOS';
    textarea.dispatchEvent(
      new InputEvent('input', { bubbles: true, isComposing: true })
    );
  });
  await expect(page.getByTestId('mobile-query')).toHaveText('');
  await expect(
    page.getByRole('button', { name: 'Create task', exact: true })
  ).not.toBeVisible();
  await input.dispatchEvent('compositionend');
  await expect(page.getByTestId('mobile-query')).toHaveText(
    'notification clicks are broken on iOS'
  );
  await expect(
    page.getByRole('button', { name: 'Create task', exact: true })
  ).toBeEnabled();
  await expect(input).toBeFocused();
});

test('writes the search filters into Search for on mobile and opens a filtered hit directly', async ({
  page,
}) => {
  await page.goto('/?mobile-search&eligible');
  await page
    .getByRole('button', { name: 'Open mobile search', exact: true })
    .tap();
  const input = page.getByRole('textbox', {
    name: 'Search or create',
    exact: true,
  });
  await input.fill('search messages from julia in #sales about budget');
  await expect(
    page.getByRole('textbox', { name: 'Search for', exact: true })
  ).toHaveText('type:channel in:#sales from:julia@macro.com budget');
  const results = page.getByRole('listbox', {
    name: 'Search results',
    exact: true,
  });
  await expect(results.getByRole('option')).toHaveCount(1);
  await expect(results).toContainText('Julia shared the budget');
  await expect(page.getByTestId('global-search-requests')).toContainText(
    '"query":"type:channel from:julia@macro.com budget"'
  );
  await expect(page.getByTestId('global-search-requests')).toContainText(
    '"channel_ids":["sales-channel"]'
  );
  await expect(
    page.getByRole('button', { name: 'Search', exact: true })
  ).not.toBeVisible();
  await results.getByRole('option').getByText('sales', { exact: true }).tap();
  await expect(page.getByTestId('opened-search-result')).toContainText(
    'sales-channel'
  );
  await expect(page.getByTestId('mobile-query')).toHaveText('');
  await expect(input).not.toBeVisible();
});

test('runs the search on the keyboard Search key and ends an operator still being typed', async ({
  page,
}) => {
  await page.goto('/?mobile-search&eligible');
  await page
    .getByRole('button', { name: 'Open mobile search', exact: true })
    .tap();
  const input = page.getByRole('textbox', {
    name: 'Search or create',
    exact: true,
  });
  await expect(input).toHaveAttribute('enterkeyhint', 'search');
  await input.fill('birds');
  await expect(page.getByTestId('global-search-requests')).toHaveText('[]');
  await input.press('Enter');
  await expect(input).toHaveValue('birds');
  await expect(input).not.toBeFocused();
  await expect(page.getByTestId('global-search-requests')).toContainText(
    '"query":"birds"'
  );
  await expect(page.getByTestId('mobile-query')).toHaveText('birds');
  const results = page.getByRole('region', {
    name: 'Search results',
    exact: true,
  });
  await page.goto('/?mobile-search&eligible&typed-search');
  await page
    .getByRole('button', { name: 'Open mobile search', exact: true })
    .tap();
  const dates = page.getByRole('listbox', { name: 'Date', exact: true });
  await input.fill('launch after:');
  await expect(dates).toBeVisible();
  await expect(results).not.toBeVisible();
  await input.press('Enter');
  await expect(input).toHaveValue('launch after: ');
  await expect(input).not.toBeFocused();
  await expect(dates).not.toBeVisible();
  await expect(results).toBeVisible();
});

test('keeps ordinary mobile search when the rollout flag is off and closes cleanly', async ({
  page,
}) => {
  await page.goto('/?mobile-search&eligible&no-universal');
  await page
    .getByRole('button', { name: 'Open mobile search', exact: true })
    .tap();
  const input = page.getByRole('textbox', { name: 'Search', exact: true });
  await expect(input).toHaveAttribute('enterkeyhint', 'search');
  await input.fill('notification clicks are broken on iOS');
  await input.press('Enter');
  await expect(input).toHaveValue('notification clicks are broken on iOS');
  await expect(input).not.toBeFocused();
  await expect(page.getByTestId('global-search-requests')).toContainText(
    '"query":"notification clicks are broken on iOS"'
  );
  await expect(
    page.getByRole('button', { name: 'Create task', exact: true })
  ).not.toBeVisible();
  await page.getByRole('button', { name: 'Close search', exact: true }).tap();
  await expect(input).not.toBeVisible();
  await expect(page.getByTestId('mobile-query')).toHaveText('');
});

test('a result that comes back on the next page offers every match it has', async ({
  page,
}) => {
  await page.goto('/?mobile-search&eligible&typed-search');
  await page
    .getByRole('button', { name: 'Open mobile search', exact: true })
    .tap();
  const input = page.getByRole('textbox', {
    name: 'Search or create',
    exact: true,
  });
  await input.fill('minutes');
  await input.press('Enter');
  const results = page.getByRole('region', {
    name: 'Search results',
    exact: true,
  });
  await expect(results.getByText('Board minutes')).toHaveCount(1);
  // The phone loads the next page near the end; its two matches join the row.
  await expect(
    results.getByRole('button', { name: 'Show 4 matches', exact: true })
  ).toBeVisible();
  const dir = process.env.MOBILE_SEARCH_SCREENSHOT_DIR;
  if (dir)
    await page.screenshot({
      path: `${dir}/split-result-${test.info().project.name}.png`,
    });
});

test('names both ORed types on the Type starter and keeps them when it is tapped', async ({
  page,
}) => {
  await page.goto('/?mobile-search&eligible&typed-search');
  await page
    .getByRole('button', { name: 'Open mobile search', exact: true })
    .tap();
  const input = page.getByRole('textbox', {
    name: 'Search or create',
    exact: true,
  });
  const starters = page.locator('header[aria-label="Search with"]');
  await input.fill('budget type:task OR type:meeting');
  const type = starters.getByRole('button', {
    name: 'Tasks or Calendar',
    exact: true,
  });
  await expect(type).toBeVisible();
  await type.tap();
  // Both types stay; the next one is picked from the suggestions.
  await expect(input).toHaveValue('budget type:task OR type:meeting type:');
  const suggestions = page.getByRole('listbox', {
    name: 'Search operators',
    exact: true,
  });
  const channel = suggestions.getByRole('option', { name: /^type:channel\b/ });
  await expect(channel).toBeVisible();
  // The types the search names aren't offered again, the calendar by any name.
  for (const named of [/^type:task\b/, /^type:calendar\b/, /^type:meeting\b/]) {
    await expect(suggestions.getByRole('option', { name: named })).toHaveCount(
      0
    );
  }
  const dir = process.env.MOBILE_SEARCH_SCREENSHOT_DIR;
  if (dir)
    await page.screenshot({
      path: `${dir}/type-suggestions-${test.info().project.name}.png`,
    });
  await channel.tap();
  await expect(input).toHaveValue(
    'budget type:task OR type:meeting type:channel '
  );
  await expect(
    starters.getByRole('button', {
      name: 'Tasks, Calendar, or Channels',
      exact: true,
    })
  ).toBeVisible();
  if (dir)
    await page.screenshot({
      path: `${dir}/type-starter-${test.info().project.name}.png`,
    });
});

test('names both ORed senders on the From starter and keeps them when it is tapped', async ({
  page,
}) => {
  await page.goto('/?mobile-search&eligible&typed-search');
  await page
    .getByRole('button', { name: 'Open mobile search', exact: true })
    .tap();
  const input = page.getByRole('textbox', {
    name: 'Search or create',
    exact: true,
  });
  const starters = page.locator('header[aria-label="Search with"]');
  await input.fill('budget from:me OR from:julia@macro.com');
  const from = starters.getByRole('button', {
    name: 'You or julia@macro.com',
    exact: true,
  });
  await expect(from).toBeVisible();
  await from.tap();
  // Both senders stay, and the next one joins them where its rows open.
  await expect(input).toHaveValue(
    'budget from:me OR from:julia@macro.com OR from:'
  );
  const suggestions = page.getByRole('listbox', {
    name: 'Search operators',
    exact: true,
  });
  // The senders it names aren't offered again; anyone else is.
  await expect(
    suggestions.getByRole('option', { name: /^from:john@example\.com\b/ })
  ).toBeVisible();
  for (const named of [/^from:me\b/, /^from:julia@/]) {
    await expect(suggestions.getByRole('option', { name: named })).toHaveCount(
      0
    );
  }
  const dir = process.env.MOBILE_SEARCH_SCREENSHOT_DIR;
  if (dir)
    await page.screenshot({
      path: `${dir}/from-starter-${test.info().project.name}.png`,
    });
});

test('a hardware keyboard highlights the last suggestion on ArrowUp, keeps the caret, and Enter picks the row', async ({
  page,
}) => {
  await page.goto('/?mobile-search&eligible&typed-search');
  await page
    .getByRole('button', { name: 'Open mobile search', exact: true })
    .tap();
  const input = page.getByRole('textbox', {
    name: 'Search or create',
    exact: true,
  });
  const caret = () =>
    input.evaluate((field: HTMLTextAreaElement) => [
      field.selectionStart,
      field.selectionEnd,
    ]);
  const suggestions = page.getByRole('listbox', {
    name: 'Search operators',
    exact: true,
  });
  const rows = suggestions.getByRole('option');
  const highlighted = suggestions.locator('[aria-selected="true"]');
  await input.pressSequentially('type:');
  await expect(rows.first()).toBeVisible();
  const count = await rows.count();
  expect(count).toBeGreaterThan(2);
  await expect(highlighted).toHaveCount(0);

  await input.press('ArrowUp');
  await expect(rows.nth(count - 1)).toHaveAttribute('aria-selected', 'true');
  expect(await caret()).toEqual([5, 5]);
  await expect(input).toHaveAttribute(
    'aria-activedescendant',
    (await rows.nth(count - 1).getAttribute('id')) ?? ''
  );
  await input.press('ArrowUp');
  await expect(rows.nth(count - 2)).toHaveAttribute('aria-selected', 'true');
  expect(await caret()).toEqual([5, 5]);

  // Shift+ArrowUp stays the field's: it selects the text, the rows keep theirs.
  await input.press('Shift+ArrowUp');
  expect(await caret()).toEqual([0, 5]);
  await expect(rows.nth(count - 2)).toHaveAttribute('aria-selected', 'true');
  await input.press('End');

  // ArrowDown walks back down; from the first row, ArrowUp returns to the field.
  await input.press('ArrowDown');
  await expect(rows.nth(count - 1)).toHaveAttribute('aria-selected', 'true');
  for (let step = 0; step < count; step++) await input.press('ArrowUp');
  await expect(highlighted).toHaveCount(0);
  await expect(input).not.toHaveAttribute('aria-activedescendant');
  await expect(input).toHaveAttribute(
    'aria-controls',
    (await suggestions.getAttribute('id')) ?? ''
  );
  expect(await caret()).toEqual([5, 5]);

  // Focus leaving the field and coming back starts the rows over.
  await input.press('ArrowUp');
  await expect(highlighted).toHaveCount(1);
  await input.blur();
  await input.focus();
  await expect(highlighted).toHaveCount(0);

  await input.press('ArrowUp');
  await input.press('ArrowUp');
  const picked = (await rows.nth(count - 2).textContent())?.match(
    /^type:\w+/
  )?.[0];
  expect(picked).toBeTruthy();
  await input.press('Enter');
  await expect(input).toHaveValue(`${picked} `);
  await expect(input).toBeFocused();
  await expect(page.getByTestId('global-search-requests')).toHaveText('[]');

  // A date operator's spans are walked the same way.
  const dates = page.getByRole('listbox', { name: 'Date', exact: true });
  await input.pressSequentially('newer_than:');
  await expect(dates).toBeVisible();
  const spans = dates.getByRole('option');
  await input.press('ArrowUp');
  await expect(spans.last()).toHaveAttribute('aria-selected', 'true');
  await input.press('Enter');
  await expect(input).toHaveValue(`${picked} newer_than:1y `);
  await expect(dates).not.toBeVisible();
  await expect(page.getByTestId('global-search-requests')).toHaveText('[]');

  const dir = process.env.MOBILE_SEARCH_SCREENSHOT_DIR;
  if (dir) {
    await input.pressSequentially('type:');
    await input.press('ArrowUp');
    await page.screenshot({
      path: `${dir}/keyboard-suggestions-${test.info().project.name}.png`,
    });
  }
});
