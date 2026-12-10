import { expect, type Page, test } from '@playwright/test';
import type { ItemPreviewsQuery } from '../../src/lib/service-clients/service-storage/graphql/generated/graphql';
import { ABSENT_PARENT } from './task-tree/data';

const fixture = '/tests/functional/task-tree/index.html';

// The fixture's five tasks, in the order each layout shows them.
const LIST_ROWS = ['grandchild', 'child-two', 'parent', 'orphan', 'child-one'];
const TREE_ROWS = [
  'parent 1',
  'child-two 2',
  'child-one 2',
  'grandchild 3',
  'orphan 1',
];
const PARENT_COLLAPSED_ROWS = ['parent 1', 'orphan 1'];

/** The name the service gives each task that a row could name as its parent. */
const PARENT_NAMES = {
  [ABSENT_PARENT]: 'Launch plan',
  parent: 'Preview of parent',
  'child-one': 'Preview of child-one',
};

/**
 * The service's answer to a name lookup. It knows every parent, so a row
 * under its parent would show a name too if it asked for one.
 */
const parentPreviews: ItemPreviewsQuery = {
  user: {
    id: 'viewer',
    soup: {
      items: Object.entries(PARENT_NAMES).map(([id, name]) => ({
        __typename: 'GraphqlSoupDocument',
        appearance: null,
        id,
        displayName: name,
        documentName: name,
        fileType: 'md',
        subType: { __typename: 'GraphqlTaskSubType', isCompleted: false },
        properties: [],
        taskDependencies: null,
        viewerPermission: {
          __typename: 'GraphqlAccessLevelPermission',
          accessLevel: 'EDIT',
        },
      })),
    },
  },
};

async function openFixture(page: Page, search = '') {
  await page.routeWebSocket('**', (socket) => socket.close());
  await page.route('https://**', (route) => route.abort());
  await page.route('**/__macro_dev/**', (route) => route.abort());
  await page.route('**/graphql', async (route) => {
    const { operationName } = route.request().postDataJSON() ?? {};
    await route.fulfill({
      json: operationName === 'ItemPreviews' ? { data: parentPreviews } : {},
    });
  });
  await page.goto(`${fixture}${search}`);
}

/** Each task row top to bottom: its task, then its tree level when it has one. */
const taskRows = (page: Page) =>
  page
    .locator('[role="row"][id^="row:"]')
    .evaluateAll((rows) =>
      rows.map((row) =>
        [row.id.slice('row:'.length), row.getAttribute('aria-level')]
          .filter(Boolean)
          .join(' ')
      )
    );

const layoutButton = (page: Page, name: 'List' | 'Board' | 'Tree') =>
  page.getByRole('button', { name, exact: true });
const caret = (page: Page, taskName: string) =>
  page.getByRole('button', { name: `Subtasks of ${taskName}` });
const nameLeft = async (page: Page, taskName: string) =>
  (await page.getByText(taskName, { exact: true }).boundingBox())?.x ?? 0;
const taskRow = (page: Page, taskId: string) =>
  page.locator(`[id="row:${taskId}"]`);
/** Where a task's Priority control starts: the first control of a row without a caret. */
const priorityLeft = async (page: Page, taskId: string) =>
  (await taskRow(page, taskId).getByLabel('Change priority').boundingBox())
    ?.x ?? 0;
/** Where a task's selection checkbox starts. It shows only under the pointer. */
const checkboxLeft = async (page: Page, taskId: string) =>
  (await taskRow(page, taskId).getByRole('checkbox').boundingBox())?.x ?? 0;
/** Where a task's Due date control starts: the first cell after the task's name. */
const dueDateLeft = async (page: Page, taskId: string) =>
  (
    await taskRow(page, taskId)
      .getByRole('button', { name: 'Due date' })
      .boundingBox()
  )?.x ?? 0;

test('the Tree button nests subtasks, and List shows the flat rows again', async ({
  page,
}) => {
  await openFixture(page);
  await expect.poll(() => taskRows(page)).toEqual(LIST_ROWS);
  await expect(layoutButton(page, 'List')).toHaveAttribute(
    'aria-pressed',
    'true'
  );

  await layoutButton(page, 'Tree').click();
  await expect(layoutButton(page, 'Tree')).toHaveAttribute(
    'aria-pressed',
    'true'
  );
  await expect.poll(() => taskRows(page)).toEqual(TREE_ROWS);
  // Each level starts further right than the one above it.
  expect(await nameLeft(page, 'child-one')).toBeGreaterThan(
    await nameLeft(page, 'parent')
  );
  expect(await nameLeft(page, 'grandchild')).toBeGreaterThan(
    await nameLeft(page, 'child-one')
  );
  // Only the subtask whose parent is not in the list names its parent.
  await expect(
    page.getByRole('row', { name: /orphan/ }).getByText('Launch plan')
  ).toBeVisible();
  await expect(page.getByText('Launch plan')).toHaveCount(1);
  await expect(page.getByText(/^Preview of /)).toHaveCount(0);

  await caret(page, 'parent').click();
  await expect.poll(() => taskRows(page)).toEqual(PARENT_COLLAPSED_ROWS);
  await expect(caret(page, 'parent')).toHaveAttribute('aria-expanded', 'false');
  await caret(page, 'parent').click();
  await expect.poll(() => taskRows(page)).toEqual(TREE_ROWS);

  // The caret click left the list focus on the parent's row.
  await page.keyboard.press('ArrowLeft');
  await expect.poll(() => taskRows(page)).toEqual(PARENT_COLLAPSED_ROWS);
  await page.keyboard.press('ArrowRight');
  await expect.poll(() => taskRows(page)).toEqual(TREE_ROWS);

  await layoutButton(page, 'List').click();
  await expect.poll(() => taskRows(page)).toEqual(LIST_ROWS);
  await expect(caret(page, 'parent')).toHaveCount(0);
  await expect(page.getByText('Launch plan')).toHaveCount(0);
});

test('the tree keeps room for a caret only on a task with subtasks, and on a subtask', async ({
  page,
}) => {
  await openFixture(page);
  await expect.poll(() => taskRows(page)).toEqual(LIST_ROWS);
  const orphanLeftInList = await priorityLeft(page, 'orphan');

  await layoutButton(page, 'Tree').click();
  await expect.poll(() => taskRows(page)).toEqual(TREE_ROWS);
  // A top-level task without subtasks starts where it does in the list.
  expect(await priorityLeft(page, 'orphan')).toBe(orphanLeftInList);
  // A subtask without subtasks lines up with the one beside it that has a caret.
  expect(await priorityLeft(page, 'child-two')).toBe(
    await priorityLeft(page, 'child-one')
  );
});

test("the tree indents only a row's caret, Priority and name", async ({
  page,
}) => {
  await openFixture(page);
  await expect.poll(() => taskRows(page)).toEqual(LIST_ROWS);
  const checkboxLeftInList = await checkboxLeft(page, 'orphan');
  const dueDateLeftInList = await dueDateLeft(page, 'orphan');

  await layoutButton(page, 'Tree').click();
  await expect.poll(() => taskRows(page)).toEqual(TREE_ROWS);
  // At every level the checkbox stays at the row's start and the cells after
  // the name stay under the column headers, as in the list.
  for (const task of ['parent', 'child-one', 'grandchild', 'orphan']) {
    expect(await checkboxLeft(page, task)).toBe(checkboxLeftInList);
    expect(await dueDateLeft(page, task)).toBe(dueDateLeftInList);
  }
});

test('without the flag there is no Tree button, and a stored Tree layout shows the list', async ({
  page,
}) => {
  await openFixture(page, '?flag=off&layout=tree');
  await expect.poll(() => taskRows(page)).toEqual(LIST_ROWS);
  await expect(layoutButton(page, 'Board')).toBeVisible();
  await expect(layoutButton(page, 'Tree')).toHaveCount(0);
});

test.describe('on a phone', () => {
  test.use({
    viewport: { width: 390, height: 844 },
    hasTouch: true,
    isMobile: true,
  });

  test('a stored Tree layout shows the list', async ({ page }) => {
    await openFixture(page, '?layout=tree');
    await expect.poll(() => taskRows(page)).toEqual(LIST_ROWS);
    await expect(layoutButton(page, 'Tree')).toHaveCount(0);
  });
});
