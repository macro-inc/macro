import type {
  EntityData,
  TaskEntityWithProperties,
} from '@entity/types/entity';
import { SYSTEM_PROPERTY_IDS } from '@property/identifiers';
import { describe, expect, it } from 'vitest';
import { boardEntity, boardProperty } from '../tests/task-board-fixture';
import {
  type TaskDropRow,
  taskDropColumn,
  taskDropLines,
  taskDropPlace,
  taskGhosts,
  tasksToReparent,
} from './task-reparent';

function task(id: string, parentId?: string): TaskEntityWithProperties {
  if (!parentId) return boardEntity(id);
  return boardEntity(id, [
    boardProperty(SYSTEM_PROPERTY_IDS.PARENT_TASK, {
      type: 'EntityReference',
      value: [{ entity_id: parentId, entity_type: 'TASK' }],
    }),
  ]);
}

describe('tasksToReparent', () => {
  const root = task('root');
  const child = task('child', 'root');
  const grandchild = task('grandchild', 'child');
  const other = task('other');
  const loaded = new Map([
    ['root', root],
    ['child', child],
    ['grandchild', grandchild],
    ['other', other],
  ]);

  it('moves a top-level task and a task under another parent', () => {
    expect(tasksToReparent([other], 'root', loaded)).toEqual([other]);
    expect(tasksToReparent([grandchild], 'other', loaded)).toEqual([
      grandchild,
    ]);
    expect(tasksToReparent([grandchild], 'root', loaded)).toEqual([grandchild]);
  });

  it('moves nothing when a task is dropped on itself', () => {
    expect(tasksToReparent([other], 'other', loaded)).toEqual([]);
  });

  it('moves nothing when a parent is dropped on its child or its grandchild', () => {
    expect(tasksToReparent([root], 'child', loaded)).toEqual([]);
    expect(tasksToReparent([root], 'grandchild', loaded)).toEqual([]);
  });

  it('leaves out a task that is already under the target', () => {
    expect(tasksToReparent([child], 'root', loaded)).toEqual([]);
    expect(tasksToReparent([child, other], 'root', loaded)).toEqual([other]);
  });

  it('moves nothing when one task of the selection would make a loop', () => {
    expect(tasksToReparent([other, root], 'grandchild', loaded)).toEqual([]);
    expect(tasksToReparent([other, child], 'child', loaded)).toEqual([]);
  });

  it('moves only the top task of a dragged subtree, so its subtasks stay under it', () => {
    expect(tasksToReparent([child, grandchild], 'other', loaded)).toEqual([
      child,
    ]);
    expect(tasksToReparent([grandchild, root], 'other', loaded)).toEqual([
      root,
    ]);
    // Two dragged tasks under one parent that is not dragged both move.
    const sibling = task('sibling', 'root');
    const withSibling = new Map([...loaded, ['sibling', sibling]]);
    expect(tasksToReparent([child, sibling], 'other', withSibling)).toEqual([
      child,
      sibling,
    ]);
  });

  it('moves a subtask to the top level, and leaves a top-level task there', () => {
    expect(tasksToReparent([child], undefined, loaded)).toEqual([child]);
    expect(tasksToReparent([other], undefined, loaded)).toEqual([]);
    expect(tasksToReparent([grandchild, other], undefined, loaded)).toEqual([
      grandchild,
    ]);
    // A dragged subtree keeps its shape: only its top task moves out.
    expect(tasksToReparent([child, grandchild], undefined, loaded)).toEqual([
      child,
    ]);
  });

  it('leaves out an entity that is not a task', () => {
    const note: EntityData = {
      type: 'document',
      id: 'note',
      name: 'note',
      ownerId: 'viewer',
      fileType: 'md',
    };
    expect(tasksToReparent([note, other], 'root', loaded)).toEqual([other]);
  });

  it('moves a task once when the selection holds it twice', () => {
    expect(tasksToReparent([other, other], 'root', loaded)).toEqual([other]);
  });

  it('ends when the stored parents already form a loop', () => {
    const first = task('first', 'second');
    const second = task('second', 'first');
    const third = task('third', 'first');
    const looped = new Map([
      ['first', first],
      ['second', second],
      ['third', third],
      ['other', other],
    ]);
    expect(tasksToReparent([other], 'third', looped)).toEqual([other]);
    expect(tasksToReparent([second], 'third', looped)).toEqual([]);
  });

  it('does not see an ancestor that is missing from the loaded tasks', () => {
    const withoutChild = new Map([
      ['root', root],
      ['grandchild', grandchild],
    ]);
    expect(tasksToReparent([root], 'grandchild', withoutChild)).toEqual([root]);
  });
});

describe('taskDropPlace', () => {
  const child = task('child', 'root');
  const other = task('other');
  const dragging = (...tasks: TaskEntityWithProperties[]) =>
    new Map(tasks.map((item) => [item.id, item]));
  const GRANDCHILD_ROW = ['root', 'child', 'grandchild'];

  it("picks the row as the parent from the column after the row's own", () => {
    expect(taskDropPlace(GRANDCHILD_ROW, 3, dragging(other))).toEqual({
      parentId: 'grandchild',
      depth: 3,
    });
    expect(taskDropPlace(GRANDCHILD_ROW, 9, dragging(other))).toEqual({
      parentId: 'grandchild',
      depth: 3,
    });
  });

  it("picks the parent of the row, or of an ancestor, in that task's column", () => {
    expect(taskDropPlace(GRANDCHILD_ROW, 2, dragging(other))).toEqual({
      parentId: 'child',
      depth: 2,
    });
    expect(taskDropPlace(GRANDCHILD_ROW, 1, dragging(other))).toEqual({
      parentId: 'root',
      depth: 1,
    });
  });

  it('picks the top level in the first column and left of it', () => {
    const topLevel = { parentId: undefined, depth: 0 };
    expect(taskDropPlace(GRANDCHILD_ROW, 0, dragging(other))).toEqual(topLevel);
    expect(taskDropPlace(GRANDCHILD_ROW, -2, dragging(child))).toEqual(
      topLevel
    );
  });

  it('keeps a dragged task under its parent on its own row and on a row under it', () => {
    const stays = { parentId: 'root', depth: 1 };
    expect(taskDropPlace(['root', 'child'], 9, dragging(child))).toEqual(stays);
    expect(taskDropPlace(GRANDCHILD_ROW, 9, dragging(child))).toEqual(stays);
  });

  it('keeps a dragged subtask whose parent has no row under that parent', () => {
    const detached = task('detached', 'elsewhere');
    expect(taskDropPlace(['detached'], 0, dragging(detached))).toEqual({
      parentId: 'elsewhere',
      depth: 0,
    });
  });
});

describe('taskDropColumn', () => {
  // Columns 40px wide from x = 100: column 1 runs from 140 to 180.
  const column = (pointerX: number, previous?: number) =>
    taskDropColumn(pointerX, 100, 40, previous);

  it('picks the column under the pointer when none was picked', () => {
    expect(column(100)).toBe(0);
    expect(column(139)).toBe(0);
    expect(column(140)).toBe(1);
    expect(column(90)).toBe(-1);
  });

  it('keeps the picked column until the pointer is a quarter column past its border', () => {
    // Column 1's borders are at 140 and 180; a quarter column is 10px.
    expect(column(131, 1)).toBe(1);
    expect(column(189, 1)).toBe(1);
    expect(column(129, 1)).toBe(0);
    expect(column(190, 1)).toBe(2);
  });

  it('does not flip between two columns while the pointer wobbles on their border', () => {
    let picked = column(141);
    const picks = [138, 142, 136, 144, 139].map((x) => {
      picked = column(x, picked);
      return picked;
    });
    expect(picks).toEqual([1, 1, 1, 1, 1]);
  });

  it('moves straight to a column far from the picked one', () => {
    expect(column(300, 1)).toBe(5);
    expect(column(100, 5)).toBe(0);
  });
});

describe('taskGhosts', () => {
  // One group: early, a > (a1 > a1x, a2), z. Then a second group with one task.
  const ROWS: (TaskDropRow | undefined)[] = [
    undefined,
    { taskId: 'early', depth: 0 },
    { taskId: 'a', depth: 0 },
    { taskId: 'a1', depth: 1 },
    { taskId: 'a1x', depth: 2 },
    { taskId: 'a2', depth: 1 },
    { taskId: 'z', depth: 0 },
    undefined,
    { taskId: 'far', depth: 0 },
  ];
  const indexOf = (taskId: string) =>
    ROWS.findIndex((row) => row?.taskId === taskId);
  /** Where the ghosts go for a drop on `hovered` at `depth`, without the rows they copy. */
  const places = (taskIds: string[], hovered: string, depth: number) =>
    taskGhosts(ROWS, taskIds, indexOf(hovered), depth).map(
      ({ taskId, index, depth }) => ({ taskId, index, depth })
    );

  it('puts the ghost of a new subtask right under the hovered row, before its other subtasks', () => {
    expect(places(['z'], 'a', 1)).toEqual([
      { taskId: 'z', index: indexOf('a1'), depth: 1 },
    ]);
    expect(places(['early'], 'z', 1)).toEqual([
      { taskId: 'early', index: indexOf('z') + 1, depth: 1 },
    ]);
  });

  it('puts a ghost at the depth of the hovered row after the rows under that row', () => {
    expect(places(['z'], 'a1', 1)).toEqual([
      { taskId: 'z', index: indexOf('a2'), depth: 1 },
    ]);
    expect(places(['z'], 'a', 0)).toEqual([
      { taskId: 'z', index: indexOf('z'), depth: 0 },
    ]);
  });

  it('puts a ghost that is less deep than the hovered row after the rows it leaves behind', () => {
    // The pointer is on `a1x`, in the first column: after all of `a`.
    expect(places(['a2'], 'a1x', 0)).toEqual([
      { taskId: 'a2', index: indexOf('z'), depth: 0 },
    ]);
    expect(places(['z'], 'a1x', 1)).toEqual([
      { taskId: 'z', index: indexOf('a2'), depth: 1 },
    ]);
  });

  it('keeps a ghost in the group of the hovered row', () => {
    const groupEnd = indexOf('z') + 1;
    expect(places(['early'], 'z', 0)).toEqual([
      { taskId: 'early', index: groupEnd, depth: 0 },
    ]);
    expect(places(['a1'], 'far', 1)).toEqual([
      { taskId: 'a1', index: ROWS.length, depth: 1 },
    ]);
  });

  it('puts the ghosts of several tasks in one place, in the order of their rows', () => {
    expect(places(['z', 'unlisted', 'early'], 'a', 1)).toEqual([
      { taskId: 'early', index: indexOf('a1'), depth: 1 },
      { taskId: 'z', index: indexOf('a1'), depth: 1 },
      { taskId: 'unlisted', index: indexOf('a1'), depth: 1 },
    ]);
  });

  it('takes the rows nested under a task along, as deep under the ghost as under the task', () => {
    expect(taskGhosts(ROWS, ['a'], indexOf('z'), 1)).toEqual([
      {
        taskId: 'a',
        index: indexOf('z') + 1,
        depth: 1,
        rowIndex: indexOf('a'),
        subtasks: [
          { rowIndex: indexOf('a1'), depth: 2 },
          { rowIndex: indexOf('a1x'), depth: 3 },
          { rowIndex: indexOf('a2'), depth: 2 },
        ],
      },
    ]);
    // `a1` leaves `a` with its own subtask, and `a2` stays behind.
    expect(taskGhosts(ROWS, ['a1'], indexOf('early'), 0)).toEqual([
      {
        taskId: 'a1',
        index: indexOf('a'),
        depth: 0,
        rowIndex: indexOf('a1'),
        subtasks: [{ rowIndex: indexOf('a1x'), depth: 1 }],
      },
    ]);
  });

  it('gives a task without a row no row to copy', () => {
    expect(taskGhosts(ROWS, ['unlisted'], indexOf('a'), 1)).toEqual([
      {
        taskId: 'unlisted',
        index: indexOf('a1'),
        depth: 1,
        rowIndex: undefined,
        subtasks: [],
      },
    ]);
  });
});

describe('taskDropLines', () => {
  // a > (a1 > a1x, a2), b
  const ROWS = [0, 1, 2, 1, 0].map((depth) => ({ depth }));

  it('runs a line down a task and every row nested under it, at the depth of the task', () => {
    expect([...taskDropLines(ROWS, [0])]).toEqual([
      [0, { depth: 0, starts: true, ends: false }],
      [1, { depth: 0, starts: false, ends: false }],
      [2, { depth: 0, starts: false, ends: false }],
      [3, { depth: 0, starts: false, ends: true }],
    ]);
    expect([...taskDropLines(ROWS, [1])]).toEqual([
      [1, { depth: 1, starts: true, ends: false }],
      [2, { depth: 1, starts: false, ends: true }],
    ]);
  });

  it('draws the whole line on the row of a task with nothing under it', () => {
    expect([...taskDropLines(ROWS, [3, 4])]).toEqual([
      [3, { depth: 1, starts: true, ends: true }],
      [4, { depth: 0, starts: true, ends: true }],
    ]);
  });
});
