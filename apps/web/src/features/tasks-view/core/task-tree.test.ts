import type { TaskEntityWithProperties } from '@entity/types/entity';
import { SYSTEM_PROPERTY_IDS } from '@property/identifiers';
import { describe, expect, it } from 'vitest';
import { boardEntity, boardProperty } from '../tests/task-board-fixture';
import { buildTaskTree, isTaskDescendant, taskParentId } from './task-tree';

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
  it('keeps a child top-level, with the parent named, when the parent is not in the list', () => {
    const [entry] = buildTaskTree([task('child', 'filtered-out')]);
    expect(entry).toMatchObject({
      depth: 0,
      ancestorIds: [],
      detachedParentId: 'filtered-out',
    });
    expect(taskParentId(entry.task)).toBe('filtered-out');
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
