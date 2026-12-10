import { expect, type Page, test } from '@playwright/test';
import type {
  ItemPreviewsQuery,
  PropertyCatalogDefinitionsWithOptionsQuery,
} from '../../src/lib/service-clients/service-storage/graphql/generated/graphql';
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

const STATUS = '00000001-0000-0000-0000-000000000002';
const NOT_STARTED = '00000001-0000-0000-0002-000000000001';
const IN_PROGRESS = '00000001-0000-0000-0002-000000000002';

/** The Status definition, which makes the board's Status fields editable. */
const statusDefinition: PropertyCatalogDefinitionsWithOptionsQuery = {
  user: {
    id: 'viewer',
    propertyDefinitions: [
      {
        __typename: 'GraphqlPropertyDefinition',
        id: STATUS,
        owner: { scope: 'SYSTEM', principalId: null },
        displayName: 'Status',
        dataType: 'SELECT_STRING',
        isMultiSelect: false,
        specificEntityType: null,
        isSystem: true,
        isMetadata: false,
        createdAt: '2026-01-01T00:00:00Z',
        updatedAt: '2026-01-01T00:00:00Z',
        options: [
          [NOT_STARTED, 'Not started'],
          [IN_PROGRESS, 'In progress'],
        ].map(([id, name], index) => ({
          __typename: 'GraphqlPropertyOption',
          id,
          propertyDefinitionId: STATUS,
          displayOrder: index,
          value: {
            __typename: 'GraphqlStringPropertyOptionValue',
            stringValue: name,
          },
          color: null,
          createdAt: '2026-01-01T00:00:00Z',
          updatedAt: '2026-01-01T00:00:00Z',
        })),
      },
    ],
  },
};

async function openFixture(page: Page, search = '') {
  await page.routeWebSocket('**', (socket) => socket.close());
  await page.route('https://**', (route) => route.abort());
  await page.route('**/__macro_dev/**', (route) => route.abort());
  await page.route('**/graphql', async (route) => {
    const { operationName } = route.request().postDataJSON() ?? {};
    await route.fulfill({
      json:
        {
          ItemPreviews: { data: parentPreviews },
          PropertyCatalogDefinitionsWithOptions: { data: statusDefinition },
          PropertyCatalogOptions: {
            data: {
              user: {
                id: 'viewer',
                propertyOptions:
                  statusDefinition.user.propertyDefinitions[0]?.options,
              },
            },
          },
        }[operationName as string] ?? {},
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

test("changing a card's Status moves the card, and the board keeps working", async ({
  page,
}) => {
  const errors: string[] = [];
  page.on('pageerror', (error) => errors.push(error.message));
  await openFixture(page, '?layout=board');
  // The cache shows the new Status while the save is in flight, then the
  // save succeeds.
  await page.route('**/graphql', async (route) => {
    const { operationName } = route.request().postDataJSON() ?? {};
    if (operationName !== 'SetTaskProperty') return route.fallback();
    await page.evaluate(
      (status) =>
        (
          window as Window & {
            setTaskStatus?: (id: string, status: string) => void;
          }
        ).setTaskStatus?.('first', status),
      IN_PROGRESS
    );
    await route.fulfill({
      json: {
        data: {
          setTaskProperty: {
            property: {
              __typename: 'GraphqlProperty',
              id: 'assignment:status',
              propertyDefinitionId: STATUS,
              displayName: 'Status',
              dataType: 'SELECT_STRING',
              isMultiSelect: false,
              specificEntityType: null,
              isSystem: true,
              isMetadata: false,
              value: {
                __typename: 'GraphqlSelectOptionPropertyValue',
                optionIds: [IN_PROGRESS],
              },
            },
            tasks: [],
            effectsComplete: true,
          },
        },
      },
    });
  });
  const column = (status: string) =>
    page.locator(`[data-kanban-board-scroll="${status}"]`);
  const card = (id: string) => page.locator(`[data-kanban-card="${id}"]`);

  await expect(column(NOT_STARTED).locator(card('first'))).toBeVisible();
  await card('first').getByRole('button', { name: 'Status' }).click();
  await page
    .getByRole('menu')
    .getByText('In progress', { exact: true })
    .click();

  await expect(column(IN_PROGRESS).locator(card('first'))).toBeVisible();
  await expect(column(NOT_STARTED).locator(card('first'))).toHaveCount(0);
  // The card that stayed still opens its Status.
  await card('second').getByRole('button', { name: 'Status' }).click();
  await expect(
    page.getByRole('menu').getByText('In progress', { exact: true })
  ).toBeVisible();
  expect(errors).toEqual([]);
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
