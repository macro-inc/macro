import { expect, type Locator, type Page, test } from '@playwright/test';

async function compose(page: Page, text: string, options = '') {
  await page.goto(`/?command-menu&eligible${options}`);
  await page
    .getByRole('button', { name: 'Open Command K', exact: true })
    .click();
  await page.getByPlaceholder('Search...', { exact: true }).fill(text);
  await expect(
    page.getByRole('textbox', { name: 'Your input', exact: true })
  ).toBeFocused();
  return page.getByRole('dialog');
}

test('search messages from Julia writes its kind and sender into Search for, and searches them with no word', async ({
  page,
}) => {
  const dialog = await compose(page, 'search all recent messages from julia');
  const query = dialog.getByRole('textbox', {
    name: 'Search for',
    exact: true,
  });
  await expect(query).toHaveText('type:channel from:julia@macro.com');
  await expect(dialog.getByLabel('Search filters')).toHaveCount(0);
  // The service lists what a sender sent, so a sender alone is asked about.
  await expect(page.getByTestId('global-search-requests')).toContainText(
    '"query":"type:channel from:julia@macro.com"'
  );
  await expect(
    dialog.getByText('Add search text to search by sender or speaker.')
  ).toHaveCount(0);
  await query.click();
  await page.keyboard.press('End');
  await page.keyboard.type(' budget');
  await expect(page.getByTestId('global-search-requests')).toContainText(
    '"query":"type:channel from:julia@macro.com budget"'
  );
});

test('task search writes its status, priority, assignee and creator as operators before its words', async ({
  page,
}) => {
  const dialog = await compose(
    page,
    'search in progress high priority tasks assigned to julia created by john about android'
  );
  const operators =
    'type:task status:in_progress priority:high assignee:julia@macro.com author:john@example.com android';
  await expect(
    dialog.getByRole('textbox', { name: 'Search for', exact: true })
  ).toHaveText(operators);
  await expect(page.getByTestId('global-search-requests')).toContainText(
    `"query":"${operators}"`
  );
});

test('global Search requests carry the sender and the bound channel and render actual message snippets', async ({
  page,
}) => {
  const dialog = await compose(
    page,
    'search messages from julia in #sales about budget'
  );
  const results = dialog.getByRole('listbox', {
    name: 'Search results',
    exact: true,
  });
  await expect(
    dialog.getByRole('textbox', { name: 'Search for', exact: true })
  ).toHaveText('type:channel in:#sales from:julia@macro.com budget');
  await expect(results).toContainText('Julia shared the budget');
  await expect(results).not.toContainText('John reviewed');
  await expect(results.getByRole('option')).toHaveCount(1);
  await expect(results.locator('.soup-list-entity')).toHaveCount(1);
  // The channel goes by id; the sender is read from the text by the service.
  await expect(page.getByTestId('global-search-requests')).toContainText(
    '"query":"type:channel from:julia@macro.com budget"'
  );
  await expect(page.getByTestId('global-search-requests')).toContainText(
    '"channel_ids":["sales-channel"]'
  );
  const input = dialog.getByRole('textbox', {
    name: 'Your input',
    exact: true,
  });
  await input.press('ArrowDown');
  await input.press('Shift+Enter');
  await expect(dialog).toBeVisible();
  await expect(page.getByTestId('opened-search-result')).toHaveText('');
  await expect(input.locator('p')).toHaveCount(2);
});

test('an edited Search for keeps its sender while later predictions change the draft', async ({
  page,
}) => {
  const dialog = await compose(page, 'search messages from julia about budget');
  const query = dialog.getByRole('textbox', {
    name: 'Search for',
    exact: true,
  });
  await expect(query).toHaveText('type:channel from:julia@macro.com budget');
  await query.fill('type:channel from:john@example.com forecast');
  await dialog
    .getByRole('textbox', { name: 'Your input', exact: true })
    .fill('search messages from julia about forecast');
  const results = dialog.getByRole('listbox', {
    name: 'Search results',
    exact: true,
  });
  await expect(query).toHaveText('type:channel from:john@example.com forecast');
  await expect(results).toContainText('John reviewed the budget forecast');
  await expect(results).not.toContainText('Julia shared');
});

test('an edited Search for opens Search as typed at once when predictions are slow', async ({
  page,
}) => {
  const dialog = await compose(
    page,
    'search messages from julia about budget',
    '&later-extract-delay=60000'
  );
  const query = dialog.getByRole('textbox', {
    name: 'Search for',
    exact: true,
  });
  const submit = dialog.getByRole('button', {
    name: 'Search Macro',
    exact: true,
  });
  await expect(query).toHaveText('type:channel from:julia@macro.com budget');
  await expect(submit).toBeEnabled();
  await query.fill('type:channel from:john@example.com forecast');
  await expect(submit).toBeEnabled({ timeout: 2000 });
  await expect(
    dialog.getByRole('listbox', { name: 'Search results', exact: true })
  ).toContainText('John reviewed the budget forecast');
  await submit.click();
  await expect(dialog).not.toBeVisible();
  await expect(page.getByTestId('last-command-submission')).toContainText(
    '"query":"type:channel from:john@example.com forecast"'
  );
});

test('Search for edited before the first prediction lands submits as typed with Ctrl+Enter', async ({
  page,
}) => {
  const dialog = await compose(
    page,
    'search messages from julia about budget',
    '&extract-delay=2000'
  );
  const query = dialog.getByRole('textbox', {
    name: 'Search for',
    exact: true,
  });
  await expect(query).toHaveText('search messages from julia about budget');
  await query.fill('forecast');
  await expect(
    dialog.getByRole('button', { name: 'Search Macro', exact: true })
  ).toBeEnabled({ timeout: 1500 });
  // Later predictions leave the typed search as it is.
  await page.waitForTimeout(4500);
  await expect(query).toHaveText('forecast');
  await query.press('Control+Enter');
  await expect(dialog).not.toBeVisible();
  await expect(page.getByTestId('last-command-submission')).toContainText(
    '"query":"forecast"'
  );
});

test('a person the model extracted holds the search until it names someone, and a typed name searches by name', async ({
  page,
}) => {
  const dialog = await compose(page, 'search messages from Pat about budget');
  const query = dialog.getByRole('textbox', {
    name: 'Search for',
    exact: true,
  });
  await expect(query).toHaveText('type:channel from:Pat budget');
  // The directory matches no one to the extracted Pat, so nothing is sent.
  await expect(
    dialog.getByText('Choose a specific person or channel for Pat').first()
  ).toBeVisible();
  await expect(page.getByTestId('global-search-requests')).toHaveText('[]');
  // A word typed beside it leaves the extracted Pat as it was: still held.
  await query.click();
  await page.keyboard.press('End');
  await page.keyboard.type(' plan');
  await expect(query).toHaveText('type:channel from:Pat budget plan');
  await expect(
    dialog.getByText('Choose a specific person or channel for Pat').first()
  ).toBeVisible();
  await expect(page.getByTestId('global-search-requests')).toHaveText('[]');
  // A name typed in its place is searched by name, as the Search view does.
  await query.fill('type:channel from:Lee budget plan');
  await expect(page.getByTestId('global-search-requests')).toContainText(
    '"query":"type:channel from:Lee budget plan"'
  );
  await expect(
    dialog.getByText('Choose a specific person or channel for')
  ).toHaveCount(0);
  await query.fill('type:channel from:pat@ budget');
  await expect(
    dialog.getByText('Choose a specific person or channel for pat@').first()
  ).toBeVisible();
  await expect(page.getByTestId('global-search-requests')).not.toContainText(
    'from:pat@'
  );
  await query.fill('type:channel from:julia@macro.com budget');
  await expect(
    dialog.getByRole('listbox', { name: 'Search results', exact: true })
  ).toContainText('Julia shared the budget');
  await expect(page.getByTestId('global-search-requests')).toContainText(
    '"query":"type:channel from:julia@macro.com budget"'
  );
});

test('formatted main-input queries keep updating and search DMs use the full channel directory', async ({
  page,
}) => {
  const dialog = await compose(page, 'search all messages about __budget__');
  const input = dialog.getByRole('textbox', {
    name: 'Your input',
    exact: true,
  });
  const query = dialog.getByRole('textbox', {
    name: 'Search for',
    exact: true,
  });
  await expect(query).toContainText('budget');
  await input.fill('search messages about forecast');
  await expect(query).toHaveText('type:channel forecast');
  await input.fill('search messages in "Julia direct message" about budget');
  // The DM is bound to its id, so the name it is written with reaches it.
  await expect(query).toHaveText(
    'type:channel in:#"Julia direct message" budget'
  );
  await expect(page.getByTestId('global-search-requests')).toContainText(
    '"channel_ids":["julia-dm"]'
  );
});

test('the Documents filter rejects task hits from a full-text response', async ({
  page,
}) => {
  const dialog = await compose(page, 'search all my documents about Scope');
  const results = dialog.getByRole('listbox', {
    name: 'Search results',
    exact: true,
  });
  await expect(results).toContainText('Scope guide');
  await expect(results).not.toContainText('Scope task');
});

test('the arrows and Enter in Search for take its suggestion rows before the results', async ({
  page,
}) => {
  const dialog = await compose(page, 'search all my documents about Scope');
  const results = dialog.getByRole('listbox', {
    name: 'Search results',
    exact: true,
  });
  await expect(results).toContainText('Scope guide');
  const query = dialog.getByRole('textbox', {
    name: 'Search for',
    exact: true,
  });
  await query.click();
  await page.keyboard.press('End');
  // Statuses are offered only for types that have them, so a document
  // search takes the type rows.
  await page.keyboard.type(' type:');
  const rows = page.getByRole('listbox', {
    name: 'Search operators',
    exact: true,
  });
  await expect(rows.getByRole('option').first()).toBeVisible();
  await expect(results).toContainText('Scope guide');

  await expect(query).toBeFocused();
  await page.keyboard.press('ArrowDown');
  await page.keyboard.press('ArrowDown');
  await page.keyboard.press('ArrowUp');
  await expect(rows.getByRole('option', { selected: true })).toHaveText(
    'type:task'
  );
  await expect(results.getByRole('option', { selected: true })).toHaveCount(0);

  await page.keyboard.press('Enter');
  await expect(query).toHaveText('type:doc Scope type:task');
  await expect(query).toBeFocused();

  // Escape closes the rows, not the whole menu.
  await page.keyboard.type('pri');
  await expect(rows.getByRole('option')).toHaveCount(1);
  await page.keyboard.press('Escape');
  await expect(rows).toHaveCount(0);
  await expect(dialog).toBeVisible();
  await expect(query).toBeFocused();
});

test('ArrowUp in Search for with no row highlighted takes the last row, not the results', async ({
  page,
}) => {
  const dialog = await compose(page, 'search all my documents about Scope');
  const results = dialog.getByRole('listbox', {
    name: 'Search results',
    exact: true,
  });
  await expect(results).toContainText('Scope guide');
  const query = dialog.getByRole('textbox', {
    name: 'Search for',
    exact: true,
  });
  await query.click();
  await page.keyboard.press('End');
  await page.keyboard.type(' type:');
  const rows = page.getByRole('listbox', {
    name: 'Search operators',
    exact: true,
  });
  await expect(rows.getByRole('option').first()).toBeVisible();
  await expect(rows.getByRole('option', { selected: true })).toHaveCount(0);
  const last = await rows.getByRole('option').last().textContent();

  await page.keyboard.press('ArrowUp');
  await expect(rows.getByRole('option', { selected: true })).toHaveText(
    last ?? ''
  );
  await expect(results.getByRole('option', { selected: true })).toHaveCount(0);
  await expect(query).toBeFocused();
});

test('Cmd+K lists names from the search service while the cache is not answering', async ({
  page,
}) => {
  await page.goto('/?command-menu&eligible&stalled-cache');
  await page
    .getByRole('button', { name: 'Open Command K', exact: true })
    .click();
  await page.getByPlaceholder('Search...', { exact: true }).fill('Scope');
  const dialog = page.getByRole('dialog');
  // The cache never answers; past its budget the service's names list.
  await expect(
    dialog.getByRole('option', { name: /Scope guide/ })
  ).toBeVisible();
  await expect(dialog.getByText('Searching…', { exact: true })).toHaveCount(0);
  await expect(page.getByTestId('global-search-requests')).toContainText(
    '"search_on":"name"'
  );
  const dir = process.env.GLOBAL_SEARCH_SCREENSHOT_DIR;
  if (dir)
    await page.screenshot({
      path: `${dir}/stalled-cache-names-${test.info().project.name}.png`,
    });
});

test('ArrowDown past the last suggestion in Search for goes on to the results', async ({
  page,
}) => {
  const dialog = await compose(page, 'search all my documents about Scope');
  const results = dialog.getByRole('listbox', {
    name: 'Search results',
    exact: true,
  });
  await expect(results).toContainText('Scope guide');
  const query = dialog.getByRole('textbox', {
    name: 'Search for',
    exact: true,
  });
  await query.click();
  await page.keyboard.press('End');
  await page.keyboard.type(' type:');
  const rows = page.getByRole('listbox', {
    name: 'Search operators',
    exact: true,
  });
  await expect(rows.getByRole('option')).toHaveCount(8);
  // The search already names documents, so no row offers them again.
  await expect(
    rows.getByRole('option', { name: 'type:doc', exact: true })
  ).toHaveCount(0);

  for (let press = 0; press < 8; press++) {
    await page.keyboard.press('ArrowDown');
  }
  await expect(rows.getByRole('option', { selected: true })).toHaveText(
    'type:markdown'
  );
  await expect(results.getByRole('option', { selected: true })).toHaveCount(0);

  await page.keyboard.press('ArrowDown');
  await expect(rows).toHaveCount(0);
  await expect(results.getByRole('option', { selected: true })).toHaveText(
    /Scope guide/
  );
  await expect(query).toBeFocused();
});

/** Whether the page shows `element` at its top and bottom: nothing clips or
 * covers it there. */
const shownWhole = (element: Locator) =>
  element.evaluate((node) => {
    const rect = node.getBoundingClientRect();
    const x = rect.left + Math.min(12, rect.width / 2);
    return [rect.top + 2, rect.bottom - 2].every((y) => {
      const hit = document.elementFromPoint(x, y);
      return !!hit && node.contains(hit);
    });
  });

test('a short Command K keeps every Search for suggestion it highlights in view', async ({
  page,
}) => {
  await page.setViewportSize({ width: 1000, height: 600 });
  const dialog = await compose(page, 'search all my documents about Scope');
  await expect(
    dialog.getByRole('listbox', { name: 'Search results', exact: true })
  ).toContainText('Scope guide');
  const query = dialog.getByRole('textbox', {
    name: 'Search for',
    exact: true,
  });
  await query.click();
  await page.keyboard.press('End');
  await page.keyboard.type(' type:');
  const rows = page.getByRole('listbox', {
    name: 'Search operators',
    exact: true,
  });
  await expect(rows.getByRole('option')).toHaveCount(8);
  for (let press = 0; press < 8; press++) {
    await page.keyboard.press('ArrowDown');
    const highlighted = rows.getByRole('option', { selected: true });
    await expect.poll(() => shownWhole(highlighted)).toBe(true);
  }
  await expect(rows.getByRole('option', { selected: true })).toHaveText(
    'type:markdown'
  );
  // The field stays where it was, above the rows.
  await expect.poll(() => shownWhole(query)).toBe(true);
  const dir = process.env.GLOBAL_SEARCH_SCREENSHOT_DIR;
  if (dir)
    await page.screenshot({
      path: `${dir}/short-command-k-suggestions-${test.info().project.name}.png`,
    });
});

test('a very short Command K scrolls to a Search for suggestion its card cuts off', async ({
  page,
}) => {
  await page.setViewportSize({ width: 1000, height: 320 });
  const dialog = await compose(page, 'search all my documents about Scope');
  await expect(
    dialog.getByRole('listbox', { name: 'Search results', exact: true })
  ).toContainText('Scope guide');
  const query = dialog.getByRole('textbox', {
    name: 'Search for',
    exact: true,
  });
  await query.click();
  await page.keyboard.press('End');
  // Three rows fit the list's least room, so the list itself never scrolls.
  await page.keyboard.type(' type:m');
  const rows = page.getByRole('listbox', {
    name: 'Search operators',
    exact: true,
  });
  await expect(rows.getByRole('option')).toHaveCount(3);
  expect(
    await rows.evaluate((list) => list.scrollHeight <= list.clientHeight)
  ).toBe(true);
  const highlighted = rows.getByRole('option', { selected: true });
  for (let press = 0; press < 3; press++) {
    await page.keyboard.press('ArrowUp');
    await expect.poll(() => shownWhole(highlighted)).toBe(true);
  }
  await expect(query).toBeFocused();
  const dir = process.env.GLOBAL_SEARCH_SCREENSHOT_DIR;
  if (dir)
    await page.screenshot({
      path: `${dir}/very-short-command-k-suggestions-${test.info().project.name}.png`,
    });
});

test('Search for offers no sender the search already names', async ({
  page,
}) => {
  const dialog = await compose(page, 'search all my documents about Scope');
  const query = dialog.getByRole('textbox', {
    name: 'Search for',
    exact: true,
  });
  await query.click();
  await page.keyboard.press('End');
  await page.keyboard.type(' from:me OR from:john@example.com OR from:');
  const rows = page.getByRole('listbox', {
    name: 'Search operators',
    exact: true,
  });
  await expect(
    rows.getByRole('option', { name: /^from:julia@/ })
  ).toBeVisible();
  for (const named of [/^from:me\b/, /^from:john@example\.com\b/]) {
    await expect(rows.getByRole('option', { name: named })).toHaveCount(0);
  }
});

test('the shared global Search input keeps mention nodes when the host acknowledges the plain query', async ({
  page,
}) => {
  await page.goto('/?searchbar');
  const input = page.getByRole('textbox', {
    name: 'Standalone search',
    exact: true,
  });
  await expect(page.getByTestId('standalone-query-changes')).toHaveText('0');
  await page
    .getByRole('button', { name: 'Insert search mention', exact: true })
    .click();
  await expect(page.getByTestId('standalone-query')).toHaveText(
    'julia@macro.com budget'
  );
  await expect(input.locator('[data-user-mention]')).toHaveCount(1);
  await input.press('End');
  await page.keyboard.type(' forecast');
  await expect(page.getByTestId('standalone-query')).toHaveText(
    'julia@macro.com budget forecast'
  );
  await expect(input.locator('[data-user-mention]')).toHaveCount(1);
  const changes = await page
    .getByTestId('standalone-query-changes')
    .innerText();
  await page
    .getByRole('button', { name: 'Set external search', exact: true })
    .click();
  await expect(input).toHaveText('externally changed query');
  await expect(input.locator('[data-user-mention]')).toHaveCount(0);
  await expect(page.getByTestId('standalone-query-changes')).toHaveText(
    changes
  );
});

test('the shared global Search input keeps addresses it is given as text', async ({
  page,
}) => {
  await page.goto('/?searchbar');
  const input = page.getByRole('textbox', {
    name: 'Standalone search',
    exact: true,
  });
  await page
    .getByRole('button', { name: 'Set external address search', exact: true })
    .click();
  await expect(input).toHaveText(
    'comparison <ana@example.com> from:ana@example.com next'
  );
  await expect(input.locator('a')).toHaveCount(0);
  await input.press('End');
  await page.keyboard.type(' plan');
  await expect(page.getByTestId('standalone-query')).toHaveText(
    'comparison <ana@example.com> from:ana@example.com next plan'
  );
});

test('the shared global Search input pastes formatted text as plain words', async ({
  page,
}) => {
  await page.goto('/?searchbar');
  const input = page.getByRole('textbox', {
    name: 'Standalone search',
    exact: true,
  });
  await input.click();
  await input.evaluate((field) => {
    const data = new DataTransfer();
    data.setData('text/plain', 'frogs\nzzqx');
    data.setData('text/html', '<h2><b>frogs</b></h2><p>zzqx</p>');
    field.dispatchEvent(
      new ClipboardEvent('paste', {
        clipboardData: data,
        bubbles: true,
        cancelable: true,
      })
    );
  });
  await expect(page.getByTestId('standalone-query')).toHaveText('frogs zzqx');
  await expect(input.locator('h2, strong, b')).toHaveCount(0);

  await page.keyboard.type(' birds');
  await expect(page.getByTestId('standalone-query')).toHaveText(
    'frogs zzqx birds'
  );
});

test('names the clear key in the Clear tooltip on a Mac, where it clears the search', async ({
  page,
}) => {
  // The app reads the platform as it loads.
  await page.addInitScript(() =>
    Object.defineProperty(Navigator.prototype, 'platform', {
      get: () => 'MacIntel',
    })
  );
  await page.goto('/?searchbar&clear-key');
  const input = page.getByRole('textbox', {
    name: 'Standalone search',
    exact: true,
  });
  await input.click();
  await page.keyboard.type('budget forecast');
  const clear = page.getByRole('button', { name: 'Clear search' });
  await clear.hover();
  await expect(page.getByRole('tooltip')).toHaveText('Clear⌘⌫');

  await page.mouse.move(0, 0);
  await expect(page.getByRole('tooltip')).toBeHidden();
  await page.keyboard.press('Tab');
  await expect(clear).toBeFocused();
  await expect(page.getByRole('tooltip')).toHaveText('Clear⌘⌫');

  // From the start of the line, where the editor's own Cmd+Backspace
  // deletes nothing, only the field's clear key empties it.
  await input.click();
  await page.keyboard.press('Home');
  await page.keyboard.press('Meta+Backspace');
  await expect(page.getByTestId('standalone-query')).toHaveText('');
});

test('shows Clear alone where the search has no clear key', async ({
  page,
}) => {
  await page.addInitScript(() => {
    Object.defineProperty(Navigator.prototype, 'platform', {
      get: () => 'Linux x86_64',
    });
    Object.defineProperty(Navigator.prototype, 'userAgent', {
      get: () =>
        'Mozilla/5.0 (X11; Linux x86_64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/141.0.0.0 Safari/537.36',
    });
  });
  await page.goto('/?searchbar&clear-key');
  const input = page.getByRole('textbox', {
    name: 'Standalone search',
    exact: true,
  });
  await input.click();
  await page.keyboard.type('budget forecast');
  await page.getByRole('button', { name: 'Clear search' }).hover();
  await expect(page.getByRole('tooltip')).toHaveText('Clear');

  // Ctrl+Backspace deletes a word, as in any field.
  await input.click();
  await page.keyboard.press('End');
  await page.keyboard.press('Control+Backspace');
  await expect(page.getByTestId('standalone-query')).toHaveText('budget');
});

test('keeps typing in Search for in place while a sender is unresolved', async ({
  page,
}) => {
  const dialog = await compose(page, 'search messages from Pat about budget');
  const query = dialog.getByRole('textbox', {
    name: 'Search for',
    exact: true,
  });
  await query.fill('type:channel from:pat@ budget');
  await expect(
    dialog.getByText('Choose a specific person or channel for pat@').first()
  ).toBeVisible();
  await query.click();
  await page.keyboard.press('End');
  await page.keyboard.type(' plan', { delay: 80 });
  await expect(query).toHaveText('type:channel from:pat@ budget plan');
});

test('a result that comes back on the next page offers every match it has', async ({
  page,
}) => {
  const dialog = await compose(page, 'search messages from julia about budget');
  const query = dialog.getByRole('textbox', {
    name: 'Search for',
    exact: true,
  });
  await expect(query).toHaveText('type:channel from:julia@macro.com budget');
  await query.fill('minutes');
  const results = dialog.getByRole('listbox', {
    name: 'Search results',
    exact: true,
  });
  await expect(results.getByText('Board minutes')).toHaveCount(1);
  await expect(
    results.getByRole('button', { name: 'Show 2 matches', exact: true })
  ).toBeVisible();
  await dialog.getByRole('button', { name: 'Load more', exact: true }).click();
  // Two matches on each page, all four on its one row.
  await expect(results.getByText('Board minutes')).toHaveCount(1);
  await expect(
    results.getByRole('button', { name: 'Show 4 matches', exact: true })
  ).toBeVisible();
  const dir = process.env.GLOBAL_SEARCH_SCREENSHOT_DIR;
  if (dir)
    await page.screenshot({
      path: `${dir}/split-result-${test.info().project.name}.png`,
    });
});
