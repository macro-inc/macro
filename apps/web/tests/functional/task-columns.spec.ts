import { expect, type Locator, type Page, test } from '@playwright/test';
import type { PropertyCatalogDefinitionsWithOptionsQuery } from '../../src/lib/service-clients/service-storage/graphql/generated/graphql';
import { CUSTOM_PROPERTIES, STAGE_DESIGN } from './task-tree/data';
import { routeFixtureFlags } from './task-tree/flags';

const fixture = '/tests/functional/task-tree/index.html';
/** A signed-in person with the columns flag and no stored column layout. */
const COLUMNS_FLAG = '?columns=0';
const TREE_FLAG_OFF = { 'enable-task-tree': false };

// The fixture's five tasks, in the order each layout shows them.
const LIST_ROWS = ['grandchild', 'child-two', 'parent', 'orphan', 'child-one'];
const TREE_ROWS = ['parent', 'child-two', 'child-one', 'grandchild', 'orphan'];

const BUILTIN_COLUMNS = [
  'Due date',
  'Project',
  'Assignees',
  'Tags',
  'Updated',
  'Created by',
];
/** The columns menu's built-in rows: Parent task is off until chosen. */
const BUILTIN_ROWS = [
  ...BUILTIN_COLUMNS.slice(0, 4).map((name) => `${name} on`),
  'Parent task off',
  ...BUILTIN_COLUMNS.slice(4).map((name) => `${name} on`),
];

const [STAGE] = CUSTOM_PROPERTIES;
const STAGE_COLUMN = `property:${STAGE.id}`;

/** The service's property definitions: the fixture's three custom selects. */
const definitions: PropertyCatalogDefinitionsWithOptionsQuery = {
  user: {
    id: 'viewer',
    propertyDefinitions: CUSTOM_PROPERTIES.map(({ id, name }) => ({
      __typename: 'GraphqlPropertyDefinition',
      id,
      displayName: name,
      dataType: 'SELECT_STRING',
      isMultiSelect: false,
      specificEntityType: null,
      isSystem: false,
      isMetadata: false,
      createdAt: '2026-01-01T00:00:00Z',
      updatedAt: '2026-01-01T00:00:00Z',
      owner: { scope: 'USER', principalId: 'viewer' },
      options:
        id === STAGE.id
          ? [
              {
                __typename: 'GraphqlPropertyOption',
                id: STAGE_DESIGN.id,
                propertyDefinitionId: id,
                displayOrder: 0,
                color: null,
                group: null,
                owner: null,
                sourceOptionId: null,
                archived: false,
                createdAt: '2026-01-01T00:00:00Z',
                updatedAt: '2026-01-01T00:00:00Z',
                value: {
                  __typename: 'GraphqlStringPropertyOptionValue',
                  stringValue: STAGE_DESIGN.label,
                },
              },
            ]
          : [],
    })),
  },
};

/**
 * Opens the fixture with `flags` on top of the ones `search` stands for and
 * waits for `rows`; the result counts the reads of the task property
 * definitions.
 */
async function openFixture(
  page: Page,
  search = '',
  {
    rows = LIST_ROWS,
    flags = {},
  }: { rows?: string[]; flags?: Record<string, boolean> } = {}
) {
  const reads = { definitions: 0 };
  await page.routeWebSocket('**', (socket) => socket.close());
  await page.route('https://**', (route) => route.abort());
  await page.route('**/__macro_dev/**', (route) => route.abort());
  await page.route('**/graphql', async (route) => {
    const { operationName, variables } = route.request().postDataJSON() ?? {};
    const listsDefinitions =
      operationName === 'PropertyCatalogDefinitionsWithOptions';
    // Other parts of the app list the definitions of every entity type.
    if (listsDefinitions && variables?.forEntityType === 'TASK') {
      reads.definitions += 1;
    }
    await route.fulfill({
      json: listsDefinitions ? { data: definitions } : {},
    });
  });
  await routeFixtureFlags(page, search, flags);
  await page.goto(`${fixture}${search}`);
  await expect.poll(() => taskRows(page)).toEqual(rows);
  return reads;
}

/** The task of each row, top to bottom. */
const taskRows = (page: Page) =>
  page
    .locator('[role="row"][id*="-row:"]')
    .evaluateAll((rows) => rows.map((row) => row.id.split('-row:')[1]));
const columnHeaders = (page: Page) =>
  page.getByRole('columnheader').allTextContents();
const headerButton = (page: Page, name: string) =>
  page.getByRole('button', { name, exact: true });
const displayMenu = (page: Page) =>
  page.getByRole('dialog', { name: 'Display options' });

async function openDisplayMenu(page: Page, press: 'click' | 'tap' = 'click') {
  await headerButton(page, 'Display')[press]();
  await expect(displayMenu(page)).toBeVisible();
  return displayMenu(page);
}

// A layout tab and a switch are hidden inputs under their labels, so a person
// presses the label.
const layoutTab = (page: Page, name: string) =>
  displayMenu(page)
    .getByRole('radiogroup', { name: 'Layout' })
    .getByText(name, { exact: true });
const subtasksSwitch = (page: Page) =>
  displayMenu(page).getByRole('switch', { name: 'Show subtasks' });
const subtasksLabel = (page: Page) =>
  displayMenu(page).getByText('Show subtasks', { exact: true });
/** How far down the page a control starts. */
const topOf = async (control: Locator) =>
  (await control.boundingBox())?.y ?? Number.NaN;
/** The Display menu's button that opens the columns menu. */
const columnsButton = (page: Page) =>
  displayMenu(page).getByRole('button', { name: 'Display', exact: true });
const columnsMenu = (page: Page) => page.getByRole('menu');
async function openColumnsMenu(page: Page) {
  await columnsButton(page).click();
  await expect(columnsMenu(page)).toBeVisible();
}
const columnRow = (page: Page, name: string) =>
  columnsMenu(page).getByRole('menuitemcheckbox', { name, exact: true });
/** The touch Display sheet's columns, drawn as pills. */
const sheetColumns = (page: Page) =>
  displayMenu(page).getByRole('group', { name: 'Columns' });

/** Chooses one option of the menu's Grouping or Sort select. */
async function choose(page: Page, select: RegExp, option: string) {
  await displayMenu(page).getByRole('button', { name: select }).click();
  await page.getByRole('option', { name: option, exact: true }).click();
  await expect(
    displayMenu(page).getByRole('button', { name: select })
  ).toContainText(option);
}

/** Each row of the columns menu, in order: its name, and `on` or `off`. */
const columnRows = (page: Page) =>
  columnsMenu(page)
    .getByRole('menuitemcheckbox')
    .evaluateAll((rows) =>
      rows.map((row) => {
        const name = row.textContent?.trim();
        const shown = row.getAttribute('aria-checked') === 'true';
        return `${name} ${shown ? 'on' : 'off'}`;
      })
    );

test('the Display button replaces the layout, Sort and Group buttons, and its menu sets all three', async ({
  page,
}) => {
  await openFixture(page, COLUMNS_FLAG);
  await expect(headerButton(page, 'Filter tasks')).toBeVisible();
  for (const name of ['List', 'Board', 'Tree', 'Sort tasks', 'Group by']) {
    await expect(headerButton(page, name)).toHaveCount(0);
  }

  const menu = await openDisplayMenu(page);
  await choose(page, /Grouping/, 'Priority');
  await choose(page, /Sort/, 'Created');

  // A board has no subtasks to nest and no columns to choose.
  await expect(subtasksSwitch(page)).toBeVisible();
  await expect(columnsButton(page)).toBeVisible();
  await layoutTab(page, 'Board').click();
  await expect(subtasksSwitch(page)).toHaveCount(0);
  await expect(columnsButton(page)).toHaveCount(0);

  // The menu shows the view's own settings: they are there when it reopens.
  await page.keyboard.press('Escape');
  await expect(menu).toHaveCount(0);
  await openDisplayMenu(page);
  await expect(menu.getByRole('radio', { name: 'Board' })).toBeChecked();
  await expect(menu.getByRole('button', { name: /Grouping/ })).toContainText(
    'Priority'
  );
  await expect(menu.getByRole('button', { name: /Sort/ })).toContainText(
    'Created'
  );

  await layoutTab(page, 'List').click();
  await expect.poll(() => taskRows(page)).toEqual(LIST_ROWS);
  await expect(columnsButton(page)).toBeVisible();
});

test('Show subtasks, below Sort, draws the list as the tree, and the layout has no Tree tab', async ({
  page,
}) => {
  await openFixture(page, COLUMNS_FLAG);
  const menu = await openDisplayMenu(page);
  // List and Board: the fixture has no Gantt flag.
  await expect(menu.getByRole('radio')).toHaveCount(2);
  await expect(menu.getByRole('radio', { name: 'Tree' })).toHaveCount(0);
  await expect(subtasksSwitch(page)).not.toBeChecked();
  // Below Sort, above the columns.
  const sortTop = await topOf(menu.getByRole('button', { name: /Sort/ }));
  const subtasksTop = await topOf(subtasksLabel(page));
  expect(subtasksTop).toBeGreaterThan(sortTop);
  expect(await topOf(columnsButton(page))).toBeGreaterThan(subtasksTop);

  // From the keyboard: the switch keeps the focus through each press.
  await subtasksSwitch(page).focus();
  await page.keyboard.press('Space');
  await expect.poll(() => taskRows(page)).toEqual(TREE_ROWS);
  await expect(subtasksSwitch(page)).toBeChecked();
  await expect(subtasksSwitch(page)).toBeFocused();
  // The tree is the list with subtasks: List stays the chosen layout, and
  // the columns stay.
  await expect(menu.getByRole('radio', { name: 'List' })).toBeChecked();
  await expect(columnsButton(page)).toBeVisible();

  await page.keyboard.press('Space');
  await expect.poll(() => taskRows(page)).toEqual(LIST_ROWS);
  await expect(subtasksSwitch(page)).not.toBeChecked();
  await expect(subtasksSwitch(page)).toBeFocused();

  // A board has no subtasks to nest: the switch goes, and comes back in List.
  await subtasksLabel(page).click();
  await expect.poll(() => taskRows(page)).toEqual(TREE_ROWS);
  await layoutTab(page, 'Board').click();
  await expect(subtasksSwitch(page)).toHaveCount(0);
  await layoutTab(page, 'List').click();
  await expect.poll(() => taskRows(page)).toEqual(LIST_ROWS);
  await expect(subtasksSwitch(page)).not.toBeChecked();
});

test('a view stored as Tree opens with Show subtasks on and List chosen', async ({
  page,
}) => {
  await openFixture(page, `${COLUMNS_FLAG}&layout=tree`, { rows: TREE_ROWS });
  const menu = await openDisplayMenu(page);
  await expect(subtasksSwitch(page)).toBeChecked();
  await expect(menu.getByRole('radio', { name: 'List' })).toBeChecked();

  await subtasksLabel(page).click();
  await expect.poll(() => taskRows(page)).toEqual(LIST_ROWS);
  await expect(subtasksSwitch(page)).not.toBeChecked();
});

test('without the Tree flag the menu has no Show subtasks switch, also for a view stored as Tree', async ({
  page,
}) => {
  await openFixture(page, COLUMNS_FLAG, { flags: TREE_FLAG_OFF });
  let menu = await openDisplayMenu(page);
  await expect(columnsButton(page)).toBeVisible();
  await expect(subtasksSwitch(page)).toHaveCount(0);

  // A stored Tree draws the flat list, with List chosen and no switch.
  await openFixture(page, `${COLUMNS_FLAG}&layout=tree`, {
    flags: TREE_FLAG_OFF,
  });
  menu = await openDisplayMenu(page);
  await expect(menu.getByRole('radio', { name: 'List' })).toBeChecked();
  await expect(columnsButton(page)).toBeVisible();
  await expect(subtasksSwitch(page)).toHaveCount(0);
});

test('the column list loads when the menu first opens, and the device keeps the chosen columns', async ({
  page,
}) => {
  const reads = await openFixture(page, COLUMNS_FLAG);
  const todaysHeaders = await columnHeaders(page);
  // The list drew without the property definitions.
  expect(reads.definitions).toBe(0);

  await openDisplayMenu(page);
  await openColumnsMenu(page);
  const reset = columnsMenu(page).getByRole('menuitem', {
    name: 'Reset to default',
  });
  // The built-in columns in the list's order, then the custom ones by name.
  await expect
    .poll(() => columnRows(page))
    .toEqual([...BUILTIN_ROWS, 'Estimate off', 'Stage off', 'Team off']);
  expect(reads.definitions).toBe(1);
  await expect(reset).toBeDisabled();

  // The menu stays open through each toggle.
  await columnRow(page, 'Due date').click();
  await expect(columnRow(page, 'Due date')).toHaveAttribute(
    'aria-checked',
    'false'
  );
  await expect(reset).toBeEnabled();
  await columnRow(page, 'Due date').click();
  await columnRow(page, 'Stage').click();
  // Each row keeps its place; only its state changes.
  const chosen = [...BUILTIN_ROWS, 'Estimate off', 'Stage on', 'Team off'];
  await expect.poll(() => columnRows(page)).toEqual(chosen);
  // The open menu hides the page from the accessibility tree.
  await page.keyboard.press('Escape');
  await expect(columnsMenu(page)).toHaveCount(0);
  // A column shown again goes last in the list. The select column has no
  // text, and Created by, now a column of its default width, shows its label.
  const chosenHeaders = [
    '',
    'Task',
    'Project',
    'Assignees',
    'Tags',
    'Updated',
    'Created by',
    'Due date',
    'Stage',
  ];
  await expect.poll(() => columnHeaders(page)).toEqual(chosenHeaders);

  await page.reload();
  await expect.poll(() => taskRows(page)).toEqual(LIST_ROWS);
  expect(await columnHeaders(page)).toEqual(chosenHeaders);
  await openDisplayMenu(page);
  await openColumnsMenu(page);
  await expect.poll(() => columnRows(page)).toEqual(chosen);

  await reset.click();
  await expect
    .poll(() => columnRows(page))
    .toEqual([...BUILTIN_ROWS, 'Estimate off', 'Stage off', 'Team off']);
  await expect(reset).toBeDisabled();
  await page.keyboard.press('Escape');
  await expect(columnsMenu(page)).toHaveCount(0);
  expect(await columnHeaders(page)).toEqual(todaysHeaders);
  expect(await taskRows(page)).toEqual(LIST_ROWS);
});

test('the Sort shortcut opens the Display menu', async ({ page }) => {
  await openFixture(page, COLUMNS_FLAG);
  await page.getByRole('grid', { name: 'Tasks' }).focus();
  await page.keyboard.press('s');
  await expect(displayMenu(page)).toBeVisible();
});

test('without the flag the header keeps its Filter, layout, Sort and Group buttons', async ({
  page,
}) => {
  await openFixture(page);
  for (const name of [
    'Filter tasks',
    'List',
    'Board',
    'Tree',
    'Sort tasks',
    'Group by',
  ]) {
    await expect(headerButton(page, name)).toBeVisible();
  }
  await expect(headerButton(page, 'Display')).toHaveCount(0);
});

/** The header cells' columns, left to right. */
const headerColumns = (page: Page) =>
  page
    .getByRole('columnheader')
    .evaluateAll((cells) => cells.map((cell) => cell.dataset.column));
const header = (page: Page, name: string) =>
  page.getByRole('columnheader', { name, exact: true });
const cellOf = (page: Page, taskId: string, column: string) =>
  page.locator(`[id$="-row:${taskId}"] [data-column="${column}"]`);
const widthOf = async (locator: Locator) =>
  Math.round((await locator.boundingBox())?.width ?? Number.NaN);
const menuItem = (page: Page, name: string) =>
  page.getByRole('menu').getByRole('menuitem', { name, exact: true });

test('a custom property shows as a column with its value, and dragging its header edge resizes it', async ({
  page,
}) => {
  // Room for a drag past the last column's edge, which ends the list.
  await page.setViewportSize({ width: 1440, height: 720 });
  await openFixture(page, COLUMNS_FLAG);
  await openDisplayMenu(page);
  await openColumnsMenu(page);
  await columnRow(page, 'Stage').click();
  // The first Escape closes the columns menu, the second the Display menu.
  await page.keyboard.press('Escape');
  await page.keyboard.press('Escape');

  await expect(header(page, 'Stage')).toBeVisible();
  await expect(cellOf(page, 'parent', STAGE_COLUMN)).toContainText(
    STAGE_DESIGN.label
  );

  const stage = cellOf(page, 'parent', STAGE_COLUMN);
  const before = await widthOf(stage);
  const handle = await page
    .getByRole('separator', { name: 'Resize Stage' })
    .boundingBox();
  if (!handle) throw new Error('The Stage header has no resize handle');
  const y = handle.y + handle.height / 2;
  // The handle is on the side of the column that moves: a drag away from
  // the column's middle widens it.
  const middle = await stage.boundingBox();
  const outward = middle && handle.x < middle.x + middle.width / 2 ? -40 : 40;
  await page.mouse.move(handle.x + handle.width / 2, y);
  await page.mouse.down();
  await page.mouse.move(handle.x + handle.width / 2 + outward, y, {
    steps: 8,
  });
  await page.mouse.up();

  await expect.poll(() => widthOf(stage)).toBe(before + 40);
});

test('dragging the Assignees header before the first column moves it there', async ({
  page,
}) => {
  await openFixture(page, COLUMNS_FLAG);
  const assignees = await header(page, 'Assignees').boundingBox();
  const dueDate = await header(page, 'Due date').boundingBox();
  if (!assignees || !dueDate) throw new Error('A column header is missing');
  const middle = dueDate.y + dueDate.height / 2;

  await page.mouse.move(assignees.x + assignees.width / 2, middle);
  await page.mouse.down();
  await page.mouse.move(dueDate.x + 10, middle, { steps: 8 });
  await page.mouse.up();

  await expect
    .poll(() => headerColumns(page))
    .toEqual([
      'indicator',
      'content',
      'assignees',
      'dueDate',
      'initiative',
      'tags',
      'timestamp',
      'createdBy',
    ]);
  expect(await taskRows(page)).toEqual(LIST_ROWS);
});

test.describe('in a pane too narrow for 8 columns', () => {
  test.use({ viewport: { width: 900, height: 700 } });

  test('the list scrolls sideways and the title stays', async ({ page }) => {
    await openFixture(page, '?columns=8&tasks=5', {
      rows: ['task-1', 'task-2', 'task-3', 'task-4', 'task-5'],
    });
    const title = page
      .locator('[id$="-row:task-3"]')
      .getByText('task-3', { exact: true });
    const scroller = page.locator('[data-list-viewport]');
    const titleLeft = (await title.boundingBox())?.x ?? Number.NaN;
    const stageLeft = (await header(page, 'Stage').boundingBox())?.x ?? 0;

    await scroller.evaluate((element) => {
      element.scrollLeft = 300;
    });

    await expect
      .poll(async () => (await header(page, 'Stage').boundingBox())?.x)
      .toBeCloseTo(stageLeft - 300, 0);
    // The pinned title stays exactly where it was.
    expect((await title.boundingBox())?.x).toBeCloseTo(titleLeft, 0);
    await expect(title).toBeInViewport({ ratio: 1 });
    await expect(header(page, 'Task')).toBeInViewport({ ratio: 1 });
  });
});

test("a column header's right-click menu sorts, hides, moves and adds columns, and a right-click sorts nothing", async ({
  page,
}) => {
  await openFixture(page, COLUMNS_FLAG);
  const sortRadio = (name: string) =>
    page.getByRole('menu').getByRole('menuitemradio', { name });

  // The title's menu: Sort, no Hide, no move. The right-click sorted nothing.
  await header(page, 'Task').click({ button: 'right' });
  await expect(sortRadio('Sort ascending')).toBeVisible();
  expect(await taskRows(page)).toEqual(LIST_ROWS);
  await expect(menuItem(page, 'Hide column')).toHaveCount(0);
  await expect(menuItem(page, 'Move left')).toBeDisabled();
  await expect(menuItem(page, 'Move right')).toBeDisabled();
  await page.keyboard.press('Escape');

  // Due date sorts. Its first move left is past the title: disabled.
  await header(page, 'Due date').click({ button: 'right' });
  await expect(menuItem(page, 'Move left')).toBeDisabled();
  await sortRadio('Sort descending').click();
  await header(page, 'Due date').click({ button: 'right' });
  await expect(sortRadio('Sort descending')).toHaveAttribute(
    'aria-checked',
    'true'
  );
  await menuItem(page, 'Hide column').click();
  await expect(header(page, 'Due date')).toHaveCount(0);

  // Project has no sort. Move right, then add Stage after it.
  await header(page, 'Project').click({ button: 'right' });
  await expect(sortRadio('Sort ascending')).toHaveCount(0);
  await menuItem(page, 'Move right').click();
  await header(page, 'Project').click({ button: 'right' });
  await menuItem(page, 'Add column').hover();
  // A pointer that jumps off Add column closes its submenu: glide over.
  const stage = await page
    .getByRole('menuitem', { name: 'Stage', exact: true })
    .boundingBox();
  if (!stage) throw new Error('Add column lists no Stage');
  await page.mouse.move(stage.x + 20, stage.y + stage.height / 2, {
    steps: 6,
  });
  await page.mouse.down();
  await page.mouse.up();
  await expect
    .poll(() => headerColumns(page))
    .toEqual([
      'indicator',
      'content',
      'assignees',
      'initiative',
      STAGE_COLUMN,
      'tags',
      'timestamp',
      'createdBy',
    ]);
  await expect(cellOf(page, 'parent', STAGE_COLUMN)).toContainText(
    STAGE_DESIGN.label
  );

  // From the keyboard: Shift+F10 on a focused header, and the focus comes
  // back to it.
  const updated = header(page, 'Updated').getByRole('button', {
    name: 'Updated',
    exact: true,
  });
  await updated.focus();
  await page.keyboard.press('Shift+F10');
  await menuItem(page, 'Move left').click();
  await expect
    .poll(() => headerColumns(page))
    .toEqual([
      'indicator',
      'content',
      'assignees',
      'initiative',
      STAGE_COLUMN,
      'timestamp',
      'tags',
      'createdBy',
    ]);
  await expect(updated).toBeFocused();
});

const filterDrawer = (page: Page) =>
  page.getByRole('dialog', { name: 'Task list controls' });

async function openFilterDrawer(page: Page) {
  await headerButton(page, 'Open task filters').tap();
  await expect(filterDrawer(page)).toBeVisible();
  return filterDrawer(page);
}

test.describe('on a tablet', () => {
  test.use({
    viewport: { width: 820, height: 1180 },
    hasTouch: true,
    isMobile: true,
  });

  test('Sort and Group move from the filter drawer to the Display sheet, which lists the columns', async ({
    page,
  }) => {
    await openFixture(page, COLUMNS_FLAG);
    const drawer = await openFilterDrawer(page);
    await expect(drawer.getByText('Filters')).toBeVisible();
    await expect(drawer.getByRole('radiogroup')).toHaveCount(0);
    // A tap above the sheet closes it.
    await page.touchscreen.tap(410, 40);
    await expect(drawer).toHaveCount(0);

    const sheet = await openDisplayMenu(page, 'tap');
    await sheet
      .getByRole('radiogroup', { name: 'Group by' })
      .getByRole('radio', { name: 'Priority' })
      .tap();
    await expect(
      sheet
        .getByRole('radiogroup', { name: 'Group by' })
        .getByRole('radio', { name: 'Priority' })
    ).toBeChecked();
    await sheet
      .getByRole('radiogroup', { name: 'Sort' })
      .getByRole('radio', { name: 'Created' })
      .tap();
    await expect(
      sheet
        .getByRole('radiogroup', { name: 'Sort' })
        .getByRole('radio', { name: 'Created' })
    ).toBeChecked();
    const dueDate = sheetColumns(page).getByRole('button', {
      name: 'Due date',
      exact: true,
    });
    await dueDate.tap();
    await expect(dueDate).toHaveAttribute('aria-pressed', 'false');
    // A touch device draws the flat list, so the sheet has no Show subtasks.
    await expect(subtasksSwitch(page)).toHaveCount(0);
  });

  test('without the flag the filter drawer keeps Sort and Group', async ({
    page,
  }) => {
    await openFixture(page);
    await expect(headerButton(page, 'Display')).toHaveCount(0);
    const drawer = await openFilterDrawer(page);
    await expect(
      drawer.getByRole('radiogroup', { name: 'Sort' })
    ).toBeVisible();
    await expect(
      drawer.getByRole('radiogroup', { name: 'Group' })
    ).toBeVisible();
  });
});

test.describe('on a phone', () => {
  test.use({
    viewport: { width: 390, height: 844 },
    hasTouch: true,
    isMobile: true,
  });

  test('the Display sheet has Group by and Sort, and no columns', async ({
    page,
  }) => {
    const reads = await openFixture(page, COLUMNS_FLAG);
    const sheet = await openDisplayMenu(page, 'tap');
    await expect(
      sheet.getByRole('radiogroup', { name: 'Group by' })
    ).toBeVisible();
    await expect(sheet.getByRole('radiogroup', { name: 'Sort' })).toBeVisible();
    await expect(sheetColumns(page)).toHaveCount(0);
    // A phone row has no columns, so nothing reads the property definitions.
    expect(reads.definitions).toBe(0);
  });
});

test.describe('columns of people', () => {
  const PEOPLE = { rows: LIST_ROWS };
  const cell = (page: Page, taskId: string, column: string) =>
    page.locator(`[id$="-row:${taskId}"] [data-column="${column}"]`);
  const header = (page: Page, name: string) =>
    page.getByRole('columnheader', { name, exact: true });
  const resizeHandle = (page: Page, name: string) =>
    page.getByRole('separator', { name: `Resize ${name}` });
  /**
   * The text a cell shows on screen, less avatars' initials; a screen
   * reader's text is left out.
   */
  const shownText = (locator: Locator) =>
    locator.evaluate((element) =>
      [...element.querySelectorAll('span, div')]
        .filter(
          (part) =>
            part.childElementCount === 0 &&
            !part.closest('[data-slot="avatar"]') &&
            part.getBoundingClientRect().width > 1
        )
        .map((part) => part.textContent?.trim())
        .filter(Boolean)
        .join(' ')
    );

  test('an unmodified list draws Created by as the avatar alone, and Assignees with names', async ({
    page,
  }) => {
    await openFixture(page, `${COLUMNS_FLAG}&people`, PEOPLE);

    await expect
      .poll(() => shownText(cell(page, 'parent', 'createdBy')))
      .toBe('');
    await expect
      .poll(() => shownText(cell(page, 'parent', 'assignees')))
      .toContain('2 people');
  });

  test('Created by shows the name while its column has room, and the avatar alone after a drag narrows it', async ({
    page,
  }) => {
    await openFixture(page, '?columns=5&people', PEOPLE);
    const createdBy = header(page, 'Created by');

    await expect
      .poll(() => shownText(cell(page, 'orphan', 'createdBy')))
      .not.toBe('');
    await expect
      .poll(() => shownText(cell(page, 'child-one', 'createdBy')))
      .toBe('Me');
    await expect.poll(() => shownText(createdBy)).toBe('Created by');

    // A name the column cuts short shows in full on hover.
    await cell(page, 'orphan', 'createdBy')
      .getByText('robin.longname@example.com')
      .hover();
    await expect(page.getByRole('tooltip')).toHaveText(
      'robin.longname@example.com'
    );

    // One drag from the default width to below the breakpoint.
    const handle = resizeHandle(page, 'Created by');
    const box = await handle.boundingBox();
    const column = await createdBy.boundingBox();
    if (!box || !column) throw new Error('the header is not laid out');
    const onLeft = box.x < column.x + column.width / 2;
    const y = box.y + box.height / 2;
    await page.mouse.move(box.x + box.width / 2, y);
    await page.mouse.down();
    await page.mouse.move(box.x + box.width / 2 + (onLeft ? 90 : -90), y, {
      steps: 12,
    });
    await page.mouse.up();

    await expect(handle).toHaveAttribute('aria-valuenow', '46');
    await expect
      .poll(() => shownText(cell(page, 'orphan', 'createdBy')))
      .toBe('');
    await expect.poll(() => shownText(createdBy)).toBe('');
  });

  test('Assignees draws avatars alone once its column is narrower than its breakpoint', async ({
    page,
  }) => {
    await openFixture(page, '?columns=5&people', PEOPLE);
    const assignees = cell(page, 'parent', 'assignees');
    await expect.poll(() => shownText(assignees)).toContain('2 people');

    const handle = resizeHandle(page, 'Assignees');
    await handle.focus();
    // 152px less 5 steps of 8px.
    for (let step = 0; step < 5; step += 1)
      await page.keyboard.press('ArrowLeft');

    await expect(handle).toHaveAttribute('aria-valuenow', '112');
    await expect.poll(() => shownText(assignees)).toBe('');
    await expect.poll(() => shownText(header(page, 'Assignees'))).toBe('');
    await expect(
      assignees.locator('[data-slot="avatar"]').filter({ visible: true })
    ).toHaveCount(2);
  });
});
