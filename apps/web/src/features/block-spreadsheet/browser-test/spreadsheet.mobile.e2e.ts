import { expect, type Locator, type Page, test } from '@playwright/test';

type Point = { x: number; y: number };

const cell = (page: Page, address: string) =>
  page.locator(`[data-address="${address}"]`);
const button = (page: Page, name: string) =>
  page.getByRole('button', { name, exact: true });
const formulaBar = (page: Page) =>
  page.getByRole('textbox', { name: 'Formula bar', exact: true });
const addressBar = (page: Page) =>
  page.getByRole('textbox', { name: 'Go to cell', exact: true });

async function center(locator: Locator): Promise<Point> {
  const box = await locator.boundingBox();
  if (!box) throw new Error('Touch target is not visible.');
  return { x: box.x + box.width / 2, y: box.y + box.height / 2 };
}

/**
 * Chromium delivers trusted touch input, including native scroll/pointercancel.
 * `hold` runs with the finger still down at `to`.
 */
async function androidDrag(
  page: Page,
  from: Point,
  to: Point,
  hold?: () => Promise<void>
) {
  const session = await page.context().newCDPSession(page);
  const touch = (point: Point) => ({ ...point, id: 1, radiusX: 4, radiusY: 4 });
  try {
    await session.send('Input.dispatchTouchEvent', {
      type: 'touchStart',
      touchPoints: [touch(from)],
    });
    for (let step = 1; step <= 12; step++) {
      await session.send('Input.dispatchTouchEvent', {
        type: 'touchMove',
        touchPoints: [
          touch({
            x: from.x + ((to.x - from.x) * step) / 12,
            y: from.y + ((to.y - from.y) * step) / 12,
          }),
        ],
      });
      // Gesture cadence matters: dispatching the entire swipe in one frame
      // does not exercise the browser's scroll recognition.
      await page.waitForTimeout(16);
    }
    await hold?.();
    await session.send('Input.dispatchTouchEvent', {
      type: 'touchEnd',
      touchPoints: [],
    });
  } finally {
    await session.detach();
  }
}

/** WebKit exposes touch taps, but no trusted touch drag API. */
async function webkitPointerHandleDrag(
  page: Page,
  handle: Locator,
  to: Point,
  hold?: () => Promise<void>
) {
  const from = await center(handle);
  // A browser mouse pointer exercises handle hit-testing and pointer capture;
  // it does not prove iOS native touch scrolling or gesture arbitration.
  await page.mouse.move(from.x, from.y);
  await page.mouse.down();
  await page.mouse.move(to.x, to.y, { steps: 12 });
  await hold?.();
  await page.mouse.up();
}

async function dragHandle(
  page: Page,
  browserName: string,
  handle: Locator,
  destination: Locator
) {
  const to = await center(destination);
  if (browserName === 'chromium')
    await androidDrag(page, await center(handle), to);
  else await webkitPointerHandleDrag(page, handle, to);
}

/** A row of an open menu: a command, a choice or a setting. */
function menuItem(page: Page, name: string) {
  return page
    .getByRole('menuitem', { name, exact: true })
    .or(page.getByRole('menuitemradio', { name, exact: true }))
    .or(page.getByRole('menuitemcheckbox', { name, exact: true }));
}

async function tapMenu(page: Page, name: string, item: string) {
  await button(page, name).tap();
  await menuItem(page, item).tap();
}

/** The sheet of ribbon commands the phone's bottom bar opens. */
const commandSheet = (page: Page) =>
  page.getByTestId('spreadsheet-phone-ribbon');

/** Opens the command sheet on a ribbon tab (Format opens Home). */
async function openCommands(page: Page, tab: string) {
  await page.getByTestId('spreadsheet-phone-more').tap();
  const sheet = commandSheet(page);
  await expect(sheet).toBeVisible();
  // The sheet's tabs are pills (radios).
  const pill = sheet.getByRole('radio', { name: tab, exact: true });
  await sheet
    .getByRole('radiogroup', { name: 'Ribbon' })
    .getByText(tab, { exact: true })
    .tap();
  await expect(pill).toBeChecked();
  return sheet;
}

/** A tap above the sheet closes it; the rest of that tap goes nowhere. */
async function closeCommands(page: Page) {
  await page.touchscreen.tap(8, 8);
  await expect(commandSheet(page)).toBeHidden();
}

async function expectInsideViewport(page: Page, locator: Locator) {
  await expect(locator).toBeVisible();
  // Mobile dialogs animate up from outside the viewport. Visibility alone
  // does not wait for that entrance animation to reach its final position.
  await expect(async () => {
    const box = await locator.boundingBox();
    const viewport = page.viewportSize();
    if (!box || !viewport) throw new Error('Viewport target is missing.');
    expect(box.x).toBeGreaterThanOrEqual(-1);
    expect(box.y).toBeGreaterThanOrEqual(-1);
    expect(box.x + box.width).toBeLessThanOrEqual(viewport.width + 1);
    expect(box.y + box.height).toBeLessThanOrEqual(viewport.height + 1);
  }).toPass({ timeout: 5_000 });
}

test.beforeEach(async ({ page }) => {
  const response = await page.goto('/');
  expect(response?.ok(), 'The fixture must be served successfully.').toBe(true);
  await expect(page.locator('html')).toHaveAttribute(
    'data-touch-device',
    'true'
  );
  await expect(page.getByRole('grid', { name: 'Spreadsheet' })).toBeVisible();
  await expect(cell(page, 'B4')).toHaveText('30');
});

test('native Android swipes scroll the grid without selecting a range', async ({
  page,
  browserName,
}) => {
  test.skip(
    browserName !== 'chromium',
    'WebKit has no trusted touch-drag API.'
  );
  await cell(page, 'B2').tap();
  await expect(addressBar(page)).toHaveValue('B2');
  const before = await page.evaluate(() =>
    window.spreadsheetFixture.snapshot()
  );
  // A swipe across the command bar must not run or open its commands.
  const bar = page.getByTestId('spreadsheet-phone-toolbar');
  const barBox = await bar.boundingBox();
  if (!barBox) throw new Error('Phone command bar is missing.');
  await androidDrag(
    page,
    { x: barBox.x + barBox.width - 35, y: barBox.y + barBox.height / 2 },
    { x: barBox.x + 35, y: barBox.y + barBox.height / 2 }
  );
  expect(
    await page.evaluate(() => window.spreadsheetFixture.snapshot())
  ).toEqual(before);
  await expect(page.getByRole('menu')).toBeHidden();
  await expect(commandSheet(page)).toBeHidden();
  const grid = page.getByRole('grid', { name: 'Spreadsheet' });
  const box = await grid.boundingBox();
  if (!box) throw new Error('Grid is missing.');
  await androidDrag(
    page,
    { x: box.x + 100, y: box.y + box.height * 0.8 },
    { x: box.x + 100, y: box.y + box.height * 0.3 }
  );
  await expect
    .poll(() => grid.evaluate((el) => el.scrollTop))
    .toBeGreaterThan(100);
  await expect(addressBar(page)).toHaveValue('B2');
  await expect(page.getByRole('textbox', { name: 'Edit B2' })).toBeHidden();

  await androidDrag(
    page,
    { x: box.x + box.width - 35, y: box.y + box.height / 2 },
    { x: box.x + 65, y: box.y + box.height / 2 }
  );
  await expect
    .poll(() => grid.evaluate((el) => el.scrollLeft))
    .toBeGreaterThan(80);
  await expect(addressBar(page)).toHaveValue('B2');
});

test('touch taps select, edit, apply, and cancel cell drafts', async ({
  page,
}) => {
  await cell(page, 'B2').tap();
  await expect(cell(page, 'B2')).toHaveAttribute('aria-selected', 'true');
  await expect(page.getByRole('textbox', { name: 'Edit B2' })).toBeHidden();
  await cell(page, 'B2').tap();
  const input = page.getByRole('textbox', { name: 'Edit B2' });
  await expect(input).toBeFocused();
  await input.fill('42');
  await button(page, 'Apply edit').tap();
  await expect(cell(page, 'B2')).toHaveText('42');
  await expect(cell(page, 'B4')).toHaveText('62');

  await formulaBar(page).tap();
  await formulaBar(page).fill('99');
  await button(page, 'Cancel edit').tap();
  await expect(cell(page, 'B2')).toHaveText('42');
  await expect(formulaBar(page)).toHaveValue('42');
});

test('editing a date cell by touch opens its calendar, and a tapped day is written', async ({
  page,
}) => {
  await cell(page, 'C2').tap();
  await cell(page, 'C2').tap();
  await page.getByRole('textbox', { name: 'Edit C2' }).fill('10/16/2026');
  await button(page, 'Apply edit').tap();
  await expect(cell(page, 'C2')).toHaveText('10/16/2026');

  await cell(page, 'C2').tap();
  await cell(page, 'C2').tap();
  const picker = page.locator('[data-cell-date-picker]');
  await expect(picker).toBeVisible();
  await expectInsideViewport(page, picker);
  await picker
    .getByRole('gridcell', { name: '20', exact: true, disabled: false })
    .tap();
  await expect(cell(page, 'C2')).toHaveText('10/20/2026');
  await expect(picker).toBeHidden();
});

test('selection handles extend a range (WebKit drag uses a mouse pointer)', async ({
  page,
  browserName,
}) => {
  await cell(page, 'A2').tap();
  const handle = button(page, 'Move selection end');
  await expect(handle).toBeVisible();
  const box = await handle.boundingBox();
  expect(box?.width).toBeGreaterThanOrEqual(44);
  expect(box?.height).toBeGreaterThanOrEqual(44);
  await dragHandle(page, browserName, handle, cell(page, 'B4'));
  await expect(addressBar(page)).toHaveValue('A2:B4');
  await expect(cell(page, 'A2')).toHaveAttribute('aria-selected', 'true');
  await expect(cell(page, 'B4')).toHaveAttribute('aria-selected', 'true');
  await expect(cell(page, 'B5')).toHaveAttribute('aria-selected', 'false');
});

test('a selection handle held past the bottom edge scrolls and extends the range (WebKit drag uses a mouse pointer)', async ({
  page,
  browserName,
}) => {
  await cell(page, 'A2').tap();
  const handle = button(page, 'Move selection end');
  await expect(handle).toBeVisible();
  const grid = page.getByRole('grid', { name: 'Spreadsheet' });
  const box = await grid.boundingBox();
  if (!box) throw new Error('Grid is missing.');
  const from = await center(handle);
  // Over the footer, below the grid, in column A.
  const to = {
    x: (await center(cell(page, 'A2'))).x,
    y: box.y + box.height + 20,
  };
  const lastRow = async () =>
    Number((await addressBar(page).inputValue()).match(/^A2:A(\d+)$/)?.[1]);
  const scrollsDown = async () => {
    await expect.poll(lastRow).toBeGreaterThanOrEqual(80);
  };
  if (browserName === 'chromium')
    await androidDrag(page, from, to, scrollsDown);
  else await webkitPointerHandleDrag(page, handle, to, scrollsDown);
  const row = await lastRow();
  await expect(cell(page, `A${row}`)).toBeInViewport();
  await expect(cell(page, `A${row}`)).toHaveAttribute('aria-selected', 'true');
  expect(await grid.evaluate((element) => element.scrollTop)).toBeGreaterThan(
    1000
  );
});

test('touch formula suggestions and reference handles retain the editor (WebKit drag uses a mouse pointer)', async ({
  page,
  browserName,
}) => {
  await cell(page, 'A6').tap();
  const input = formulaBar(page);
  await input.tap();
  if (browserName === 'chromium') {
    await input.fill('=S');
    const list = page.getByRole('listbox', { name: 'Formula suggestions' });
    await expect(list).toBeVisible();
    const box = await list.boundingBox();
    if (!box) throw new Error('Formula suggestions are missing.');
    await androidDrag(
      page,
      { x: box.x + box.width / 2, y: box.y + box.height - 15 },
      { x: box.x + box.width / 2, y: box.y + 15 }
    );
    await expect
      .poll(() => list.evaluate((el) => el.scrollTop))
      .toBeGreaterThan(0);
    await expect(input).toHaveValue('=S');
    await expect(input).toBeFocused();
  }
  await input.fill('=SU');
  await expect(input).toHaveAttribute('autocapitalize', 'off');
  await expect(input).toHaveAttribute('autocorrect', 'off');
  const suggestions = page.getByRole('listbox', {
    name: 'Formula suggestions',
  });
  await expectInsideViewport(page, suggestions);
  await suggestions.getByRole('option', { name: /^SUM\s/ }).tap();
  await expect(input).toBeFocused();
  await expect(input).toHaveValue('=SUM(');
  await cell(page, 'B2').tap();
  await expect(input).toBeFocused();
  await expect(input).toHaveValue('=SUM(B2');
  await dragHandle(
    page,
    browserName,
    button(page, 'Move reference end'),
    cell(page, 'B3')
  );
  await expect(input).toBeFocused();
  await expect(input).toHaveValue('=SUM(B2:B3');
  await input.fill('=SUM(B2:B3)');
  await button(page, 'Apply edit').tap();
  await expect(cell(page, 'A6')).toHaveText('30');
});

test('touch formatting and sheet navigation preserve workbook state', async ({
  page,
}) => {
  await cell(page, 'B2').tap();
  await page.getByTestId('spreadsheet-phone-format').tap();
  const commands = commandSheet(page);
  await expect(commands).toBeVisible();
  await commands.getByRole('button', { name: 'Bold', exact: true }).tap();
  await expect(cell(page, 'B2')).toHaveCSS('font-weight', '600');
  await tapMenu(page, 'Number format', 'Currency $1,234.00');
  await expect(cell(page, 'B2')).toHaveText('$10.00');
  await closeCommands(page);
  await button(page, 'Add sheet').tap();
  await expect(
    page.getByRole('tab', { name: 'Sheet2', exact: true })
  ).toHaveAttribute('aria-selected', 'true');
  await tapMenu(page, 'Sheet actions for Sheet2', 'Rename');
  const name = page.getByRole('textbox', { name: 'Sheet name' });
  await name.fill('Forecast');
  await expectInsideViewport(page, page.getByRole('dialog'));
  await button(page, 'Save name').tap();
  await expect(
    page.getByRole('tab', { name: 'Forecast', exact: true })
  ).toHaveAttribute('aria-selected', 'true');
  await page.getByRole('tab', { name: 'Sheet1', exact: true }).tap();
  await expect(cell(page, 'B2')).toHaveText('$10.00');
  await page.getByTestId('spreadsheet-phone-format').tap();
  await commands.getByRole('button', { name: 'Find and replace' }).tap();
  await expect(commands).toBeHidden();
  const findBar = page.getByRole('search', { name: 'Find and replace' });
  await expectInsideViewport(page, findBar);
  await page.getByRole('textbox', { name: 'Find in sheet' }).fill('Design');
  await button(page, 'Next match').tap();
  await expect(findBar.getByRole('status')).toContainText('1/1');
  await button(page, 'Close find bar').tap();
  await expect(findBar).toBeHidden();
  await expect(addressBar(page)).toHaveValue('A2');
});

test('touch taps pick an @date day on screen without dropping the cell editor', async ({
  page,
}) => {
  await page.clock.setFixedTime(new Date(2026, 9, 16, 12));
  await page.goto('/?mentions');
  await expect(cell(page, 'B4')).toHaveText('30');
  await cell(page, 'A6').tap();
  await cell(page, 'A6').tap();
  const input = page.getByRole('textbox', { name: 'Edit A6' });
  await expect(input).toBeFocused();
  await input.pressSequentially('@date');
  const picker = page.locator('[data-cell-date-picker]');
  await expectInsideViewport(page, picker);
  await picker
    .getByRole('gridcell', { name: '15', exact: true, disabled: false })
    .tap();
  await expect(picker).toBeHidden();
  await expect(input).toBeFocused();
  await expect(input).toHaveText('10/15/2026 ');
  await button(page, 'Apply edit').tap();
  await expect(cell(page, 'A6')).toHaveText('10/15/2026');
  expect(
    await page.evaluate(() => window.spreadsheetFixture.snapshot()[0].cells.A6)
  ).toEqual({ value: '46310', format: 'date' });
});

test('tapping another dropdown cell moves the open list there, and other cells close it', async ({
  page,
}) => {
  for (const address of ['C4', 'C2']) {
    await cell(page, address).tap();
    const commands = await openCommands(page, 'Data');
    await commands.getByRole('button', { name: 'Dropdown…' }).tap();
    await expect(commandSheet(page)).toBeHidden();
    const dialog = page.getByRole('dialog', { name: 'Dropdown' });
    const choice = (number: number) =>
      dialog.getByRole('textbox', { name: `Choice ${number}`, exact: true });
    await choice(1).fill('Low');
    for (const [index, value] of ['Medium', 'High'].entries()) {
      await button(page, 'Add choice').tap();
      await choice(index + 2).fill(value);
    }
    await button(page, 'Save').tap();
    await expect(dialog).toBeHidden();
  }
  const list = page.getByRole('menu');
  const marker = (address: string) =>
    cell(page, address).locator('[data-dropdown-marker]');

  await marker('C4').tap();
  await expect(list).toBeVisible();
  await cell(page, 'C2').tap();
  await expect(button(page, 'Choose a value for C2')).toHaveAttribute(
    'aria-expanded',
    'true'
  );
  await list.getByRole('menuitem', { name: 'High' }).tap();
  await expect(list).toBeHidden();
  await expect(cell(page, 'C2')).toHaveText('High');

  await marker('C4').tap();
  await expect(list).toBeVisible();
  await cell(page, 'E8').tap();
  await expect(list).toBeHidden();
  await cell(page, 'C4').tap();
  await expect(cell(page, 'C4')).toHaveAttribute('aria-selected', 'true');
  await expect(list).toBeHidden();
});

test('viewer touch controls keep editing disabled while allowing selection and downloads', async ({
  page,
}) => {
  await page.evaluate(() => window.spreadsheetFixture.setReadonly(true));
  await cell(page, 'B2').tap();
  await cell(page, 'B2').tap();
  await expect(page.getByRole('textbox', { name: 'Edit B2' })).toBeHidden();
  await expect(formulaBar(page)).toHaveAttribute('readonly', '');
  for (const name of ['Add sheet', 'Import', 'Undo', 'Redo'])
    await expect(button(page, name)).toBeDisabled();
  // The command sheet still opens, with its commands disabled.
  await page.getByTestId('spreadsheet-phone-format').tap();
  const commands = commandSheet(page);
  for (const name of ['Bold', 'Paste', 'Number format', 'Clear'])
    await expect(
      commands.getByRole('button', { name, exact: true })
    ).toBeDisabled();
  await closeCommands(page);
  await button(page, 'Download').tap();
  await expect(
    page.getByRole('menuitem', {
      name: 'Download as Excel (.xlsx)',
      exact: true,
    })
  ).toBeEnabled();
  await expect(cell(page, 'B2')).toHaveText('10');
});

test('phone footer and edit actions stay reachable in landscape and a reduced keyboard viewport', async ({
  page,
}) => {
  for (const viewport of [
    { width: 360, height: 740 },
    { width: 844, height: 390 },
    // Models the smaller layout viewport, not the actual OS software keyboard.
    { width: 390, height: 430 },
  ]) {
    await page.setViewportSize(viewport);
    const files = button(page, 'Download');
    await expectInsideViewport(page, files);
    const box = await files.boundingBox();
    expect(box?.width).toBeGreaterThanOrEqual(44);
    expect(box?.height).toBeGreaterThanOrEqual(44);
    if (!box) throw new Error('Footer button is missing.');
    expect(viewport.width - box.x - box.width).toBeLessThanOrEqual(16);
    // On a phone the command bar sits under the footer.
    const bar = page.getByTestId('spreadsheet-phone-toolbar');
    let bottom = viewport.height;
    if (await bar.isVisible()) {
      await expectInsideViewport(page, bar);
      const barBox = await bar.boundingBox();
      if (!barBox) throw new Error('Phone command bar is missing.');
      bottom = barBox.y;
    }
    expect(bottom - box.y - box.height).toBeLessThanOrEqual(12);
    await expectInsideViewport(page, button(page, 'Add sheet'));
    await files.tap();
    await expectInsideViewport(page, page.getByRole('menu'));
    await page.keyboard.press('Escape');
    await formulaBar(page).tap();
    await formulaBar(page).fill('=SU');
    await expectInsideViewport(page, button(page, 'Apply edit'));
    await expectInsideViewport(page, button(page, 'Cancel edit'));
    await expectInsideViewport(
      page,
      page.getByRole('listbox', { name: 'Formula suggestions' })
    );
    await button(page, 'Cancel edit').tap();
  }
});
