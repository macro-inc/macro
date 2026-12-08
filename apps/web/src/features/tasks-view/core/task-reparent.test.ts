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
