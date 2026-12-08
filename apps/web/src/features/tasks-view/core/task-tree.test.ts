import type { TaskEntityWithProperties } from '@entity/types/entity';
import { SYSTEM_PROPERTY_IDS } from '@property/identifiers';
import { describe, expect, it } from 'vitest';
import { boardEntity, boardProperty } from '../tests/task-board-fixture';
import {
  buildTaskTree,
  isTaskDescendant,
  taskParentId,
  visibleTaskTree,
} from './task-tree';

function task(id: string, parentId?: string): TaskEntityWithProperties {
  if (!parentId) return boardEntity(id);
  return boardEntity(id, [
    boardProperty(SYSTEM_PROPERTY_IDS.PARENT_TASK, {
      type: 'EntityReference',
      value: [{ entity_id: parentId, entity_type: 'TASK' }],
    }),
  ]);
}

/** Each row as `id` indented two spaces per level, to read the tree at a glance. */
function outline(tasks: TaskEntityWithProperties[]): string[] {
  return buildTaskTree(tasks).map(
    (entry) => `${'  '.repeat(entry.depth)}${entry.task.id}`
  );
}

function byId(tasks: TaskEntityWithProperties[]) {
  return new Map(tasks.map((item) => [item.id, item]));
}

describe('buildTaskTree', () => {
  it('nests a child under its parent wherever the child sits in the list', () => {
    const entries = buildTaskTree([
      task('child', 'parent'),
      task('other'),
      task('parent'),
    ]);
    expect(entries.map((entry) => entry.task.id)).toEqual([
      'other',
      'parent',
      'child',
    ]);
    expect(entries[1]).toMatchObject({
      depth: 0,
      childCount: 1,
      ancestorIds: [],
    });
    expect(entries[2]).toMatchObject({
      depth: 1,
      childCount: 0,
      ancestorIds: ['parent'],
    });
    expect(entries.every((entry) => !('detachedParentId' in entry))).toBe(true);
  });

  it('nests a three-level chain with the nearest ancestor last', () => {
    const entries = buildTaskTree([
      task('grandchild', 'child'),
      task('child', 'root'),
      task('root'),
    ]);
    expect(entries.map((entry) => [entry.task.id, entry.depth])).toEqual([
      ['root', 0],
      ['child', 1],
      ['grandchild', 2],
    ]);
    expect(entries[2].ancestorIds).toEqual(['root', 'child']);
  });

  it('keeps a child top-level, with the parent named, when the parent is not in the list', () => {
    const [entry] = buildTaskTree([task('child', 'filtered-out')]);
    expect(entry).toMatchObject({
      depth: 0,
      ancestorIds: [],
      detachedParentId: 'filtered-out',
    });
    expect(taskParentId(entry.task)).toBe('filtered-out');
  });

  it('keeps the input order for top-level rows and for siblings', () => {
    expect(
      outline([
        task('b-2', 'b'),
        task('b'),
        task('a-2', 'a'),
        task('b-1', 'b'),
        task('a'),
        task('a-1', 'a'),
        task('b-2-1', 'b-2'),
      ])
    ).toEqual(['b', '  b-2', '    b-2-1', '  b-1', 'a', '  a-2', '  a-1']);
  });

  it('lists a task once when the input repeats its id', () => {
    expect(
      outline([
        task('parent'),
        task('child', 'parent'),
        task('child', 'parent'),
      ])
    ).toEqual(['parent', '  child']);
  });

  it('counts only direct children', () => {
    const entries = buildTaskTree([
      task('root'),
      task('child-1', 'root'),
      task('child-2', 'root'),
      task('grandchild', 'child-1'),
    ]);
    expect(entries.map((entry) => entry.childCount)).toEqual([2, 1, 0, 0]);
  });

  it.each([
    ['two', [task('a', 'b'), task('b', 'a')], ['a', 'b']],
    [
      'three',
      [task('a', 'c'), task('b', 'a'), task('c', 'b')],
      ['a', 'b', 'c'],
    ],
    ['one', [task('a', 'a')], ['a']],
  ])(
    'lists every task of a %s-task cycle once, top-level',
    (_size, tasks, ids) => {
      expect(outline(tasks)).toEqual(ids);
    }
  );

  it('still nests a task under a parent that is in a cycle', () => {
    expect(
      outline([task('leaf', 'a'), task('a', 'b'), task('b', 'a')])
    ).toEqual(['a', '  leaf', 'b']);
  });
});

describe('visibleTaskTree', () => {
  const entries = buildTaskTree([
    task('root'),
    task('child', 'root'),
    task('grandchild', 'child'),
    task('sibling'),
  ]);
  const visible = (collapsed: string[]) =>
    visibleTaskTree(entries, (id) => collapsed.includes(id)).map(
      (entry) => entry.task.id
    );

  it('hides every descendant of a collapsed parent and keeps the parent', () => {
    expect(visible(['root'])).toEqual(['root', 'sibling']);
  });

  it('hides only the rows under a collapsed row deeper in the tree', () => {
    expect(visible(['child'])).toEqual(['root', 'child', 'sibling']);
  });

  it('shows every row when nothing is collapsed, and ignores a collapsed leaf', () => {
    expect(visible([])).toEqual(['root', 'child', 'grandchild', 'sibling']);
    expect(visible(['grandchild'])).toHaveLength(4);
  });
});

describe('isTaskDescendant', () => {
  it('finds a parent and a grandparent, and not the reverse', () => {
    const tasks = byId([
      task('root'),
      task('child', 'root'),
      task('grandchild', 'child'),
    ]);
    expect(isTaskDescendant('grandchild', 'child', tasks)).toBe(true);
    expect(isTaskDescendant('grandchild', 'root', tasks)).toBe(true);
    expect(isTaskDescendant('root', 'grandchild', tasks)).toBe(false);
    expect(isTaskDescendant('child', 'child', tasks)).toBe(false);
  });

  it('stops at a task that is missing from the map', () => {
    const tasks = byId([task('grandchild', 'child')]);
    expect(isTaskDescendant('grandchild', 'child', tasks)).toBe(true);
    expect(isTaskDescendant('grandchild', 'root', tasks)).toBe(false);
  });

  it('returns false across a cycle without looping', () => {
    const tasks = byId([
      task('a', 'c'),
      task('b', 'a'),
      task('c', 'b'),
      task('outside'),
    ]);
    expect(isTaskDescendant('a', 'outside', tasks)).toBe(false);
    expect(isTaskDescendant('a', 'a', tasks)).toBe(false);
    expect(isTaskDescendant('a', 'b', tasks)).toBe(true);
  });
});
