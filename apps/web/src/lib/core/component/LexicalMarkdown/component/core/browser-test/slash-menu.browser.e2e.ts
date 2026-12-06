import { expect, type Page, test } from '@playwright/test';

test.beforeEach(async ({ page, context, hasTouch }) => {
  test.skip(hasTouch, 'The slash menu is typed from a hardware keyboard');
  await context.route('**/*', async (route) => {
    const url = new URL(route.request().url());
    if (url.hostname === 'localhost') await route.continue();
    else await route.abort();
  });
  await page.goto(
    '/src/lib/core/component/LexicalMarkdown/component/core/browser-test/slash-menu.html'
  );
});

function documentEditor(page: Page) {
  return page
    .getByTestId('document')
    .getByRole('textbox', { name: 'Document' });
}

async function openMenu(page: Page) {
  const editor = documentEditor(page);
  await editor.locator('p').last().click();
  await expect(editor).toBeFocused();
  // Start a new empty line below the text.
  await page.keyboard.press('End');
  await page.keyboard.press('Enter');
  await page.keyboard.type('/');
  const menu = page.getByRole('listbox', { name: 'Commands' });
  await expect(menu).toBeVisible();
  return menu;
}

/** Waits for the menu's open animation, which scales it. */
async function settled(menu: ReturnType<Page['getByRole']>) {
  await menu.evaluate((el) =>
    Promise.all(
      (el.closest('[data-holds-prompts]') ?? el)
        .getAnimations({ subtree: true })
        .map((a) => a.finished)
    )
  );
}

async function center(row: ReturnType<Page['getByRole']>) {
  const box = await row.boundingBox();
  if (!box) throw new Error('row has no box');
  return { x: box.x + box.width / 2, y: box.y + box.height / 2 };
}

test('a pointer resting over the menu does not steal the selection', async ({
  page,
}) => {
  let menu = await openMenu(page);
  const rows = menu.getByRole('option');

  // Rest the pointer on the third row, then close the menu without moving it.
  const third = await center(rows.nth(2));
  await page.mouse.move(third.x, third.y, { steps: 2 });
  await expect(rows.nth(2)).toHaveAttribute('aria-selected', 'true');
  await page.keyboard.press('Escape');
  await expect(menu).toBeHidden();
  await page.keyboard.press('Backspace');

  // Reopen under the still pointer: the first row stays selected.
  await page.keyboard.type('/');
  menu = page.getByRole('listbox', { name: 'Commands' });
  await expect(menu).toBeVisible();
  await expect(rows.first()).toHaveAttribute('aria-selected', 'true');

  // Filter so that a later result sits under the still pointer: Enter still
  // runs the first result.
  await page.keyboard.type('list');
  await expect(rows.first()).toHaveText(/Bullet List/);
  await expect(rows.nth(2)).toBeVisible();
  await expect(rows.first()).toHaveAttribute('aria-selected', 'true');
  await page.keyboard.press('Enter');
  await expect(menu).toBeHidden();
  const editor = documentEditor(page);
  await expect(editor.locator('ul > li')).toHaveCount(1);
  await expect(editor.locator('li[role="checkbox"]')).toHaveCount(0);
});

test('moving the pointer onto a row selects it', async ({ page }) => {
  const menu = await openMenu(page);
  const rows = menu.getByRole('option');
  await expect(rows.first()).toHaveAttribute('aria-selected', 'true');
  const target = await center(rows.nth(3));
  await page.mouse.move(target.x, target.y, { steps: 2 });
  await expect(rows.nth(3)).toHaveAttribute('aria-selected', 'true');
  await expect(rows.first()).toHaveAttribute('aria-selected', 'false');
});

test('commands sit in sections the arrow keys walk across', async ({
  page,
}) => {
  const menu = await openMenu(page);
  const groups = menu.getByRole('group');
  await expect(groups).toHaveCount(5);
  for (const [i, name] of ['Text', 'Lists', 'Media', 'Macro', 'Data'].entries())
    await expect(groups.nth(i)).toHaveAccessibleName(name);

  const selected = menu.locator('[role="option"][aria-selected="true"]');
  const textRows = await groups.nth(0).getByRole('option').count();
  for (let i = 1; i < textRows; i++) await page.keyboard.press('ArrowDown');
  await expect(selected).toHaveText(/Math/);
  await page.keyboard.press('ArrowDown');
  await expect(selected).toHaveText(/Bullet List/);

  // Up from the first command wraps to the last.
  for (let i = 0; i < textRows + 1; i++) await page.keyboard.press('ArrowUp');
  await expect(selected).toHaveText(/Query/);
  await expect(selected).toBeInViewport();
});

test('a filter matches word starts and names each row section', async ({
  page,
}) => {
  const menu = await openMenu(page);
  await page.keyboard.type('table');
  const rows = menu.getByRole('option');
  await expect(menu.getByRole('group', { name: 'Results' })).toBeVisible();
  await expect(menu.getByRole('group')).toHaveCount(1);
  await expect(rows).toHaveCount(1);
  await expect(rows.first()).toHaveText(/Table\s*Data/);

  for (const _ of 'table') await page.keyboard.press('Backspace');
  await page.keyboard.type('exec');
  await expect(rows).toHaveCount(1);
  await expect(rows.first()).toHaveText(/Prompt\s*Macro/);

  // No match: Enter does nothing and the typed text stays.
  await page.keyboard.type('zzz');
  await expect(menu).toContainText('No results');
  await page.keyboard.press('Enter');
  await expect(menu).toBeVisible();
  await expect(documentEditor(page)).toContainText('/execzzz');
});

test('Enter runs a row of the query on screen and a new slash starts empty', async ({
  page,
}) => {
  const menu = await openMenu(page);
  const rows = menu.getByRole('option');
  await page.keyboard.type('list');
  await expect(rows.first()).toHaveText(/Bullet List/);

  // Enter right after a non-matching key runs nothing.
  await page.keyboard.type('zzz');
  await page.keyboard.press('Enter');
  const editor = documentEditor(page);
  await expect(editor).toContainText('/listzzz');
  await expect(editor.locator('ul')).toHaveCount(0);

  // Back to matches, the first row is selected again.
  for (const _ of 'zzz') await page.keyboard.press('Backspace');
  await expect(rows.first()).toHaveAttribute('aria-selected', 'true');

  // Close, erase the slash and its filter, and type a fresh slash.
  await page.keyboard.press('Escape');
  for (const _ of '/list') await page.keyboard.press('Backspace');
  await page.keyboard.type('/');
  await expect(menu.getByRole('group')).toHaveCount(5);
});

test('Heading 4 comes from the menu and from its trigger', async ({ page }) => {
  await openMenu(page);
  await page.keyboard.type('heading 4');
  await page.keyboard.press('Enter');
  await page.keyboard.type('From the menu');
  const editor = documentEditor(page);
  await expect(editor.locator('h4')).toHaveText('From the menu');

  await page.keyboard.press('Enter');
  await page.keyboard.type('#### From the trigger');
  await expect(editor.locator('h4')).toHaveText([
    'From the menu',
    'From the trigger',
  ]);
});

test('Toggle comes from the Lists section, with its controls', async ({
  page,
}) => {
  const menu = await openMenu(page);
  await expect(
    menu
      .getByRole('group', { name: 'Lists' })
      .getByRole('option', { name: /Toggle/ })
  ).toBeVisible();
  await page.keyboard.type('toggle');
  await page.keyboard.press('Enter');
  await page.keyboard.type('Details');
  const editor = documentEditor(page);
  await expect(editor.locator('.md-toggle-summary')).toHaveText('Details');
  // The composer shell passes the chevron's click through.
  await page.getByRole('button', { name: 'Collapse toggle' }).click();
  await expect(
    page.getByRole('button', { name: 'Expand toggle' })
  ).toHaveAttribute('aria-expanded', 'false');
});

test('Callout comes from the Text section, with its controls', async ({
  page,
}) => {
  const menu = await openMenu(page);
  await expect(
    menu
      .getByRole('group', { name: 'Text' })
      .getByRole('option', { name: /Callout/ })
  ).toBeVisible();
  await page.keyboard.type('callout');
  await page.keyboard.press('Enter');
  await page.keyboard.type('Heads up');
  const editor = documentEditor(page);
  await expect(editor.locator('.md-callout')).toContainText('Heads up');
  const tone = page.getByRole('button', { name: 'Callout style: Info' });
  await tone.click();
  await page.getByRole('menuitemradio', { name: 'Warning' }).click();
  const warning = page.getByRole('button', { name: 'Callout style: Warning' });
  await expect(warning).toBeVisible();
  // And from the keyboard.
  await warning.focus();
  await page.keyboard.press('Enter');
  await expect(page.getByRole('menuitemradio', { name: 'Info' })).toBeVisible();
  await page.keyboard.press('Escape');
  await expect(page.getByRole('menuitemradio', { name: 'Info' })).toBeHidden();
  await editor.locator('.md-callout p').last().click();
  await page.keyboard.press('End');
  // Enter on the empty last line leaves the callout.
  await page.keyboard.press('Enter');
  await page.keyboard.press('Enter');
  await page.keyboard.type('After');
  await expect(editor.locator(':scope > p').last()).toHaveText('After');
});

test('Date inserts today with its picker open', async ({ page }) => {
  await openMenu(page);
  await page.keyboard.type('date');
  await page.keyboard.press('Enter');
  const editor = documentEditor(page);
  const chip = editor.locator('[data-date-mention]');
  await expect(chip).toHaveText('Today');
  await expect(editor).not.toContainText('/date');
  // The picker opens on this month.
  const now = new Date();
  const month = now.toLocaleString('en-US', { month: 'long' });
  const picker = page.getByText(`${month} ${now.getFullYear()}`, {
    exact: true,
  });
  await expect(picker).toBeVisible();

  // Typing goes on after the chip and closes the picker.
  await page.keyboard.type(' is due');
  await expect(picker).toBeHidden();
  await expect(editor).toContainText('Today is due');

  // Escape closes a picker the caret still rests beside.
  await page.keyboard.type(', or ');
  await page.keyboard.type('/date');
  await page.keyboard.press('Enter');
  await expect(chip).toHaveCount(2);
  await expect(picker).toBeVisible();
  await page.keyboard.press('Escape');
  await expect(picker).toBeHidden();
  await expect(editor).toBeFocused();
});

test('the menu shows eleven rows and opens upward near the bottom', async ({
  page,
}) => {
  let menu = await openMenu(page);
  await settled(menu);
  const box = await menu.boundingBox();
  if (!box) throw new Error('menu has no box');
  const rows = menu.getByRole('option');
  let visible = 0;
  for (const row of await rows.all()) {
    const r = await row.boundingBox();
    if (r && r.y >= box.y && r.y + r.height <= box.y + box.height) visible++;
  }
  // 420px holds eleven rows and two section labels.
  expect(box.height).toBeLessThanOrEqual(420);
  expect(visible).toBeGreaterThanOrEqual(11);

  // Push the caret near the bottom of the viewport.
  await page.keyboard.press('Escape');
  await page.keyboard.press('Backspace');
  const editor = documentEditor(page);
  for (let i = 0; i < 40; i++) {
    const caret = await editor.locator('p').last().boundingBox();
    if (caret && caret.y > 900 - 150) break;
    await page.keyboard.press('Enter');
  }
  await page.keyboard.type('/');
  menu = page.getByRole('listbox', { name: 'Commands' });
  await expect(menu).toBeVisible();
  await settled(menu);
  const caret = await editor.locator('p').last().boundingBox();
  const above = await menu.boundingBox();
  if (!caret || !above) throw new Error('missing box');
  expect(above.y + above.height).toBeLessThanOrEqual(caret.y + 1);
  expect(above.y).toBeGreaterThanOrEqual(0);
});

test('the empty line holding the caret shows a hint', async ({ page }) => {
  const editor = documentEditor(page);
  await editor.locator('p').last().click();
  await page.keyboard.press('End');
  await page.keyboard.press('Enter');
  await page.keyboard.press('Enter');
  const hinted = editor.locator('[data-empty-line-hint]');
  await expect(hinted).toHaveCount(1);
  await expect(hinted).toHaveAttribute(
    'data-empty-line-hint',
    'Press / for commands, @ to mention'
  );
  // Only the caret's line, the last one, is hinted, and in place.
  const empty = editor.locator('p').last();
  await expect(empty).toHaveAttribute('data-empty-line-hint');
  const height = (await empty.boundingBox())?.height;
  const before = await empty.evaluate((el) => {
    const style = getComputedStyle(el, '::before');
    return { content: style.content, position: style.position };
  });
  expect(before).toEqual({
    content: '"Press / for commands, @ to mention"',
    position: 'absolute',
  });

  // The first key takes the hint away; erasing it brings it back.
  await page.keyboard.type('a');
  await expect(hinted).toHaveCount(0);
  await page.keyboard.press('Backspace');
  await expect(empty).toHaveAttribute('data-empty-line-hint');
  expect((await empty.boundingBox())?.height).toBe(height);

  // An empty heading names its level.
  await page.keyboard.type('## ');
  await expect(editor.locator('h2')).toHaveAttribute(
    'data-empty-line-hint',
    'Heading 2'
  );

  // Leaving the editor hides it.
  await editor.evaluate((el) => el.blur());
  await expect(hinted).toHaveCount(0);
});
