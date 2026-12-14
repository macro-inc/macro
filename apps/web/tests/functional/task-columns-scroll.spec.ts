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
    // The title and its header stay exactly in place.
    expect(await left(title)).toBe(atRest.title);
    expect(await left(header('Task'))).toBe(atRest.taskHeader);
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
        let pinnedBox: Element | undefined;
        for (
          let element = pinned;
          element && element !== taskRow && !backdrop;
          element = element.parentElement
        ) {
          const style = getComputedStyle(element);
          if (style.backgroundColor !== 'rgba(0, 0, 0, 0)') {
            backdrop = style;
            pinnedBox = element;
          }
        }
        return {
          column: pinned?.getAttribute('data-column'),
          backdrop: backdrop !== undefined,
          fill:
            pinnedBox &&
            getComputedStyle(pinnedBox, '::before').backgroundColor,
          edge: pinnedBox && getComputedStyle(pinnedBox, '::after').content,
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

    // Back at the left edge the pinned title's edge fades out.
    await scrollSideways(page, 0);
    const pinnedEdge = () =>
      row
        .locator('[data-column="content"]')
        .evaluate(
          (content) =>
            content.parentElement &&
            getComputedStyle(content.parentElement, '::after').opacity
        );
    await expect.poll(pinnedEdge).toBe('0');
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

  test("draws the pinned title's edge as one line, from the header down through every row", async ({
    page,
  }) => {
    await openFixture(page, '?columns=8&layout=tree');
    await scrollSideways(page, 300);
    await page.getByText('child-two', { exact: true }).hover();

    const edges = () =>
      page.evaluate(() => {
        const header = document.querySelector(
          '[role="row"]:has([role="columnheader"]) > [data-column="content"]'
        );
        const rows = Array.from(
          document.querySelectorAll<HTMLElement>('[role="row"][id*="-row:"]')
        );
        /** Where a box's edge line is: its x, top and bottom. */
        const line = (box: Element, clip: Element) => {
          const after = getComputedStyle(box, '::after');
          const rect = box.getBoundingClientRect();
          const bottom = Math.min(
            rect.bottom - Number.parseFloat(after.bottom),
            clip.getBoundingClientRect().bottom
          );
          return after.content === 'none'
            ? undefined
            : [
                Math.round(rect.right),
                Math.round(rect.top),
                Math.round(bottom),
              ];
        };
        return {
          header: header && line(header, document.body),
          rows: rows.map((row) => {
            const pinned = row.querySelector('.task-pinned-cells');
            const entity = row.closest('.soup-list-entity');
            return pinned && entity && line(pinned, entity);
          }),
        };
      });

    const { header, rows } = await edges();
    expect(rows).toHaveLength(5);
    // Every row's part is at the header's x, and starts where the row
    // above ends: rows with subtasks, the hovered row and the tree indent
    // included.
    expect(header).toBeDefined();
    for (const [index, part] of rows.entries()) {
      expect(part).toBeDefined();
      expect(part?.[0]).toBe(header?.[0]);
      if (index > 0) expect(part?.[1]).toBe(rows[index - 1]?.[2]);
    }
  });

  test("shows the pinned title's edge and its shadow only while scrolled sideways", async ({
    page,
  }) => {
    await openFixture(page, '?columns=8&tasks=20');
    const edge = () =>
      page.evaluate(() => {
        const pinned = document.querySelector('.task-pinned-cells');
        const after = pinned && getComputedStyle(pinned, '::after');
        return after && { opacity: after.opacity, shadow: after.boxShadow };
      });

    await expect.poll(async () => (await edge())?.opacity).toBe('0');

    await scrollSideways(page, 200);
    await expect.poll(async () => (await edge())?.opacity).toBe('1');
    expect((await edge())?.shadow).not.toBe('none');

    await scrollSideways(page, 0);
    await expect.poll(async () => (await edge())?.opacity).toBe('0');
  });

  test('keeps a subtask under its parent, its thread line pinned with the title', async ({
    page,
  }) => {
    await openFixture(page, '?columns=8&layout=tree');
    const line = page.locator(
      '[id$="-row:parent"] [data-task-tree-line="parent"]'
    );
    const child = page.getByText('child-one', { exact: true });

    await scrollSideways(page, 300);

    // The pinned title cuts the line's box at the row's bottom edge.
    await expect(line).toBeInViewport();
    expect(await left(child)).toBeGreaterThan(
      await left(page.getByText('parent', { exact: true }))
    );
    await line.click({ position: { x: 6, y: 2 } });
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

/** Each shown column's left edge in the header and in a task row. */
const columnEdges = (page: Page, taskId: string) =>
  page.evaluate((id) => {
    const lefts = (row: Element | null): Record<string, number> =>
      Object.fromEntries(
        Array.from(row?.querySelectorAll<HTMLElement>('[data-column]') ?? [])
          .filter((cell) => cell.closest('[role="row"]') === row)
          .map((cell) => [
            cell.dataset.column,
            Math.round(cell.getBoundingClientRect().left),
          ])
      );
    const header = document.querySelector(
      '[role="row"]:has(> [role="columnheader"])'
    );
    return {
      header: lefts(header),
      row: lefts(document.querySelector(`[id$="-row:${id}"]`)),
    };
  }, taskId);

/** Drags a column's resize handle sideways by `by`, and holds it there. */
async function holdResize(page: Page, label: string, by: number) {
  const box = await page
    .getByRole('separator', { name: `Resize ${label}` })
    .boundingBox();
  if (!box) throw new Error(`The ${label} header has no resize handle`);
  const y = box.y + box.height / 2;
  await page.mouse.move(box.x + 3, y);
  await page.mouse.down();
  await page.mouse.move(box.x + 3 + by, y, { steps: 8 });
  return Math.round(box.x + box.width);
}

test.describe('a resize in a stored layout', () => {
  test.use({ viewport: { width: 900, height: 700 } });

  test('pushes the columns after the edge, keeps the title and the columns before it, and scrolls sideways', async ({
    page,
  }) => {
    await openFixture(page, '?columns=8&tasks=20');
    const room = await sidewaysRoom(page);
    const before = await columnEdges(page, 'task-3');
    const handle = page.getByRole('separator', { name: 'Resize Assignees' });
    const after = [
      'timestamp',
      'createdBy',
      `property:${CUSTOM_PROPERTIES[0].id}`,
    ];
    const unmoved = ['indicator', 'content', 'dueDate', 'initiative'];
    /** Each column's move since the drag began, in the header and the row. */
    const moves = async () => {
      const now = await columnEdges(page, 'task-3');
      const moved = (side: 'header' | 'row', ids: string[]) =>
        ids.map((id) => now[side][id] - before[side][id]);
      return {
        header: {
          unmoved: moved('header', unmoved),
          after: moved('header', after),
        },
        row: { unmoved: moved('row', unmoved), after: moved('row', after) },
      };
    };
    const moved = (by: number) => {
      const side = {
        unmoved: unmoved.map(() => 0),
        after: after.map(() => by),
      };
      return { header: side, row: side };
    };

    // Wider by 60px: the columns after Assignees move 60px with the edge,
    // in the header and the rows at once, and the list scrolls 60px further.
    const endsAt = await holdResize(page, 'Assignees', 60);
    await expect.poll(moves).toEqual(moved(60));
    const handleRight = async () => {
      const box = await handle.boundingBox();
      return box && Math.round(box.x + box.width);
    };
    expect(await handleRight()).toBe(endsAt + 60);
    await page.mouse.up();
    expect(await moves()).toEqual(moved(60));
    expect(await sidewaysRoom(page)).toBe(room + 60);

    // Narrower by 100px from there: they come back 40px past where they
    // started, and the list has 40px less to scroll.
    await holdResize(page, 'Assignees', -100);
    await expect.poll(moves).toEqual(moved(-40));
    await page.mouse.up();
    expect(await sidewaysRoom(page)).toBe(room - 40);
  });

  test('in a wide pane, makes the list scroll sideways once the columns grow past their default widths', async ({
    page,
  }) => {
    await page.setViewportSize({ width: 1400, height: 700 });
    // Project's default width is the width an unmodified list draws it at.
    await openFixture(page, '?columns=3&tasks=20');
    expect(await sidewaysRoom(page)).toBe(0);
    const before = await columnEdges(page, 'task-3');
    const titleWidth = () =>
      taskRow(page, 'task-3')
        .locator('[data-column="content"]')
        .evaluate((cell) => Math.round(cell.getBoundingClientRect().width));
    const titleBefore = await titleWidth();

    await holdResize(page, 'Project', 80);
    await page.mouse.up();
    expect(await sidewaysRoom(page)).toBe(80);
    const wider = await columnEdges(page, 'task-3');
    expect(wider.row.content).toBe(before.row.content);
    expect(await titleWidth()).toBe(titleBefore);
    expect(wider.row.assignees).toBe(before.row.assignees + 80);

    // Narrower than its default, down to its least width (120px, 16px
    // under its default): the space is after the last column, and the title
    // keeps its width.
    await holdResize(page, 'Project', -120);
    await page.mouse.up();
    expect(await sidewaysRoom(page)).toBe(0);
    const narrower = await columnEdges(page, 'task-3');
    expect(narrower.row.assignees).toBe(before.row.assignees - 16);
    expect(narrower.header.assignees).toBe(
      narrower.row.assignees - (before.row.assignees - before.header.assignees)
    );
    expect(await titleWidth()).toBe(titleBefore);
  });
});

test('a resized width and the columns it pushed are still there after a reload', async ({
  page,
}) => {
  await page.setViewportSize({ width: 1400, height: 700 });
  // A signed-in person with no stored layout: the first resize stores one
  // on the device.
  await openFixture(page, '?columns=0&tasks=20');
  const before = await columnEdges(page, 'task-3');
  await holdResize(page, 'Due date', 50);
  await page.mouse.up();
  const resized = await columnEdges(page, 'task-3');
  expect(resized.row.assignees).toBe(before.row.assignees + 50);
  expect(resized.row.content).toBe(before.row.content);

  await page.reload();
  await expect(taskRow(page, 'task-3')).toBeVisible();
  await expect.poll(() => columnEdges(page, 'task-3')).toEqual(resized);
  expect(await sidewaysRoom(page)).toBe(50);
});

test('a press on any resize handle, held without a move, leaves every column in place', async ({
  page,
}) => {
  await page.setViewportSize({ width: 1400, height: 700 });
  await openFixture(page, '?columns=0&tasks=20');
  const before = await columnEdges(page, 'task-3');

  for (const label of ['Task', 'Due date', 'Assignees', 'Created by']) {
    await holdResize(page, label, 0);
    expect(await columnEdges(page, 'task-3')).toEqual(before);
    await page.mouse.up();
    expect(await columnEdges(page, 'task-3')).toEqual(before);
  }
});

test.describe('a resize of the title', () => {
  test.use({ viewport: { width: 900, height: 700 } });

  const titleWidth = (scope: Locator) =>
    scope
      .locator('[data-column="content"]')
      .first()
      .evaluate((cell) => Math.round(cell.getBoundingClientRect().width));
  /** How far each column moved in the header and a row since `before`. */
  const movedSince = async (
    page: Page,
    before: Awaited<ReturnType<typeof columnEdges>>
  ) => {
    const now = await columnEdges(page, 'task-3');
    const moved = (side: 'header' | 'row') =>
      Object.keys(before[side])
        .filter((id) => id !== 'indicator' && id !== 'content')
        .map((id) => now[side][id] - before[side][id]);
    return { header: moved('header'), row: moved('row') };
  };
  const everyColumnMoved = (
    before: Awaited<ReturnType<typeof columnEdges>>,
    by: number
  ) => {
    const side = (name: 'header' | 'row') =>
      Object.keys(before[name])
        .filter((id) => id !== 'indicator' && id !== 'content')
        .map(() => by);
    return { header: side('header'), row: side('row') };
  };

  test('pushes every column, scrolls sideways, and fills the room again on a double-click', async ({
    page,
  }) => {
    await openFixture(page, '?columns=8&tasks=20');
    const room = await sidewaysRoom(page);
    const before = await columnEdges(page, 'task-3');
    const row = taskRow(page, 'task-3');
    const titleBefore = await titleWidth(row);
    const handle = page.getByRole('separator', { name: 'Resize Task' });

    // Wider by 80px: every column moves 80px with the edge, in the header
    // and the rows at once, and the title stays where it starts.
    const endsAt = await holdResize(page, 'Task', 80);
    await expect
      .poll(() => movedSince(page, before))
      .toEqual(everyColumnMoved(before, 80));
    const box = await handle.boundingBox();
    expect(box && Math.round(box.x + box.width)).toBe(endsAt + 80);
    await page.mouse.up();
    expect(await titleWidth(row)).toBe(titleBefore + 80);
    expect((await columnEdges(page, 'task-3')).row.content).toBe(
      before.row.content
    );
    // A sized title's list also keeps 0.5rem after its last column.
    expect(await sidewaysRoom(page)).toBe(room + 80 + 8);

    // Narrower by 50px from there.
    await holdResize(page, 'Task', -50);
    await page.mouse.up();
    expect(await movedSince(page, before)).toEqual(
      everyColumnMoved(before, 30)
    );
    expect(await sidewaysRoom(page)).toBe(room + 30 + 8);

    // A double-click: the title fills the room again, as before any resize.
    await handle.dblclick();
    await expect
      .poll(() => movedSince(page, before))
      .toEqual(everyColumnMoved(before, 0));
    expect(await titleWidth(row)).toBe(titleBefore);
    expect(await sidewaysRoom(page)).toBe(room);
  });

  test('keeps the header title over the row titles while scrolled sideways', async ({
    page,
  }) => {
    await openFixture(page, '?columns=8&tasks=20');
    await holdResize(page, 'Task', 40);
    await page.mouse.up();
    const header = page.getByRole('columnheader', { name: 'Task' });
    const rowTitle = taskRow(page, 'task-3').locator('[data-column="content"]');
    const edges = async () => {
      const [headerBox, rowBox] = await Promise.all([
        header.boundingBox(),
        rowTitle.boundingBox(),
      ]);
      return {
        header: Math.round((headerBox?.x ?? 0) + (headerBox?.width ?? 0)),
        row: Math.round((rowBox?.x ?? 0) + (rowBox?.width ?? 0)),
      };
    };
    const atRest = await edges();

    await scrollSideways(page, 200);

    await expect.poll(edges).toEqual(atRest);
  });

  test('in a wide pane, narrower pulls every column left, and the width is back after a reload', async ({
    page,
  }) => {
    await page.setViewportSize({ width: 1400, height: 700 });
    // A signed-in person with no stored layout: the first resize stores one.
    await openFixture(page, '?columns=0&tasks=20');
    const before = await columnEdges(page, 'task-3');

    await holdResize(page, 'Task', -100);
    await page.mouse.up();
    expect(await movedSince(page, before)).toEqual(
      everyColumnMoved(before, -100)
    );
    expect(await sidewaysRoom(page)).toBe(0);
    const resized = await columnEdges(page, 'task-3');

    await page.reload();
    await expect(taskRow(page, 'task-3')).toBeVisible();
    await expect.poll(() => columnEdges(page, 'task-3')).toEqual(resized);
  });
});

type GlideLog = { columnGlides?: string[] };

/** Logs each FLIP glide a column's cell starts: its key and where it starts from. */
async function recordColumnGlides(page: Page) {
  await page.addInitScript(() => {
    const log: string[] = [];
    (window as GlideLog).columnGlides = log;
    const animate = Element.prototype.animate;
    Element.prototype.animate = function (keyframes, options) {
      const key = this instanceof HTMLElement ? this.dataset.flipKey : '';
      const from = Array.isArray(keyframes) ? keyframes[0]?.transform : '';
      const offset = /translate\((-?[\d.]+)px, (-?[\d.]+)px\)/.exec(
        String(from)
      );
      if (key?.startsWith('column:') && offset)
        log.push(`${key} from ${Math.round(Number(offset[1]))}`);
      return animate.call(this, keyframes, options);
    };
  });
}
/** The column glides started since the last call. */
const columnGlides = (page: Page) =>
  page.evaluate(() => (window as GlideLog).columnGlides?.splice(0) ?? []);
const columnGlidesEnd = (page: Page) =>
  page.waitForFunction(() =>
    document.getAnimations().every((animation) => {
      const target =
        animation.effect instanceof KeyframeEffect
          ? animation.effect.target
          : null;
      return !(target instanceof HTMLElement && target.dataset.flipKey);
    })
  );

test.describe('a column moved in a sideways-scrolled list', () => {
  test.use({ viewport: { width: 900, height: 700 } });

  test('glides from its old place with its header, and so does the column it passes', async ({
    page,
  }) => {
    await recordColumnGlides(page);
    await openFixture(page, '?columns=8&tasks=20');
    await scrollSideways(page, 100);
    const before = await columnEdges(page, 'task-3');
    const width = (id: string, edges: typeof before) =>
      Object.entries(edges.row)
        .map(([, left]) => left)
        .sort((a, b) => a - b)
        .find((left) => left > edges.row[id]) ?? Number.NaN;
    const dueDateWidth = width('dueDate', before) - before.row.dueDate;
    const projectWidth = width('initiative', before) - before.row.initiative;
    await columnGlides(page);

    // Alt+Right on Due date's header moves it after Project.
    await page
      .getByRole('columnheader', { name: 'Due date', exact: true })
      .getByRole('button', { name: 'Due date', exact: true })
      .press('Alt+ArrowRight');

    // Due date starts where it was, a Project's width to the left, and
    // Project starts a Due date's width to the right: the header and every
    // row the same.
    const started = await columnGlides(page);
    for (const scope of ['header', 'task-3', 'task-12']) {
      expect(started).toContain(
        `column:${scope}:dueDate from ${-projectWidth}`
      );
      expect(started).toContain(
        `column:${scope}:initiative from ${dueDateWidth}`
      );
    }
    expect(started.some((glide) => glide.includes(':assignees '))).toBe(false);

    // A second move during the glide, then both end with each header over
    // its column.
    await page
      .getByRole('columnheader', { name: 'Due date', exact: true })
      .getByRole('button', { name: 'Due date', exact: true })
      .press('Alt+ArrowLeft');
    await columnGlidesEnd(page);
    const after = await columnEdges(page, 'task-3');
    for (const id of ['dueDate', 'initiative', 'assignees'])
      expect(after.header[id] - after.row[id]).toBe(
        before.header[id] - before.row[id]
      );
    expect(after.row).toEqual(before.row);
  });

  test('moves without a glide for a person who prefers reduced motion', async ({
    page,
  }) => {
    await recordColumnGlides(page);
    await page.emulateMedia({ reducedMotion: 'reduce' });
    await openFixture(page, '?columns=8&tasks=20');
    await columnGlides(page);

    await page
      .getByRole('columnheader', { name: 'Due date', exact: true })
      .getByRole('button', { name: 'Due date', exact: true })
      .press('Alt+ArrowRight');

    await expect
      .poll(async () => {
        const { row } = await columnEdges(page, 'task-3');
        return row.dueDate > row.initiative;
      })
      .toBe(true);
    expect(await columnGlides(page)).toEqual([]);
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
