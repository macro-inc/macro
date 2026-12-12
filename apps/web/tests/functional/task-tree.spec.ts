import { expect, type Page, test } from '@playwright/test';
import type {
  ItemPreviewsQuery,
  PropertyCatalogDefinitionsWithOptionsQuery,
} from '../../src/lib/service-clients/service-storage/graphql/generated/graphql';
import { ABSENT_PARENT } from './task-tree/data';
import { routeFixtureFlags } from './task-tree/flags';

const fixture = '/tests/functional/task-tree/index.html';

// The fixture's five tasks, in the order each layout shows them. `?more=8`
// adds eight top-level tasks under them, `more-1` to `more-8`.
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
          [NOT_STARTED, 'Not started', 'unstarted'],
          [IN_PROGRESS, 'In progress', 'started'],
        ].map(([id, name, group], index) => ({
          __typename: 'GraphqlPropertyOption',
          id,
          propertyDefinitionId: STATUS,
          displayOrder: index,
          value: {
            __typename: 'GraphqlStringPropertyOptionValue',
            stringValue: name,
          },
          color: null,
          group,
          owner: null,
          sourceOptionId: null,
          archived: false,
          createdAt: '2026-01-01T00:00:00Z',
          updatedAt: '2026-01-01T00:00:00Z',
        })),
      },
    ],
  },
};

async function openFixture(
  page: Page,
  search = '',
  flags: Record<string, boolean> = {}
) {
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
  await routeFixtureFlags(page, search, flags);
  await page.goto(`${fixture}${search}`);
}

/** Each task row top to bottom: its task, then its tree level when it has one. */
const taskRows = (page: Page) =>
  page
    .locator('[role="row"][id*="-row:"]')
    .evaluateAll((rows) =>
      rows.map((row) =>
        [row.id.split('-row:')[1], row.getAttribute('aria-level')]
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
  page.locator(`[id$="-row:${taskId}"]`);
/** Where a task's Priority control starts: the tree indents a row from here on. */
const priorityLeft = async (page: Page, taskId: string) =>
  (await taskRow(page, taskId).getByLabel('Change priority').boundingBox())
    ?.x ?? 0;
/** Where a task's status icon starts, right after its Priority. */
const statusLeft = async (page: Page, taskId: string) =>
  (await taskRow(page, taskId).getByLabel('Change status').boundingBox())?.x ??
  0;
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

/** Top to bottom: each task row's task, and each ghost of a dragged task. */
const rowsAndGhosts = (page: Page) =>
  page
    .locator('[role="row"][id*="-row:"], [data-task-drop-ghost]')
    .evaluateAll((rows) =>
      rows.map((row) =>
        row instanceof HTMLElement && row.dataset.taskDropGhost
          ? `ghost of ${row.dataset.taskDropGhost}`
          : row.id.split('-row:')[1]
      )
    );
/**
 * The drop line of the drag in progress. A dragged task with subtasks has
 * one part on each of its rows.
 */
const dropLine = (page: Page) => page.locator('[data-task-drop-line]');
const dropLineLeft = async (page: Page) =>
  (await dropLine(page).first().boundingBox())?.x ?? 0;
/** The drop line from its first part's top to its last part's bottom. */
const dropLineSpan = (page: Page) =>
  dropLine(page).evaluateAll((parts) => {
    const boxes = parts.map((part) => part.getBoundingClientRect());
    return {
      top: boxes[0]?.top,
      bottom: boxes.at(-1)?.bottom,
      // No gap between one row's part and the next row's.
      joined: boxes.every(
        (box, index) => index === 0 || box.top === boxes[index - 1].bottom
      ),
      lefts: [...new Set(boxes.map((box) => box.left))],
    };
  });
/** A row's first indent column: where the tree's columns start, and one's width. */
const indentColumn = async (page: Page) => {
  const column = await taskRow(page, 'parent')
    .locator('[data-task-tree-column]')
    .boundingBox();
  if (!column) throw new Error('The row has no indent column');
  return column;
};

/** Picks a task up by its name and holds it. */
async function startDrag(page: Page, taskId: string) {
  const name = await page.getByText(taskId, { exact: true }).boundingBox();
  if (!name) throw new Error(`No row for ${taskId}`);
  await page.mouse.move(name.x + 4, name.y + name.height / 2);
  await page.mouse.down();
  // A drag starts once the pointer is 10px from where it went down.
  await page.mouse.move(name.x + 24, name.y + name.height / 2, { steps: 4 });
}

/** Waits until no row is gliding. */
async function glidesEnd(page: Page) {
  await page.waitForFunction(() =>
    document.getAnimations().every((animation) => {
      const target =
        animation.effect instanceof KeyframeEffect
          ? animation.effect.target
          : null;
      return !(target instanceof HTMLElement && target.dataset.flipKey);
    })
  );
}

/**
 * Moves the held task onto a task's row, with the pointer in an indent
 * column. One step jumps there without crossing the rows between.
 */
async function dragTo(page: Page, taskId: string, column: number, steps = 4) {
  // A row that is still gliding is not yet where it will be.
  await glidesEnd(page);
  const row = await taskRow(page, taskId).boundingBox();
  const { x, width } = await indentColumn(page);
  if (!row) throw new Error(`No row for ${taskId}`);
  await page.mouse.move(x + width * (column + 0.5), row.y + row.height / 2, {
    steps,
  });
}

/**
 * Drags the held task until its ghost rests right under a task's row. On the
 * way down the ghost opens above the row and pushes it away, so one move may
 * stop short of it.
 */
async function restUnder(page: Page, taskId: string) {
  await expect(async () => {
    await dragTo(page, taskId, 8);
    const shown = await rowsAndGhosts(page);
    expect(shown[shown.indexOf(taskId) + 1]).toMatch(/^ghost of /);
  }).toPass();
  await glidesEnd(page);
}

declare global {
  interface Window {
    /** Each glide the page started: the element's FLIP key and its offset. */
    taskTreeGlides?: string[];
    /** The longest of those glides, in milliseconds. */
    taskTreeLongestGlide?: number;
    /** What `watchFrames` saw in the frames since the page opened. */
    taskTreeFrames?: { mostGhosts: number; seeThroughGlides: number };
    /** What `watchMoves` counted since it started; `on` until it stops. */
    taskTreeMoves?: { ghostMoves: number; frames: number; on: boolean };
    /** What `recordDragTiming` saw while `on`. */
    taskTreeTiming?: DragTiming;
  }
}

/**
 * Each pointer move, with how long the page took to handle it, and each
 * frame, with the row the first ghost shows under and how many rows glide.
 * Times are `performance.now()` milliseconds.
 */
type DragTiming = {
  moves: { at: number; work: number }[];
  frames: { at: number; ghostUnder: string | null; gliding: number }[];
  on: boolean;
};

/**
 * Times a drag from the page's side: when each pointer move came, how long
 * the page took to handle it, and what each frame showed. Call it before the
 * page opens, so its move listener runs before the drag's. Recording starts
 * when `window.taskTreeTiming.on` is set.
 */
async function recordDragTiming(page: Page) {
  await page.addInitScript(() => {
    const timing: DragTiming = { moves: [], frames: [], on: false };
    window.taskTreeTiming = timing;
    let handlingSince = 0;
    window.addEventListener(
      'mousemove',
      () => {
        handlingSince = performance.now();
      },
      true
    );
    // After every other listener: the drag has handled the move.
    window.addEventListener('mousemove', (event) => {
      if (!timing.on) return;
      timing.moves.push({
        at: event.timeStamp,
        work: performance.now() - handlingSince,
      });
    });
    const look = () => {
      if (timing.on) {
        const shown = [
          ...document.querySelectorAll<HTMLElement>(
            '[role="row"][id*="-row:"], [data-task-drop-ghost]'
          ),
        ];
        const ghostAt = shown.findIndex((row) => row.dataset.taskDropGhost);
        timing.frames.push({
          // When this frame's callbacks run: after the input of the frame.
          at: performance.now(),
          ghostUnder:
            ghostAt > 0 ? shown[ghostAt - 1].id.split('-row:')[1] : null,
          gliding: document.querySelectorAll('[data-flip-gliding]').length,
        });
      }
      requestAnimationFrame(look);
    };
    requestAnimationFrame(look);
  });
}

const median = (values: number[]) => {
  if (values.length === 0) return Number.NaN;
  const sorted = values.toSorted((a, b) => a - b);
  return sorted[Math.floor(sorted.length / 2)];
};

/**
 * Moves the held task up onto each of `targets`, one move per row, waiting
 * `msPerRow` between moves, in indent column 8. Returns, for the moves, how
 * long the ghost took to show under each target (`ghostMs`, median of the
 * targets it reached), how many targets it reached before the next move,
 * how long the rows took to stop gliding after the last move, and the
 * page's work per move.
 */
async function timeDrag(page: Page, targets: string[], msPerRow: number) {
  const { x, width } = await indentColumn(page);
  const pointerX = x + width * 8.5;
  // Moving up, each target is above the ghost, so the ghost never moves it.
  const centers = await Promise.all(
    targets.map(async (taskId) => {
      const box = await taskRow(page, taskId).boundingBox();
      if (!box) throw new Error(`No row for ${taskId}`);
      return box.y + box.height / 2;
    })
  );
  await page.evaluate(() => {
    if (window.taskTreeTiming) window.taskTreeTiming.on = true;
  });
  for (const y of centers) {
    await page.mouse.move(pointerX, y);
    if (msPerRow > 0) await page.waitForTimeout(msPerRow);
  }
  // The pointer rests on the last target: its ghost shows, and rows stop.
  await expect
    .poll(async () => {
      const shown = await rowsAndGhosts(page);
      return shown[shown.indexOf('ghost of child-one') - 1];
    })
    .toBe(targets.at(-1));
  await glidesEnd(page);
  await page.waitForTimeout(50);
  const timing = await page.evaluate(() => {
    const seen = window.taskTreeTiming;
    if (!seen) throw new Error('recordDragTiming did not start');
    seen.on = false;
    return { moves: seen.moves.splice(0), frames: seen.frames.splice(0) };
  });
  if (timing.moves.length !== targets.length) {
    throw new Error(
      `${targets.length} moves made, ${timing.moves.length} recorded`
    );
  }
  const ghostMs: number[] = [];
  timing.moves.forEach((move, index) => {
    const next = timing.moves[index + 1]?.at ?? Number.POSITIVE_INFINITY;
    const shown = timing.frames.find(
      (frame) =>
        frame.at >= move.at &&
        frame.at < next &&
        frame.ghostUnder === targets[index]
    );
    if (shown) ghostMs.push(shown.at - move.at);
  });
  const last = timing.moves[timing.moves.length - 1];
  const lastShown = timing.frames.find(
    (frame) => frame.at >= last.at && frame.ghostUnder === targets.at(-1)
  );
  const still = timing.frames.find(
    (frame) =>
      lastShown !== undefined && frame.at >= lastShown.at && frame.gliding === 0
  );
  return {
    msPerRow,
    ghostMs: Math.round(median(ghostMs)),
    reached: ghostMs.length,
    lastGhostMs: lastShown ? Math.round(lastShown.at - last.at) : null,
    stillMs: still ? Math.round(still.at - last.at) : null,
    workMs: Number(median(timing.moves.map((move) => move.work)).toFixed(2)),
    mostWorkMs: Number(
      Math.max(...timing.moves.map((move) => move.work)).toFixed(2)
    ),
  };
}

test('drag timing: the ghost follows a slow or normal drag at once', async ({
  page,
}) => {
  await recordDragTiming(page);
  await openFixture(page, '?layout=tree&more=8');
  await expect.poll(() => taskRows(page)).toHaveLength(13);
  const UP = [
    'more-7',
    'more-6',
    'more-5',
    'more-4',
    'more-3',
    'more-2',
    'more-1',
    'orphan',
  ];

  const results = [];
  for (const msPerRow of [250, 80, 16]) {
    await startDrag(page, 'child-one');
    await restUnder(page, 'more-8');
    results.push(await timeDrag(page, UP, msPerRow));
    await page.keyboard.press('Escape');
    await expect(dropLine(page)).toHaveCount(0);
    await page.mouse.up();
  }
  console.table(results);
  const [slow, normal] = results;
  // A ghost that waited for the pointer to rest took 120ms or more, and at
  // 80ms a row it showed only where the drag stopped.
  expect(slow.reached).toBe(UP.length);
  expect(slow.ghostMs).toBeLessThan(80);
  expect(normal.reached).toBeGreaterThan(UP.length / 2);
  expect(normal.ghostMs).toBeLessThan(80);
});

/**
 * Notes each glide the list starts, as `<FLIP key> from <x>,<y>`: how far
 * from its place the element starts. Call it before the page opens.
 */
async function recordGlides(page: Page) {
  await page.addInitScript(() => {
    const glides: string[] = [];
    window.taskTreeGlides = glides;
    const animate = Element.prototype.animate;
    Element.prototype.animate = function (keyframes, options) {
      const key = this instanceof HTMLElement ? this.dataset.flipKey : '';
      const from = Array.isArray(keyframes) ? keyframes[0]?.transform : '';
      const offset = /translate\((-?[\d.]+)px, (-?[\d.]+)px\)/.exec(
        String(from)
      );
      if (key && offset) {
        const duration =
          typeof options === 'number' ? options : Number(options?.duration);
        window.taskTreeLongestGlide = Math.max(
          window.taskTreeLongestGlide ?? 0,
          duration
        );
        glides.push(
          `${key} from ${Math.round(Number(offset[1]))},${Math.round(Number(offset[2]))}`
        );
      }
      return animate.call(this, keyframes, options);
    };
  });
}
/** The glides started since the last call. */
const glides = (page: Page) =>
  page.evaluate(() => window.taskTreeGlides?.splice(0) ?? []);

/**
 * Looks at the list in every frame the page draws: how many ghost rows show
 * at once, and whether a gliding row lets the row under it show through.
 * Call it before the page opens.
 */
async function watchFrames(page: Page) {
  await page.addInitScript(() => {
    const frames = { mostGhosts: 0, seeThroughGlides: 0 };
    window.taskTreeFrames = frames;
    const look = () => {
      frames.mostGhosts = Math.max(
        frames.mostGhosts,
        document.querySelectorAll('[data-task-drop-ghost]').length
      );
      const rows = '[role="row"], [data-task-drop-ghost]';
      for (const row of document.querySelectorAll(rows)) {
        // A glide is started by script. A hover color is a CSS transition.
        const glides = row
          .getAnimations()
          .some((animation) => !(animation instanceof CSSTransition));
        const { backgroundColor } = getComputedStyle(row);
        if (glides && backgroundColor === 'rgba(0, 0, 0, 0)') {
          frames.seeThroughGlides++;
        }
      }
      requestAnimationFrame(look);
    };
    requestAnimationFrame(look);
  });
}

test('a drag in the tree shows a ghost under the row the pointer is on, with a line at the depth the pointer picks', async ({
  page,
}) => {
  await openFixture(page, '?layout=tree');
  await expect.poll(() => taskRows(page)).toEqual(TREE_ROWS);
  const { width: step } = await indentColumn(page);
  const TASKS = ['parent', 'child-two', 'child-one', 'grandchild', 'orphan'];

  // Held over its own row: the drop changes nothing, and no ghost shows.
  await startDrag(page, 'grandchild');
  await expect(dropLine(page)).toHaveAttribute('data-task-drop-line', 'stays');
  expect(await rowsAndGhosts(page)).toEqual(TASKS);
  const ownDepthLeft = await dropLineLeft(page);
  const stays = await dropLine(page).evaluate(
    (line) => getComputedStyle(line).backgroundColor
  );

  // One column left: a subtask of `parent`. The ghost shows right under the
  // row the pointer is on, not where the sort will put the task.
  await dragTo(page, 'grandchild', 1);
  await expect(dropLine(page)).toHaveAttribute('data-task-drop-line', 'moves');
  const underParentsRows = [
    ...TASKS.slice(0, 4),
    'ghost of grandchild',
    'orphan',
  ];
  expect(await rowsAndGhosts(page)).toEqual(underParentsRows);
  await expect.poll(() => dropLineLeft(page)).toBe(ownDepthLeft - step);
  await expect(dropLine(page)).not.toHaveCSS('background-color', stays);

  // The first column, on any row: a top-level task. It is less deep than
  // the rows under `child-two`, so the ghost shows after them.
  await dragTo(page, 'child-two', 0);
  // A top-level task without subtasks has no toggle, so its Priority and its
  // line are one step further left than the column. The line slides there, so
  // its place is read once it has arrived.
  await expect.poll(() => dropLineLeft(page)).toBe(ownDepthLeft - 3 * step);
  expect(await rowsAndGhosts(page)).toEqual(underParentsRows);

  // Right of every column on a row: a subtask of that row's task.
  await dragTo(page, 'child-two', 8);
  await expect
    .poll(() => rowsAndGhosts(page))
    .toEqual(['parent', 'child-two', 'ghost of grandchild', ...TASKS.slice(2)]);
  await expect.poll(() => dropLineLeft(page)).toBe(ownDepthLeft);

  await page.keyboard.press('Escape');
  await expect(dropLine(page)).toHaveCount(0);
  expect(await rowsAndGhosts(page)).toEqual(TASKS);
});

test('a subtask dropped in the first indent column becomes a top-level task', async ({
  page,
}) => {
  await openFixture(page, '?layout=tree');
  await expect.poll(() => taskRows(page)).toEqual(TREE_ROWS);
  const saves: unknown[] = [];
  page.on('request', (request) => {
    const body = request.postDataJSON();
    if (body?.operationName === 'SetEntityProperty') {
      saves.push(body.variables.input);
    }
  });

  await startDrag(page, 'grandchild');
  await dragTo(page, 'child-two', 0);
  await expect(dropLine(page)).toHaveAttribute('data-task-drop-line', 'moves');
  expect(await rowsAndGhosts(page)).toEqual([
    'parent',
    'child-two',
    'child-one',
    'grandchild',
    'ghost of grandchild',
    'orphan',
  ]);
  await page.mouse.up();

  // The save clears the task's Parent task.
  await expect
    .poll(() => saves)
    .toEqual([
      expect.objectContaining({ entityId: 'grandchild', value: null }),
    ]);
  await expect(dropLine(page)).toHaveCount(0);
  // The list shows it at the top level. The sort order puts it first,
  // although its ghost showed under the rows of `parent`.
  await expect
    .poll(() => taskRows(page))
    .toEqual([
      'grandchild 1',
      'parent 1',
      'child-two 2',
      'child-one 2',
      'orphan 1',
    ]);
});

test("a dragged task's subtasks show under its ghost, and the drop line runs down all of them", async ({
  page,
}) => {
  await openFixture(page, '?layout=tree');
  await expect.poll(() => taskRows(page)).toEqual(TREE_ROWS);
  const { x: columnsLeft, width: step } = await indentColumn(page);
  const TASKS = ['parent', 'child-two', 'child-one', 'grandchild', 'orphan'];
  const rowBox = async (taskId: string) => {
    const box = await taskRow(page, taskId).boundingBox();
    if (!box) throw new Error(`No row for ${taskId}`);
    return box;
  };

  // Held over its own row: the gray line runs down the task and its subtask.
  await startDrag(page, 'child-one');
  await expect(dropLine(page)).toHaveCount(2);
  await expect(dropLine(page).first()).toHaveAttribute(
    'data-task-drop-line',
    'stays'
  );
  const own = await rowBox('child-one');
  const subtask = await rowBox('grandchild');
  const stays = await dropLineSpan(page);
  expect(stays.joined).toBe(true);
  expect(stays.top).toBeGreaterThan(own.y);
  expect(stays.bottom).toBeGreaterThan(subtask.y + subtask.height / 2);
  expect(stays.bottom).toBeLessThan(subtask.y + subtask.height);

  // On another task: the ghost is the task with its subtask one level
  // deeper, and one accent line runs down both at the task's new depth.
  await dragTo(page, 'orphan', 8);
  await expect
    .poll(() => rowsAndGhosts(page))
    .toEqual([...TASKS, 'ghost of child-one', 'ghost of grandchild']);
  await expect(dropLine(page)).toHaveCount(2);
  await expect(dropLine(page).first()).toHaveAttribute(
    'data-task-drop-line',
    'moves'
  );
  const moves = await dropLineSpan(page);
  expect(moves.joined).toBe(true);
  expect(moves.lefts).toHaveLength(1);
  // 0.25rem before the column of depth 1.
  expect(moves.lefts[0]).toBe(columnsLeft + step - 4);
  expect((moves.bottom ?? 0) - (moves.top ?? 0)).toBeGreaterThan(
    own.height * 1.5
  );

  await page.keyboard.press('Escape');
  await expect(dropLine(page)).toHaveCount(0);
});

test('the ghost glides to its next place, and a dropped task glides from its ghost to where it lands', async ({
  page,
}) => {
  await recordGlides(page);
  await openFixture(page, '?layout=tree');
  await expect.poll(() => taskRows(page)).toEqual(TREE_ROWS);
  const { width: step } = await indentColumn(page);
  const rowHeight =
    ((await taskRow(page, 'child-two').boundingBox())?.y ?? 0) -
    ((await taskRow(page, 'parent').boundingBox())?.y ?? 0);
  const GHOST = 'task-drop-ghost:child-one';

  await startDrag(page, 'child-one');
  await dragTo(page, 'orphan', 8);
  await expect
    .poll(() => rowsAndGhosts(page))
    .toEqual([
      'parent',
      'child-two',
      'child-one',
      'grandchild',
      'orphan',
      'ghost of child-one',
      'ghost of grandchild',
    ]);
  await glides(page);

  // One column left on the same row: the ghost stays on its row and its
  // content slides out one indent step.
  await dragTo(page, 'orphan', 0, 1);
  await expect
    .poll(() => glides(page))
    .toEqual(
      expect.arrayContaining([
        `${GHOST}:content from ${step},0`,
        `task-drop-ghost:grandchild:content from ${step},0`,
      ])
    );

  // Onto a task three rows up: the ghost glides up from where it was.
  await dragTo(page, 'child-two', 8, 1);
  await expect
    .poll(() => rowsAndGhosts(page))
    .toEqual([
      'parent',
      'child-two',
      'ghost of child-one',
      'ghost of grandchild',
      'child-one',
      'grandchild',
      'orphan',
    ]);
  expect(await glides(page)).toEqual(
    expect.arrayContaining([
      `${GHOST} from 0,${3 * rowHeight}`,
      `task-drop-ghost:grandchild from 0,${3 * rowHeight}`,
      // The rows the ghost pushed down glide too.
      `row:orphan from 0,${-2 * rowHeight}`,
    ])
  );

  // Dropped under `orphan`: the task's rows start where the ghost was, two
  // rows under where they land, and not at their own old place above it.
  await dragTo(page, 'orphan', 8, 1);
  await expect
    .poll(() => rowsAndGhosts(page))
    .toEqual([
      'parent',
      'child-two',
      'child-one',
      'grandchild',
      'orphan',
      'ghost of child-one',
      'ghost of grandchild',
    ]);
  // Let go once the ghost is there: a row starts from where its ghost shows.
  await glidesEnd(page);
  await glides(page);
  await page.mouse.up();
  await expect
    .poll(() => taskRows(page))
    .toEqual([
      'parent 1',
      'child-two 2',
      'orphan 1',
      'child-one 2',
      'grandchild 3',
    ]);
  expect(await glides(page)).toEqual(
    expect.arrayContaining([
      `row:child-one from 0,${2 * rowHeight}`,
      `row:grandchild from 0,${2 * rowHeight}`,
      `row:orphan from 0,${2 * rowHeight}`,
    ])
  );
});

test('a task makes room for its toggle when a drag gives it its first subtask, and takes the room back when its last one leaves', async ({
  page,
}) => {
  await recordGlides(page);
  await openFixture(page, '?layout=tree&more=1');
  await expect.poll(() => taskRows(page)).toEqual([...TREE_ROWS, 'more-1 1']);
  const { x: columnsLeft, width: step } = await indentColumn(page);
  expect(await priorityLeft(page, 'more-1')).toBe(columnsLeft - step);

  // The ghost shows under `more-1`: its content glides one step right, to
  // where it is after the drop.
  await startDrag(page, 'grandchild');
  await dragTo(page, 'more-1', 8);
  await expect
    .poll(() => glides(page))
    .toContain(`row:more-1:content from ${-step},0`);
  await glidesEnd(page);
  expect(await priorityLeft(page, 'more-1')).toBe(columnsLeft);

  // The drop leaves its content there, and `more-1` has a toggle.
  await page.mouse.up();
  await expect
    .poll(() => taskRows(page))
    .toEqual([
      'parent 1',
      'child-two 2',
      'child-one 2',
      'orphan 1',
      'more-1 1',
      'grandchild 2',
    ]);
  await expect(caret(page, 'more-1')).toHaveCount(1);
  await glidesEnd(page);
  expect((await glides(page)).join()).not.toContain('row:more-1:content');
  expect(await priorityLeft(page, 'more-1')).toBe(columnsLeft);

  // The subtask goes back. `more-1` keeps its room until the drop, then its
  // content glides back.
  await startDrag(page, 'grandchild');
  await dragTo(page, 'child-one', 8);
  await expect(dropLine(page)).toHaveAttribute('data-task-drop-line', 'moves');
  await glidesEnd(page);
  expect(await priorityLeft(page, 'more-1')).toBe(columnsLeft);
  await page.mouse.up();
  await expect.poll(() => taskRows(page)).toEqual([...TREE_ROWS, 'more-1 1']);
  await expect
    .poll(() => glides(page))
    .toContain(`row:more-1:content from ${step},0`);
  await expect(caret(page, 'more-1')).toHaveCount(0);
  await glidesEnd(page);
  expect(await priorityLeft(page, 'more-1')).toBe(columnsLeft - step);
});

test('fast moves over many rows keep one ghost under the pointer, and gliding rows never show through each other', async ({
  page,
}) => {
  await recordGlides(page);
  await watchFrames(page);
  await openFixture(page, '?layout=tree&more=8');
  await expect.poll(() => taskRows(page)).toHaveLength(13);
  const { x: columnsLeft, width: step } = await indentColumn(page);
  const first = await taskRow(page, 'parent').boundingBox();
  const last = await taskRow(page, 'more-8').boundingBox();
  if (!first || !last) throw new Error('The list has no rows');

  // A task with a subtask, down and up the list twice, a few pixels at a
  // time, with no wait for a glide to end.
  await startDrag(page, 'child-one');
  const pointerX = columnsLeft + step * 8;
  for (let pass = 0; pass < 2; pass++) {
    await page.mouse.move(pointerX, last.y + last.height, { steps: 40 });
    await page.mouse.move(pointerX, first.y, { steps: 40 });
  }
  await dragTo(page, 'more-3', 8);

  await expect
    .poll(() => rowsAndGhosts(page))
    .toEqual([
      'parent',
      'child-two',
      'child-one',
      'grandchild',
      'orphan',
      'more-1',
      'more-2',
      'more-3',
      'ghost of child-one',
      'ghost of grandchild',
      'more-4',
      'more-5',
      'more-6',
      'more-7',
      'more-8',
    ]);
  await glidesEnd(page);
  await expect(page.locator('[data-flip-gliding]')).toHaveCount(0);
  expect(await page.evaluate(() => window.taskTreeFrames)).toEqual({
    mostGhosts: 2,
    seeThroughGlides: 0,
  });
  // Short enough to keep up with the pointer.
  expect(
    await page.evaluate(() => window.taskTreeLongestGlide)
  ).toBeLessThanOrEqual(80);

  await page.keyboard.press('Escape');
  await expect(dropLine(page)).toHaveCount(0);
});

/**
 * Notes, in every frame, where the ghosts are in the list and how deep.
 * Returns a function that stops and gives how many times that changed. The
 * rows make room for the ghosts, so they move only when it changes.
 */
async function watchMoves(page: Page) {
  await page.evaluate(() => {
    const seen = { ghostMoves: 0, frames: 0, on: true };
    window.taskTreeMoves = seen;
    let ghosts = '';
    /** Where an element's place starts. A glide does not change it. */
    const placeLeft = (element: Element | null): number =>
      element instanceof HTMLElement
        ? element.offsetLeft + placeLeft(element.offsetParent)
        : 0;
    const look = () => {
      if (!seen.on) return;
      const shown = [
        ...document.querySelectorAll<HTMLElement>(
          '[role="row"][id*="-row:"], [data-task-drop-ghost]'
        ),
      ];
      const nowGhosts = shown
        .map((row, index) =>
          row.dataset.taskDropGhost
            ? `${index}:${placeLeft(row.querySelector('[data-task-drop-line]'))}`
            : ''
        )
        .join(',');
      if (seen.frames > 0 && nowGhosts !== ghosts) seen.ghostMoves++;
      ghosts = nowGhosts;
      seen.frames++;
      requestAnimationFrame(look);
    };
    requestAnimationFrame(look);
  });
  return () =>
    page.evaluate(() => {
      const seen = window.taskTreeMoves;
      if (!seen) throw new Error('watchMoves did not start');
      seen.on = false;
      return seen;
    });
}

test('a fast drag across rows and indent columns moves no row until the pointer slows, then shows the ghost there', async ({
  page,
}) => {
  await recordGlides(page);
  await openFixture(page, '?layout=tree&more=8');
  await expect.poll(() => taskRows(page)).toHaveLength(13);
  const { x: columnsLeft, width: step } = await indentColumn(page);
  const centers = await page
    .locator('[role="row"][id*="-row:"]')
    .evaluateAll((rows) =>
      rows.map((row) => {
        const { top, height } = row.getBoundingClientRect();
        return top + height / 2;
      })
    );

  await startDrag(page, 'child-one');
  await glidesEnd(page);
  await glides(page);
  const stop = await watchMoves(page);
  // Down and up the list twice, one row per move, each move in another of
  // the first three indent columns.
  let move = 0;
  for (let pass = 0; pass < 2; pass++) {
    for (const y of [...centers, ...centers.toReversed()]) {
      await page.mouse.move(columnsLeft + step * ((move++ % 3) + 0.5), y);
    }
  }
  const moves = await stop();
  // The first drop shows at once, and the last when the pointer stops. A slow
  // frame on a busy machine may end a hold between. Without a hold, the same
  // sweep moves the ghost 45 times.
  expect(moves.ghostMoves).toBeLessThanOrEqual(6);

  // At rest, the ghost shows under the row the pointer is on.
  await dragTo(page, 'more-3', 8);
  await expect
    .poll(() => rowsAndGhosts(page))
    .toEqual([
      'parent',
      'child-two',
      'child-one',
      'grandchild',
      'orphan',
      'more-1',
      'more-2',
      'more-3',
      'ghost of child-one',
      'ghost of grandchild',
      'more-4',
      'more-5',
      'more-6',
      'more-7',
      'more-8',
    ]);

  await page.keyboard.press('Escape');
  await expect(dropLine(page)).toHaveCount(0);
});

test('a release before the ghost catches up drops the task where the pointer is', async ({
  page,
}) => {
  await openFixture(page, '?layout=tree&more=8');
  await expect.poll(() => taskRows(page)).toHaveLength(13);
  const saves: unknown[] = [];
  page.on('request', (request) => {
    const body = request.postDataJSON();
    if (body?.operationName === 'SetEntityProperty') {
      saves.push(body.variables.input);
    }
  });

  // The ghost rests under `more-8`, as its subtask.
  await startDrag(page, 'grandchild');
  await restUnder(page, 'more-8');

  // A fast sweep up to the first column of `child-two`, let go at once, so
  // the rows are still held: a top-level task, not a subtask of `more-8`
  // where the ghost still is.
  const { x: columnsLeft, width: step } = await indentColumn(page);
  const to = await taskRow(page, 'child-two').boundingBox();
  if (!to) throw new Error('The list has no `child-two` row');
  await page.mouse.move(columnsLeft + step / 2, to.y + to.height / 2, {
    steps: 8,
  });
  await page.mouse.up();
  await expect
    .poll(() => saves)
    .toEqual([
      expect.objectContaining({ entityId: 'grandchild', value: null }),
    ]);
  await expect
    .poll(async () => (await taskRows(page)).slice(0, 5))
    .toEqual([
      'grandchild 1',
      'parent 1',
      'child-two 2',
      'child-one 2',
      'orphan 1',
    ]);
});

test('nothing glides for a person who prefers reduced motion', async ({
  page,
}) => {
  await recordGlides(page);
  await page.emulateMedia({ reducedMotion: 'reduce' });
  await openFixture(page, '?layout=tree');
  await expect.poll(() => taskRows(page)).toEqual(TREE_ROWS);

  await startDrag(page, 'child-one');
  await dragTo(page, 'orphan', 8);
  await dragTo(page, 'orphan', 0, 1);
  await dragTo(page, 'orphan', 8, 1);
  await page.mouse.up();

  await expect
    .poll(() => taskRows(page))
    .toEqual([
      'parent 1',
      'child-two 2',
      'orphan 1',
      'child-one 2',
      'grandchild 3',
    ]);
  expect(await glides(page)).toEqual([]);
});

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

test('only a top-level task with subtasks is moved right by its toggle, and the subtasks of one parent line up', async ({
  page,
}) => {
  await openFixture(page, '?layout=tree');
  await expect.poll(() => taskRows(page)).toEqual(TREE_ROWS);
  const { x: columnsLeft, width: step } = await indentColumn(page);

  // A top-level task's Priority is in the first indent column, after its
  // toggle. Without subtasks it has no toggle and starts one step before.
  expect(await priorityLeft(page, 'parent')).toBe(columnsLeft);
  expect(await priorityLeft(page, 'orphan')).toBe(columnsLeft - step);
  // Each level is one column further, with or without subtasks.
  expect(await priorityLeft(page, 'child-one')).toBe(columnsLeft + step);
  expect(await priorityLeft(page, 'child-two')).toBe(columnsLeft + step);
  expect(await priorityLeft(page, 'grandchild')).toBe(columnsLeft + 2 * step);
  // So are the names.
  expect(await nameLeft(page, 'orphan')).toBe(
    (await nameLeft(page, 'parent')) - step
  );
  expect(await nameLeft(page, 'child-two')).toBe(
    await nameLeft(page, 'child-one')
  );

  // A collapsed task keeps its toggle, so it stays where it is.
  await caret(page, 'parent').click();
  await expect.poll(() => taskRows(page)).toEqual(PARENT_COLLAPSED_ROWS);
  expect(await priorityLeft(page, 'parent')).toBe(columnsLeft);
});

test('the tree puts a toggle between the checkbox and Priority of a task with subtasks, and leaves a top-level task without any as in the list', async ({
  page,
}) => {
  await openFixture(page);
  await expect.poll(() => taskRows(page)).toEqual(LIST_ROWS);
  const checkboxLeftInList = await checkboxLeft(page, 'orphan');
  const priorityLeftInList = await priorityLeft(page, 'orphan');
  const statusLeftInList = await statusLeft(page, 'orphan');
  const dueDateLeftInList = await dueDateLeft(page, 'orphan');

  await layoutButton(page, 'Tree').click();
  await expect.poll(() => taskRows(page)).toEqual(TREE_ROWS);
  const { width: step } = await indentColumn(page);
  // The toggle takes one step, and only a task with subtasks has one.
  expect(await priorityLeft(page, 'parent')).toBe(priorityLeftInList + step);
  expect(await priorityLeft(page, 'orphan')).toBe(priorityLeftInList);
  for (const task of ['parent', 'child-one', 'grandchild', 'orphan']) {
    // At every level the status icon is as close to Priority as in the list.
    expect(
      (await statusLeft(page, task)) - (await priorityLeft(page, task))
    ).toBe(statusLeftInList - priorityLeftInList);
    // The checkbox stays in its column and the cells after the name stay
    // under the column headers.
    expect(await checkboxLeft(page, task)).toBe(checkboxLeftInList);
    expect(await dueDateLeft(page, task)).toBe(dueDateLeftInList);
  }
});

test('a caret shows on the row under the pointer or with the keyboard focus, just before its Priority', async ({
  page,
}) => {
  await openFixture(page, '?layout=tree');
  await expect.poll(() => taskRows(page)).toEqual(TREE_ROWS);
  const { width: step } = await indentColumn(page);
  const shown = { parent: '1', childOne: '0' };
  const hidden = { parent: '0', childOne: '0' };
  /** '1' while a caret shows, '0' while it or its container is see-through. */
  const shows = (task: string) =>
    caret(page, task).evaluate((button) =>
      button.checkVisibility({ opacityProperty: true }) ? '1' : '0'
    );
  const carets = async () => ({
    parent: await shows('parent'),
    childOne: await shows('child-one'),
  });
  /** A task's caret and its Priority control, both on the page. */
  const caretAndPriority = async (task: string) => {
    const caretBox = await caret(page, task).boundingBox();
    const priority = await taskRow(page, task)
      .getByLabel('Change priority')
      .boundingBox();
    if (!caretBox || !priority) throw new Error(`No caret on ${task}`);
    return { caret: caretBox, priority };
  };

  // The pointer on a row without subtasks: no caret shows.
  await taskRow(page, 'orphan').hover();
  await expect.poll(carets).toEqual(hidden);

  // On a row with subtasks: only that row's caret. It is as large as the
  // Priority control and sits one step before it.
  await taskRow(page, 'child-one').hover();
  await expect.poll(carets).toEqual({ parent: '0', childOne: '1' });
  for (const task of ['child-one', 'parent']) {
    const { caret: caretBox, priority } = await caretAndPriority(task);
    expect(caretBox.width).toBe(priority.width);
    expect(caretBox.y).toBe(priority.y);
    expect(caretBox.x).toBe(priority.x - step);
    expect(caretBox.x + caretBox.width).toBeLessThanOrEqual(priority.x);
  }

  // The caret is a ghost button on an opaque container, so the thread line
  // under a subtask's caret does not show through it. The container paints
  // the hovered row's fill over the panel, so it has the row's color.
  await page.getByText('child-one', { exact: true }).hover();
  const fills = await caret(page, 'child-one').evaluate((button) => {
    const container = getComputedStyle(button.parentElement as Element);
    const row = button.closest('[data-fill]');
    return {
      container: container.backgroundColor,
      containerTint: container.getPropertyValue('--task-row-fill'),
      row: row ? getComputedStyle(row).backgroundColor : undefined,
      button: getComputedStyle(button).backgroundColor,
    };
  });
  expect(fills.container).not.toMatch(/rgba\(.*, 0\)|transparent|\/ 0\)/);
  expect(fills.container).toMatch(/^rgb\(|^oklch\([^/]*\)$|^#/);
  expect(fills.containerTint).not.toBe('rgba(0, 0, 0, 0)');
  expect(fills.containerTint).toBe(fills.row);
  expect(fills.button).toBe('rgba(0, 0, 0, 0)');

  // A top-level task's caret has its own room after the checkbox column, so
  // the checkbox shows beside it.
  const checkbox = taskRow(page, 'parent').getByRole('checkbox');
  await checkbox.hover();
  await expect.poll(carets).toEqual(shown);
  await expect
    .poll(() =>
      checkbox.evaluate((box) => box.checkVisibility({ opacityProperty: true }))
    )
    .toBe(true);
  const checkboxBox = await checkbox.boundingBox();
  const parentCaret = await caret(page, 'parent').boundingBox();
  if (!checkboxBox || !parentCaret) throw new Error('No checkbox or caret');
  expect(parentCaret.x).toBeGreaterThanOrEqual(
    checkboxBox.x + checkboxBox.width
  );

  // A click on it hides and shows the subtasks, and leaves the list's focus
  // on the row.
  await caret(page, 'child-one').click();
  await expect
    .poll(() => taskRows(page))
    .toEqual(TREE_ROWS.filter((row) => row !== 'grandchild 3'));
  await caret(page, 'child-one').click();
  await expect.poll(() => taskRows(page)).toEqual(TREE_ROWS);

  // The pointer leaves the list. The arrow keys move the focus to `parent`,
  // and its caret shows.
  await layoutButton(page, 'Tree').hover();
  await page.keyboard.press('ArrowUp');
  await page.keyboard.press('ArrowUp');
  await expect.poll(carets).toEqual(shown);

  // The keys collapse and expand the focused task, and its caret says which.
  await page.keyboard.press('ArrowLeft');
  await expect.poll(() => taskRows(page)).toEqual(PARENT_COLLAPSED_ROWS);
  await expect(caret(page, 'parent')).toHaveAttribute('aria-expanded', 'false');
  await expect(caret(page, 'parent')).toHaveCSS('opacity', '1');
  await page.keyboard.press('ArrowRight');
  await expect.poll(() => taskRows(page)).toEqual(TREE_ROWS);
  await expect(caret(page, 'parent')).toHaveAttribute('aria-expanded', 'true');

  // The focus on a row without subtasks: no caret shows, and the keys still
  // work on the rows that have one.
  await page.keyboard.press('ArrowDown');
  await expect.poll(carets).toEqual(hidden);
  await page.keyboard.press('ArrowUp');
  await page.keyboard.press('ArrowLeft');
  await expect.poll(() => taskRows(page)).toEqual(PARENT_COLLAPSED_ROWS);
});

test('without the flag there is no Tree button, and a stored Tree layout shows the list', async ({
  page,
}) => {
  await openFixture(page, '?layout=tree', { 'enable-task-tree': false });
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

/** Where a column's cell is in each task row: its left edge and its width. */
const columnCells = (page: Page, column: string) =>
  page
    .locator(`[role="row"][id*="-row:"] [data-column="${column}"]`)
    .evaluateAll((cells) =>
      cells.map((cell) => {
        const box = cell.getBoundingClientRect();
        return { left: Math.round(box.left), width: Math.round(box.width) };
      })
    );

// A person with the task columns flag. The fixture's default layout is the
// list, which needs no other flag.
const TASK_COLUMNS_ON = { 'enable-task-columns': true };

/** The right edge of the Due date column's resize handle. */
async function dueDateHandleRight(page: Page) {
  const box = await page
    .getByRole('separator', { name: 'Resize Due date' })
    .boundingBox();
  if (!box) throw new Error('The Due date header has no resize handle');
  return Math.round(box.x + box.width);
}

/** The title's cell in each task row: its left edge and its width. */
const titleCells = (page: Page) => columnCells(page, 'content');

test('dragging the edge of the Due date header resizes the column in every row, with the edge under the pointer, and moves only the columns after it', async ({
  page,
}) => {
  await openFixture(page, '', TASK_COLUMNS_ON);
  await expect.poll(() => taskRows(page)).toEqual(LIST_ROWS);
  const dueDateBefore = await columnCells(page, 'dueDate');
  const assigneesBefore = await columnCells(page, 'assignees');
  const createdByBefore = await columnCells(page, 'createdBy');
  const titleBefore = await titleCells(page);
  const handle = page.getByRole('separator', { name: 'Resize Due date' });
  const edge = await handle.boundingBox();
  if (!edge) throw new Error('The Due date header has no resize handle');
  // The title's handle and every column's take the pointer: none is cut off
  // by its header.
  expect(
    await page.getByRole('separator').evaluateAll((handles) =>
      handles.map((each) => {
        const box = each.getBoundingClientRect();
        const hit = document.elementFromPoint(
          box.left + box.width / 2,
          box.top + box.height / 2
        );
        return hit === each ? 'takes the pointer' : each.ariaLabel;
      })
    )
  ).toEqual(Array(6).fill('takes the pointer'));
  // The handle is on the column's right edge.
  const endsAt = Math.round(edge.x + edge.width);
  const dueDateRight = dueDateBefore[0].left + dueDateBefore[0].width;
  expect(Math.abs(endsAt - dueDateRight)).toBeLessThan(12);
  /** Each column after Due date, moved right by `by`. */
  const shifted = (cells: typeof dueDateBefore, by: number) =>
    cells.map((cell) => ({ ...cell, left: cell.left + by }));
  const widened = (by: number) =>
    dueDateBefore.map((cell) => ({ ...cell, width: cell.width + by }));

  await page.mouse.move(edge.x + 3, edge.y + edge.height / 2);
  await page.mouse.down();
  await page.mouse.move(edge.x + 43, edge.y + 80, { steps: 8 });

  // Mid-drag every row has the new width, and the edge went right with the
  // pointer. The columns after Due date moved as far, and the title and
  // Due date's left side stayed. The list was unmodified, so this is its
  // first resize.
  await expect.poll(() => columnCells(page, 'dueDate')).toEqual(widened(40));
  expect(await dueDateHandleRight(page)).toBe(endsAt + 40);
  expect(await columnCells(page, 'assignees')).toEqual(
    shifted(assigneesBefore, 40)
  );
  expect(await columnCells(page, 'createdBy')).toEqual(
    shifted(createdByBefore, 40)
  );
  expect(await titleCells(page)).toEqual(titleBefore);

  await page.mouse.up();
  expect(await columnCells(page, 'dueDate')).toEqual(widened(40));
  expect(await columnCells(page, 'assignees')).toEqual(
    shifted(assigneesBefore, 40)
  );
  expect(await titleCells(page)).toEqual(titleBefore);

  // A drag to the left narrows the column, and the columns after it come
  // back with the edge.
  await page.mouse.move(endsAt + 37, edge.y + edge.height / 2);
  await page.mouse.down();
  await page.mouse.move(endsAt - 23, edge.y, { steps: 6 });
  await expect.poll(() => columnCells(page, 'dueDate')).toEqual(widened(-20));
  expect(await columnCells(page, 'assignees')).toEqual(
    shifted(assigneesBefore, -20)
  );
  expect(await titleCells(page)).toEqual(titleBefore);
  await page.mouse.up();

  // Escape puts a second drag back. Right on the handle makes the column
  // 8px wider, and Left makes it 8px narrower again.
  await page.mouse.move(endsAt - 23, edge.y + edge.height / 2);
  await page.mouse.down();
  await page.mouse.move(endsAt + 20, edge.y, { steps: 4 });
  await page.keyboard.press('Escape');
  await page.mouse.up();
  expect(await columnCells(page, 'dueDate')).toEqual(widened(-20));
  const reported = Number(await handle.getAttribute('aria-valuenow'));
  await handle.press('ArrowRight');
  await expect(handle).toHaveAttribute('aria-valuenow', String(reported + 8));
  await expect.poll(() => dueDateHandleRight(page)).toBe(endsAt - 12);
  await handle.press('ArrowLeft');
  await expect(handle).toHaveAttribute('aria-valuenow', String(reported));
  await expect.poll(() => dueDateHandleRight(page)).toBe(endsAt - 20);
  expect(await titleCells(page)).toEqual(titleBefore);

  // A double-click gives the column its default width.
  await handle.dblclick();
  await expect(handle).toHaveAttribute('aria-valuenow', '144');
});

/** The columns of the header and of each task row, as they are on screen left to right. */
const columnOrders = (page: Page) =>
  page.locator('[role="row"]:has([data-column])').evaluateAll((rows) =>
    rows.map((row) =>
      Array.from(row.querySelectorAll<HTMLElement>('[data-column]'))
        .sort(
          (a, b) =>
            a.getBoundingClientRect().left - b.getBoundingClientRect().left
        )
        .map((cell) => cell.dataset.column)
    )
  );

test('dragging the Assignees header before Due date moves the column in the header and in every row', async ({
  page,
}) => {
  await openFixture(page, '', TASK_COLUMNS_ON);
  await expect.poll(() => taskRows(page)).toEqual(LIST_ROWS);
  const assignees = await page
    .getByRole('columnheader', { name: 'Assignees' })
    .boundingBox();
  const dueDate = await page
    .getByRole('columnheader', { name: 'Due date' })
    .boundingBox();
  if (!assignees || !dueDate) throw new Error('A column header is missing');
  const middle = dueDate.y + dueDate.height / 2;

  await page.mouse.move(assignees.x + assignees.width / 2, middle);
  await page.mouse.down();
  await page.mouse.move(dueDate.x + 10, middle, { steps: 8 });

  // The line shows the landing place: in the 8px gap that the Due date
  // column starts with, down the header and the rows.
  const line = await page
    .locator('[data-drop-target="dueDate"][data-drop-edge="before"]')
    .boundingBox();
  if (!line) throw new Error('No insertion line');
  expect(Math.round(line.x + line.width / 2)).toBe(Math.round(dueDate.x + 4));
  expect(line.height).toBeGreaterThan(5 * 44);

  await page.mouse.up();
  const moved = [
    'indicator',
    'content',
    'assignees',
    'dueDate',
    'initiative',
    'timestamp',
    'createdBy',
  ];
  // The header, then the five task rows.
  await expect
    .poll(() => columnOrders(page))
    .toEqual(Array.from({ length: 6 }, () => moved));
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
