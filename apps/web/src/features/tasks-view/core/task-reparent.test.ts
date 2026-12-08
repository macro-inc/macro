import type {
  EntityData,
  TaskEntityWithProperties,
} from '@entity/types/entity';
import { SYSTEM_PROPERTY_IDS } from '@property/identifiers';
import { describe, expect, it } from 'vitest';
import { boardEntity, boardProperty } from '../tests/task-board-fixture';
import { tasksToReparent } from './task-reparent';

function task(id: string, parentId?: string): TaskEntityWithProperties {
  if (!parentId) return boardEntity(id);
  return boardEntity(id, [
    boardProperty(SYSTEM_PROPERTY_IDS.PARENT_TASK, {
      type: 'EntityReference',
      value: [{ entity_id: parentId, entity_type: 'TASK' }],
    }),
  ]);
}

/** The ids of `dragged` that a drop on `targetId` moves, with `all` as the loaded tasks. */
function moved(
  dragged: readonly EntityData[],
  targetId: string,
  all: readonly TaskEntityWithProperties[]
): string[] {
  const tasksById = new Map(all.map((item) => [item.id, item]));
  return tasksToReparent(dragged, targetId, tasksById).map((item) => item.id);
}

describe('tasksToReparent', () => {
  const root = task('root');
  const child = task('child', 'root');
  const grandchild = task('grandchild', 'child');
  const other = task('other');
  const family = [root, child, grandchild, other];

  it('moves a top-level task and a task under another parent', () => {
    expect(moved([other], 'root', family)).toEqual(['other']);
    expect(moved([grandchild], 'other', family)).toEqual(['grandchild']);
    expect(moved([grandchild], 'root', family)).toEqual(['grandchild']);
  });

  it('moves nothing when a task is dropped on itself', () => {
    expect(moved([other], 'other', family)).toEqual([]);
  });

  it('moves nothing when a parent is dropped on its child or its grandchild', () => {
    expect(moved([root], 'child', family)).toEqual([]);
    expect(moved([root], 'grandchild', family)).toEqual([]);
  });

  it('leaves out a task that is already under the target', () => {
    expect(moved([child], 'root', family)).toEqual([]);
    expect(moved([child, other], 'root', family)).toEqual(['other']);
  });

  it('moves nothing when one task of the selection would make a loop', () => {
    expect(moved([other, root], 'grandchild', family)).toEqual([]);
    expect(moved([other, child], 'child', family)).toEqual([]);
  });

  it('leaves out an entity that is not a task', () => {
    const note: EntityData = {
      type: 'document',
      id: 'note',
      name: 'note',
      ownerId: 'viewer',
      fileType: 'md',
    };
    expect(moved([note, other], 'root', family)).toEqual(['other']);
  });

  it('ends when the stored parents already form a loop', () => {
    const first = task('first', 'second');
    const second = task('second', 'first');
    const looped = [first, second, other];
    expect(moved([other], 'first', looped)).toEqual(['other']);
    expect(moved([first], 'second', looped)).toEqual([]);
    expect(moved([second], 'first', looped)).toEqual([]);
  });

  it('reads the target ancestors from the loaded tasks only', () => {
    expect(moved([root], 'grandchild', [root, grandchild])).toEqual(['root']);
  });
});
