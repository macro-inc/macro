import { expect, type Locator, type Page, test } from '@playwright/test';
import type { PropertyCatalogDefinitionsWithOptionsQuery } from '../../src/lib/service-clients/service-storage/graphql/generated/graphql';
import { CUSTOM_PROPERTIES } from './task-tree/data';
import { routeFixtureFlags } from './task-tree/flags';

const fixture = '/tests/functional/task-tree/index.html';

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

async function openFixture(page: Page, search: string) {
  await page.routeWebSocket('**', (socket) => socket.close());
  await page.route('https://**', (route) => route.abort());
  await page.route('**/__macro_dev/**', (route) => route.abort());
  await page.route('**/graphql', async (route) => {
    const { operationName } = route.request().postDataJSON() ?? {};
    const listsDefinitions =
      operationName === 'PropertyCatalogDefinitionsWithOptions';
    await route.fulfill({
      json: listsDefinitions ? { data: definitions } : {},
    });
  });
  await routeFixtureFlags(page, search);
  await page.goto(`${fixture}${search}`);
  await expect(page.locator('[role="row"][id*="-row:"]').first()).toBeVisible();
}

const list = (page: Page) => page.getByRole('grid', { name: 'Tasks' });
/** The element that scrolls the rows, down and sideways. */
const scroller = (page: Page) => list(page).locator('[data-list-viewport]');
const taskRow = (page: Page, taskId: string) =>
  page.locator(`[id$="-row:${taskId}"]`);
const left = async (locator: Locator) =>
  Math.round((await locator.boundingBox())?.x ?? Number.NaN);
/** How far the list can still scroll sideways; 0 when everything fits. */
const sidewaysRoom = (page: Page) =>
  scroller(page).evaluate(
    (element) => element.scrollWidth - element.clientWidth
  );
const scrollSideways = (page: Page, by: number) =>
  scroller(page).evaluate((element, x) => {
    element.scrollLeft = x;
  }, by);
/** The key of the row the list points at, after the list's own id prefix. */
const focusedRow = async (page: Page) =>
  (await list(page).getAttribute('aria-activedescendant'))?.match(
    /row:.*$/
  )?.[0];

test.describe('a layout of 8 columns in a pane too narrow for them', () => {
  test.use({ viewport: { width: 900, height: 700 } });

  test('scrolls sideways under a pinned title, with every header over its column', async ({
    page,
  }) => {
    await openFixture(page, '?columns=8&tasks=60');
    const row = taskRow(page, 'task-3');
    const title = row.getByText('task-3', { exact: true });
    const header = (name: string) =>
      page.getByRole('columnheader', { name, exact: true });
    const cell = (column: string) => row.locator(`[data-column="${column}"]`);
    const groupHeader = page.getByRole('button', { name: /Not Started/ });

    // Stage is a custom property: all 8 columns drew.
    await expect(header('Stage')).toBeAttached();
    expect(await sidewaysRoom(page)).toBeGreaterThan(300);
    const stage = cell(`property:${CUSTOM_PROPERTIES[0].id}`);
    /** How far a header's box starts from its column's cell. */
    const headerOffset = async (name: string, column: Locator) =>
      (await left(header(name))) - (await left(column));
    const atRest = {
      title: await left(title),
      taskHeader: await left(header('Task')),
      assignees: await left(cell('assignees')),
      groupHeader: await left(groupHeader),
      assigneesHeader: await headerOffset('Assignees', cell('assignees')),
      stageHeader: await headerOffset('Stage', stage),
    };

    await scrollSideways(page, 300);

    // The columns moved 300px, each header with its column.
    expect(await left(cell('assignees'))).toBe(atRest.assignees - 300);
    expect(await headerOffset('Assignees', cell('assignees'))).toBe(
      atRest.assigneesHeader
    );
    expect(await headerOffset('Stage', stage)).toBe(atRest.stageHeader);
    // The title gave up 8px of the row's 12px of padding (the pinned box
    // keeps the rest), and so did its header.
    expect(await left(title)).toBe(atRest.title - 8);
    expect(await left(header('Task'))).toBe(atRest.taskHeader - 8);
    await expect(title).toBeInViewport({ ratio: 1 });
    await expect(header('Task')).toBeInViewport({ ratio: 1 });
    expect(await left(groupHeader)).toBe(atRest.groupHeader);
    // Due date scrolled under the title: the title is what is drawn there,
    // on a backdrop of its own inside the row.
    const underTitle = () =>
      cell('dueDate').evaluate((dueDate) => {
        const box = dueDate.getBoundingClientRect();
        const top = document.elementFromPoint(
          box.x + box.width / 2,
          box.y + box.height / 2
        );
        const pinned = top?.closest('[data-column]');
        const taskRow = dueDate.closest('[role="row"]');
        let backdrop: CSSStyleDeclaration | undefined;
        for (
          let element = pinned;
          element && element !== taskRow && !backdrop;
          element = element.parentElement
        ) {
          const style = getComputedStyle(element);
          if (style.backgroundColor !== 'rgba(0, 0, 0, 0)') backdrop = style;
        }
        return {
          column: pinned?.getAttribute('data-column'),
          backdrop: backdrop !== undefined,
          fill: backdrop?.backgroundImage,
          edge: backdrop?.boxShadow,
        };
      });
    const plain = await underTitle();
    expect(plain).toMatchObject({ column: 'content', backdrop: true });
    // A scrolled list draws an edge beside the pinned title.
    await expect.poll(async () => (await underTitle()).edge).not.toBe('none');

    // The focused row is filled, and the backdrop with it.
    await row.hover();
    await list(page).focus();
    await expect.poll(() => focusedRow(page)).toBe('row:task-3');
    expect((await underTitle()).fill).not.toBe(plain.fill);

    // j and k still move the list focus.
    await page.keyboard.press('j');
    await page.keyboard.press('j');
    await expect.poll(() => focusedRow(page)).toBe('row:task-5');
    await page.keyboard.press('k');
    await expect.poll(() => focusedRow(page)).toBe('row:task-4');
    expect(await scroller(page).evaluate((element) => element.scrollLeft)).toBe(
      300
    );
    // The pointer is still on task-3, which has lost the focus: the hover
    // fills it.
    expect((await underTitle()).fill).not.toBe(plain.fill);

    // Back at the left edge the pinned title has no edge.
    await scrollSideways(page, 0);
    const pinnedEdge = () =>
      row
        .locator('[data-column="content"]')
        .evaluate(
          (content) =>
            content.parentElement &&
            getComputedStyle(content.parentElement).boxShadow
        );
    await expect.poll(pinnedEdge).toBe('none');
  });

  test('keeps the header and the group header at the top when it scrolls down', async ({
    page,
  }) => {
    await openFixture(page, '?columns=8&tasks=60');
    const header = page.getByRole('columnheader', {
      name: 'Task',
      exact: true,
    });
    const groupHeader = page.getByRole('button', { name: /Not Started/ });
    const top = async (locator: Locator) =>
      Math.round((await locator.boundingBox())?.y ?? Number.NaN);
    const headerTop = await top(header);

    await scroller(page).evaluate((element) => {
      element.scrollTo(300, 900);
    });

    await expect(taskRow(page, 'task-1')).not.toBeInViewport();
    expect(await top(header)).toBe(headerTop);
    // The group header pins under the column header, not over it.
    await expect(groupHeader).toBeInViewport({ ratio: 1 });
    expect(await top(groupHeader)).toBeGreaterThanOrEqual(headerTop + 40);
  });

  test('keeps a subtask under its parent, its caret pinned with the title', async ({
    page,
  }) => {
    await openFixture(page, '?columns=8&layout=tree');
    const caret = page.getByRole('button', { name: 'Subtasks of parent' });
    const child = page.getByText('child-one', { exact: true });

    await scrollSideways(page, 300);

    await expect(caret).toBeInViewport({ ratio: 1 });
    expect(await left(child)).toBeGreaterThan(
      await left(page.getByText('parent', { exact: true }))
    );
    await caret.click();
    await expect(child).toHaveCount(0);
  });

  test("draws a dragged task's drop line and ghost over the pinned title", async ({
    page,
  }) => {
    await openFixture(page, '?columns=8&layout=tree');
    await scrollSideways(page, 300);
    const center = async (taskId: string) => {
      const box = await page.getByText(taskId, { exact: true }).boundingBox();
      if (!box) throw new Error(`No row for ${taskId}`);
      return { x: box.x + 4, y: box.y + box.height / 2 };
    };

    // Held over its own row: the line runs down the task and its subtask.
    const held = await center('child-one');
    await page.mouse.move(held.x, held.y);
    await page.mouse.down();
    await page.mouse.move(held.x + 20, held.y, { steps: 4 });
    const line = page.locator('[data-task-drop-line]');
    await expect(line).toHaveCount(2);
    const parts = await line.evaluateAll((elements) =>
      elements.map((element) => element.getBoundingClientRect().toJSON())
    );
    // No gap between one row's part and the next row's.
    expect(parts[1].top).toBe(parts[0].bottom);

    // Over another task: its ghost is faded, cell by cell, on an opaque box.
    const over = await center('orphan');
    await page.mouse.move(over.x + 20, over.y, { steps: 4 });
    const ghost = page.locator('[data-task-drop-ghost="child-one"]');
    await expect(ghost).toBeVisible();
    await expect(ghost.locator('.task-pinned-cells')).toHaveCSS('opacity', '1');
    await expect(ghost.locator('[data-column="indicator"]')).toHaveCSS(
      'opacity',
      '0.5'
    );

    await page.keyboard.press('Escape');
    await expect(line).toHaveCount(0);
  });

  test('moves a column by its header, and takes no drop on the pinned title', async ({
    page,
  }) => {
    await openFixture(page, '?columns=8');
    // To the end: the last two columns are in view.
    await scrollSideways(page, 10_000);
    const headerRow = page.locator('[role="row"]:has([role="columnheader"])');
    /** The header's columns, left to right, without the checkbox and title. */
    const headerOrder = () =>
      headerRow.evaluate((row) =>
        Array.from(row.querySelectorAll<HTMLElement>('[data-column]'))
          .sort(
            (a, b) =>
              a.getBoundingClientRect().left - b.getBoundingClientRect().left
          )
          .map((cell) => cell.dataset.column)
          .filter((column) => column !== 'indicator' && column !== 'content')
      );
    const before = await headerOrder();
    const [moved, target] = [
      before[before.length - 1],
      before[before.length - 2],
    ];
    const box = async (column: string | undefined) => {
      const found = await headerRow
        .locator(`[data-column="${column}"]`)
        .boundingBox();
      if (!found) throw new Error(`No header for ${column}`);
      return found;
    };
    const from = await box(moved);
    const middle = from.y + from.height / 2;
    const line = page.locator('[data-drop-edge]');

    // Over the pinned title: no line, and a drop there moves nothing.
    const title = await box('content');
    await page.mouse.move(from.x + from.width / 2, middle);
    await page.mouse.down();
    await page.mouse.move(title.x + title.width / 2, middle, { steps: 8 });
    await expect(line).toHaveCount(0);
    await page.mouse.up();
    expect(await headerOrder()).toEqual(before);

    // Before the column to its left: the header and the rows change.
    const to = await box(target);
    await page.mouse.move(from.x + from.width / 2, middle);
    await page.mouse.down();
    await page.mouse.move(to.x + 10, middle, { steps: 8 });
    await expect(line).toHaveCount(1);
    await page.mouse.up();
    const after = [...before.slice(0, -2), moved, target];
    await expect.poll(headerOrder).toEqual(after);
    const rowOrder = await page
      .locator('[role="row"][id*="-row:"]')
      .first()
      .evaluate((row) =>
        Array.from(row.querySelectorAll<HTMLElement>('[data-column]'))
          .sort(
            (a, b) =>
              a.getBoundingClientRect().left - b.getBoundingClientRect().left
          )
          .map((cell) => cell.dataset.column)
          .filter((column) => column !== 'indicator' && column !== 'content')
      );
    expect(rowOrder).toEqual(after);
  });
});

test('with no column layout the list never scrolls sideways', async ({
  page,
}) => {
  await openFixture(page, '?columns=0&tasks=60');
  for (const width of [1400, 900, 600, 420]) {
    await page.setViewportSize({ width, height: 700 });
    await expect
      .poll(() => sidewaysRoom(page), { message: `${width}px` })
      .toBe(0);
  }
});
