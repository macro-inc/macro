import { expect, type Locator, type Page, test } from '@playwright/test';

async function openField(page: Page) {
  const errors: string[] = [];
  page.on('pageerror', (error) => errors.push(error.message));
  await page.goto('/?operator-searchbar', { waitUntil: 'networkidle' });
  if (errors.length) throw new Error(errors.join('\n'));
  const field = page.getByRole('textbox', {
    name: 'Operator search',
    exact: true,
  });
  await field.click();
  await page.keyboard.type('type:');
  return field;
}

/** On screen: inside the viewport, and the topmost element at its center. */
async function expectOnScreen(page: Page, row: Locator) {
  await expect(row).toBeVisible();
  const box = await row.boundingBox();
  const viewport = page.viewportSize();
  if (!box || !viewport) throw new Error('row has no box');
  expect(box.x).toBeGreaterThanOrEqual(0);
  expect(box.y).toBeGreaterThanOrEqual(0);
  expect(box.x + box.width).toBeLessThanOrEqual(viewport.width);
  expect(box.y + box.height).toBeLessThanOrEqual(viewport.height);
  const hit = await page.evaluate(
    ([x, y]) =>
      document.elementFromPoint(x, y)?.closest('[role="option"]')?.textContent,
    [box.x + box.width / 2, box.y + box.height / 2]
  );
  expect(hit).toContain(await row.textContent());
}

test('shows the operator rows outside a header that clips them, and a click picks one', async ({
  page,
}) => {
  await openField(page);
  const row = page.getByRole('option', { name: 'type:task' });
  await expectOnScreen(page, row);

  await row.click();
  await expect(page.getByTestId('operator-query')).toHaveText('type:task');
  await expect(page.getByTestId('opened-results')).toHaveText('0');
});

test('lists the rows above the results, and a click on a result opens it', async ({
  page,
}) => {
  await openField(page);
  const rows = page.getByRole('listbox');
  await expect(rows).toBeVisible();
  const result = page.getByRole('button', { name: 'First result' });
  const rowsBox = await rows.boundingBox();
  const resultBox = await result.boundingBox();
  if (!rowsBox || !resultBox) throw new Error('no box');
  expect(resultBox.y).toBeGreaterThanOrEqual(rowsBox.y + rowsBox.height);

  await result.click();
  await expect(page.getByTestId('opened-names')).toHaveText('First result');
  await expect(rows).toBeHidden();
  await expect(page.getByTestId('operator-query')).toHaveText('type:');
});

test('a press on a result keeps the rows until its click is over', async ({
  page,
}) => {
  await openField(page);
  const rows = page.getByRole('listbox');
  const result = page.getByRole('button', { name: 'First result' });
  const box = await result.boundingBox();
  if (!box) throw new Error('no box');

  await page.mouse.move(box.x + box.width / 2, box.y + box.height / 2);
  await page.mouse.down();
  await expect(result).toBeFocused();
  await expect(rows).toBeVisible();
  await page.mouse.up();
  await expect(page.getByTestId('opened-names')).toHaveText('First result');
  await expect(rows).toBeHidden();
});

test('a right-button press whose release never comes leaves the rows free to close', async ({
  page,
}) => {
  const field = await openField(page);
  const rows = page.getByRole('listbox');
  const box = await field.boundingBox();
  if (!box) throw new Error('no box');
  // A native context menu swallows the release, as it does on macOS and Linux.
  await page.mouse.move(box.x + box.width / 2, box.y + box.height / 2);
  await page.mouse.down({ button: 'right' });
  await field.evaluate((element) => (element as HTMLElement).blur());
  await expect(rows).toBeHidden();
});

test.describe('on a touchscreen computer', () => {
  test.use({ hasTouch: true });

  test('a tap on a result opens it while the rows show', async ({ page }) => {
    await openField(page);
    await expect(page.getByRole('listbox')).toBeVisible();
    await page.getByRole('button', { name: 'First result' }).tap();
    await expect(page.getByTestId('opened-names')).toHaveText('First result');
    await expect(page.getByRole('listbox')).toBeHidden();
  });
});

test('ArrowDown moves through rows that are on screen, and Enter picks one', async ({
  page,
}) => {
  await openField(page);
  await page.keyboard.press('ArrowDown');
  const active = page.getByRole('option', { selected: true });
  await expect(active).toHaveText('type:task');
  await expectOnScreen(page, active);

  await page.keyboard.press('Enter');
  await expect(page.getByTestId('operator-query')).toHaveText('type:task');
  await expect(page.getByTestId('opened-results')).toHaveText('0');
});

/** How many characters of the field come before its cursor, or -1. */
function cursorOffset(field: Locator) {
  return field.evaluate((root) => {
    const selection = window.getSelection();
    const node = selection?.focusNode;
    if (!selection || !node || !root.contains(node)) return -1;
    const before = document.createRange();
    before.setStart(root, 0);
    before.setEnd(node, selection.focusOffset);
    return before.toString().length;
  });
}

test('the arrows move the highlighted row and leave the cursor where it was', async ({
  page,
}) => {
  const field = await openField(page);
  await page.keyboard.press('ArrowLeft');
  await expect.poll(() => cursorOffset(field)).toBe(4);

  await page.keyboard.press('ArrowDown');
  const active = page.getByRole('option', { selected: true });
  await expect(active).toHaveText('type:task');
  expect(await cursorOffset(field)).toBe(4);

  await page.keyboard.press('ArrowDown');
  await page.keyboard.press('ArrowUp');
  await expect(active).toHaveText('type:task');
  expect(await cursorOffset(field)).toBe(4);
});

test('ArrowUp with no row highlighted highlights the last row and leaves the cursor', async ({
  page,
}) => {
  const field = await openField(page);
  const rows = page.getByRole('option');
  await expect(rows.first()).toBeVisible();
  const last = await rows.last().textContent();
  await expect.poll(() => cursorOffset(field)).toBe(5);

  await page.keyboard.press('ArrowUp');
  await expect(page.getByRole('option', { selected: true })).toHaveText(
    last ?? ''
  );
  expect(await cursorOffset(field)).toBe(5);

  // As reported: rows closed with Escape, opened again by an edit.
  await page.keyboard.press('Escape');
  await expect(rows).toHaveCount(0);
  await page.keyboard.type('x');
  await page.keyboard.press('Backspace');
  await expect(rows.first()).toBeVisible();
  await expect(page.getByRole('option', { selected: true })).toHaveCount(0);

  await page.keyboard.press('ArrowUp');
  await expect(page.getByRole('option', { selected: true })).toHaveText(
    last ?? ''
  );
  expect(await cursorOffset(field)).toBe(5);
});

test('in a short split the rows scroll to keep the highlighted one in view', async ({
  page,
}) => {
  await page.goto('/?operator-searchbar&short', { waitUntil: 'networkidle' });
  const field = page.getByRole('textbox', {
    name: 'Operator search',
    exact: true,
  });
  await field.click();
  await page.keyboard.type('type:');
  const rows = page.getByRole('option');
  await expect(rows).toHaveCount(8);
  const highlighted = page.getByRole('option', { selected: true });
  const split = page.getByTestId('operator-split');

  for (let press = 0; press < 8; press++) {
    await page.keyboard.press('ArrowUp');
    await expect.poll(() => shownWhole(highlighted)).toBe(true);
  }
  await expect(highlighted).toHaveText('type:task');
  for (let press = 0; press < 7; press++) {
    await page.keyboard.press('ArrowDown');
    await expect.poll(() => shownWhole(highlighted)).toBe(true);
  }
  // Only the rows scroll: the split, and the field at its top, stay put.
  expect(await split.evaluate((box) => box.scrollTop)).toBe(0);
  await expect.poll(() => shownWhole(field)).toBe(true);

  // The split gets shorter with the rows open, with no window resize.
  await split.evaluate(
    (box) =>
      new Promise((done) => {
        box.style.height = '160px';
        requestAnimationFrame(() => requestAnimationFrame(done));
      })
  );
  for (let press = 0; press < 7; press++) {
    await page.keyboard.press('ArrowUp');
    await expect.poll(() => shownWhole(highlighted)).toBe(true);
  }
  expect(await split.evaluate((box) => box.scrollTop)).toBe(0);
  await expect.poll(() => shownWhole(field)).toBe(true);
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

test('a word typed right after a picked value starts a new term', async ({
  page,
}) => {
  await openField(page);
  await page.getByRole('option', { name: 'type:task' }).click();
  await page.keyboard.type('budget');
  await expect(page.getByTestId('operator-query')).toHaveText(
    'type:task budget'
  );

  await page.keyboard.type(' status:in');
  await page.keyboard.press('ArrowDown');
  await page.keyboard.press('Enter');
  await page.keyboard.type('plan');
  await expect(page.getByTestId('operator-query')).toHaveText(
    'type:task budget status:in_progress plan'
  );
});

test('a picked operator name takes its value with no space between', async ({
  page,
}) => {
  const errors: string[] = [];
  page.on('pageerror', (error) => errors.push(error.message));
  await page.goto('/?operator-searchbar', { waitUntil: 'networkidle' });
  if (errors.length) throw new Error(errors.join('\n'));
  await page.getByRole('textbox', { name: 'Operator search' }).click();
  await page.keyboard.type('stat');
  await page.getByRole('option', { name: /^status:/ }).click();
  await page.keyboard.type('in');
  await expect(page.getByTestId('operator-query')).toHaveText('status:in');
});

test('a plain word offers the filter it stands for, on screen', async ({
  page,
}) => {
  const errors: string[] = [];
  page.on('pageerror', (error) => errors.push(error.message));
  await page.goto('/?operator-searchbar');
  if (errors.length) throw new Error(errors.join('\n'));
  const field = page.getByRole('textbox', { name: 'Operator search' });
  await field.click();
  await page.keyboard.type('budget tasks');
  const row = page.getByRole('option', { name: /Only tasks/ });
  await expectOnScreen(page, row);
  await row.click();
  await expect(page.getByTestId('operator-query')).toHaveText(
    'budget type:task'
  );
  await expect(page.getByTestId('opened-results')).toHaveText('0');
  await page.keyboard.type('q3');
  await expect(page.getByTestId('operator-query')).toHaveText(
    'budget type:task q3'
  );
});

test('keeps the rows clickable inside the Cmd+K dialog', async ({ page }) => {
  const errors: string[] = [];
  page.on('pageerror', (error) => errors.push(error.message));
  await page.goto('/?command-menu&eligible', { waitUntil: 'networkidle' });
  if (errors.length) throw new Error(errors.join('\n'));
  await page
    .getByRole('button', { name: 'Open Command K', exact: true })
    .click();
  await page
    .getByPlaceholder('Search...', { exact: true })
    .fill('search all recent messages from julia');
  const dialog = page.getByRole('dialog');
  const query = dialog.getByRole('textbox', {
    name: 'Search for',
    exact: true,
  });
  // The draft's filters are written into the field as operators.
  await expect(query).toHaveText('type:channel from:julia@macro.com');
  await query.click();
  await page.keyboard.press('End');
  await page.keyboard.type(' type:');
  const row = page.getByRole('option', { name: 'type:task' });
  await expectOnScreen(page, row);

  await row.click();
  await expect(dialog).toBeVisible();
  await expect(query).toHaveText('type:channel from:julia@macro.com type:task');
  // Search for is the same field: the next word starts a new term.
  await page.keyboard.type('budget');
  await expect(query).toHaveText(
    'type:channel from:julia@macro.com type:task budget'
  );
});
