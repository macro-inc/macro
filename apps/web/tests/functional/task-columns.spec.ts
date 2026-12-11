import { expect, type Locator, type Page, test } from '@playwright/test';
import type { PropertyCatalogDefinitionsWithOptionsQuery } from '../../src/lib/service-clients/service-storage/graphql/generated/graphql';
import { CUSTOM_PROPERTIES } from './task-tree/data';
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
  'Updated',
  'Created by',
];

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
      options: [],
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
    .locator('[role="row"][id^="row:"]')
    .evaluateAll((rows) => rows.map((row) => row.id.slice('row:'.length)));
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
const columnLabel = (page: Page, name: string) =>
  displayMenu(page)
    .getByRole('group', { name: 'Columns' })
    .getByText(name, { exact: true });

/** Chooses one option of the menu's Group by or Sort select. */
async function choose(page: Page, select: RegExp, option: string) {
  await displayMenu(page).getByRole('button', { name: select }).click();
  await page.getByRole('option', { name: option, exact: true }).click();
  await expect(
    displayMenu(page).getByRole('button', { name: select })
  ).toContainText(option);
}

/** Each column switch of the menu, top to bottom: its name, and `on` or `off`. */
const columnSwitches = (page: Page) =>
  displayMenu(page)
    .getByRole('group', { name: 'Columns' })
    .getByRole('switch')
    .evaluateAll((switches: HTMLInputElement[]) =>
      switches.map((input) => {
        const name = input.labels?.[0]?.textContent?.trim();
        return `${name} ${input.checked ? 'on' : 'off'}`;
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
  await choose(page, /Group by/, 'Priority');
  await choose(page, /Sort/, 'Created');

  // A board has no subtasks to nest and no columns to choose.
  await expect(menu.getByRole('switch').first()).toBeVisible();
  await layoutTab(page, 'Board').click();
  await expect(menu.getByRole('switch')).toHaveCount(0);

  // The menu shows the view's own settings: they are there when it reopens.
  await page.keyboard.press('Escape');
  await expect(menu).toHaveCount(0);
  await openDisplayMenu(page);
  await expect(menu.getByRole('radio', { name: 'Board' })).toBeChecked();
  await expect(menu.getByRole('button', { name: /Group by/ })).toContainText(
    'Priority'
  );
  await expect(menu.getByRole('button', { name: /Sort/ })).toContainText(
    'Created'
  );

  await layoutTab(page, 'List').click();
  await expect.poll(() => taskRows(page)).toEqual(LIST_ROWS);
  await expect(menu.getByRole('switch').first()).toBeVisible();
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
  expect(await topOf(columnLabel(page, 'Due date'))).toBeGreaterThan(
    subtasksTop
  );

  // From the keyboard: the switch keeps the focus through each press.
  await subtasksSwitch(page).focus();
  await page.keyboard.press('Space');
  await expect.poll(() => taskRows(page)).toEqual(TREE_ROWS);
  await expect(subtasksSwitch(page)).toBeChecked();
  await expect(subtasksSwitch(page)).toBeFocused();
  // The tree is the list with subtasks: List stays the chosen layout, and
  // the columns stay.
  await expect(menu.getByRole('radio', { name: 'List' })).toBeChecked();
  await expect(menu.getByRole('switch', { name: 'Due date' })).toBeVisible();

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
  await expect(menu.getByRole('switch', { name: 'Due date' })).toBeVisible();
  await expect(subtasksSwitch(page)).toHaveCount(0);

  // A stored Tree draws the flat list, with List chosen and no switch.
  await openFixture(page, `${COLUMNS_FLAG}&layout=tree`, {
    flags: TREE_FLAG_OFF,
  });
  menu = await openDisplayMenu(page);
  await expect(menu.getByRole('radio', { name: 'List' })).toBeChecked();
  await expect(menu.getByRole('switch', { name: 'Due date' })).toBeVisible();
  await expect(subtasksSwitch(page)).toHaveCount(0);
});

test('the column list loads when the menu first opens, and the device keeps the chosen columns', async ({
  page,
}) => {
  const reads = await openFixture(page, COLUMNS_FLAG);
  const todaysHeaders = await columnHeaders(page);
  // The list drew without the property definitions.
  expect(reads.definitions).toBe(0);

  const menu = await openDisplayMenu(page);
  const reset = menu.getByRole('button', { name: 'Reset to default' });
  // The built-in columns in the list's order, then the custom ones by name.
  await expect
    .poll(() => columnSwitches(page))
    .toEqual([
      ...BUILTIN_COLUMNS.map((name) => `${name} on`),
      'Estimate off',
      'Stage off',
      'Team off',
    ]);
  expect(reads.definitions).toBe(1);
  await expect(reset).toBeDisabled();

  await columnLabel(page, 'Due date').click();
  await expect(
    menu.getByRole('switch', { name: 'Due date' })
  ).not.toBeChecked();
  await expect(reset).toBeEnabled();
  // A column shown again goes last.
  await columnLabel(page, 'Due date').click();
  await columnLabel(page, 'Stage').click();
  const chosen = [
    'Project on',
    'Assignees on',
    'Updated on',
    'Created by on',
    'Due date on',
    'Stage on',
    'Estimate off',
    'Team off',
  ];
  await expect.poll(() => columnSwitches(page)).toEqual(chosen);
  // The list draws them in that order. The select column and Created by have no text.
  const chosenHeaders = [
    '',
    'Task',
    'Project',
    'Assignees',
    'Updated',
    '',
    'Due date',
    'Stage',
  ];
  await expect.poll(() => columnHeaders(page)).toEqual(chosenHeaders);

  await page.reload();
  await expect.poll(() => taskRows(page)).toEqual(LIST_ROWS);
  expect(await columnHeaders(page)).toEqual(chosenHeaders);
  await openDisplayMenu(page);
  await expect.poll(() => columnSwitches(page)).toEqual(chosen);

  await reset.click();
  await expect
    .poll(() => columnSwitches(page))
    .toEqual([
      ...BUILTIN_COLUMNS.map((name) => `${name} on`),
      'Estimate off',
      'Stage off',
      'Team off',
    ]);
  await expect(reset).toBeDisabled();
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
    await columnLabel(page, 'Due date').tap();
    await expect(
      sheet.getByRole('switch', { name: 'Due date' })
    ).not.toBeChecked();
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
    await expect(sheet.getByRole('switch')).toHaveCount(0);
    // A phone row has no columns, so nothing reads the property definitions.
    expect(reads.definitions).toBe(0);
  });
});
