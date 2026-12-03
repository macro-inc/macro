import { describe, expect, it } from 'vitest';
import {
  blockSpans,
  calendarSessionBlocks,
  draggedTaskOf,
  droppedSessionSpan,
  isSessionBlockId,
  plannedTaskIds,
  sessionOfBlockId,
  taskDragEventData,
} from './calendar-session';
import { taskDueFlagId } from './calendar-task';

const at = (date: number, hour: number, minute = 0) =>
  new Date(2026, 11, date, hour, minute);
const NOW = at(8, 12);

const task = (state: { completed?: boolean; canceled?: boolean } = {}) => ({
  id: 'task-1',
  title: 'Write proposal',
  timed: false,
  completed: state.completed ?? false,
  canceled: state.canceled ?? false,
});

const span = (
  id: string,
  start: Date,
  end: Date,
  owner = task() as ReturnType<typeof task> | undefined
) => ({ id, taskId: 'task-1', start, end, task: owner });

describe('calendarSessionBlocks', () => {
  it('draws planned time ahead, missed time behind, and logged time, each under its own id', () => {
    const blocks = calendarSessionBlocks(
      [
        span('ahead', at(8, 14), at(8, 15)),
        span('now', at(8, 11), at(8, 13)),
        span('behind', at(8, 9), at(8, 10)),
      ],
      [span('entry', at(8, 9), at(8, 9, 45))],
      NOW
    );
    expect(blocks.map((block) => [block.id, block.kind])).toEqual([
      ['ahead', 'planned'],
      ['now', 'planned'],
      ['behind', 'missed'],
      ['entry', 'logged'],
    ]);
    expect(blocks.map((block) => sessionOfBlockId(block.blockId))).toEqual([
      { kind: 'planned', id: 'ahead' },
      { kind: 'planned', id: 'now' },
      { kind: 'planned', id: 'behind' },
      { kind: 'logged', id: 'entry' },
    ]);
  });

  it('lets a closed task’s sessions that have not started go, keeping what started and what was logged', () => {
    for (const closed of [
      task({ completed: true }),
      task({ canceled: true }),
    ]) {
      const blocks = calendarSessionBlocks(
        [
          span('ahead', at(8, 14), at(8, 15), closed),
          span('now', at(8, 11), at(8, 13), closed),
          span('behind', at(8, 9), at(8, 10), closed),
        ],
        [span('entry', at(8, 9), at(8, 10), closed)],
        NOW
      );
      expect(blocks.map((block) => block.id)).toEqual([
        'now',
        'behind',
        'entry',
      ]);
      expect(blocks.some((block) => block.movable)).toBe(false);
    }
  });

  it('lets planned time of an open task move, and keeps logged time put', () => {
    expect(
      calendarSessionBlocks(
        [
          span('ahead', at(8, 14), at(8, 15)),
          span('behind', at(8, 9), at(8, 10)),
          span('unread', at(8, 14), at(8, 15), undefined),
        ],
        [span('entry', at(8, 9), at(8, 10))],
        NOW
      ).map((block) => [block.id, block.movable])
    ).toEqual([
      ['ahead', true],
      ['behind', true],
      ['unread', true],
      ['entry', false],
    ]);
  });

  it('keeps a session whose task could not be read', () => {
    expect(
      calendarSessionBlocks(
        [span('ahead', at(8, 14), at(8, 15), undefined)],
        [],
        NOW
      ).map((block) => block.kind)
    ).toEqual(['planned']);
  });
});

describe('block ids', () => {
  it('never reads an event or a due flag as a block', () => {
    expect(isSessionBlockId('event-1:occurrence')).toBe(false);
    expect(isSessionBlockId(taskDueFlagId('task-1'))).toBe(false);
  });
});

describe('plannedTaskIds', () => {
  it('marks a task while one of its sessions has not ended', () => {
    expect([
      ...plannedTaskIds(
        [
          { taskId: 'ended', end: at(8, 10) },
          { taskId: 'running', end: at(8, 13) },
          { taskId: 'ahead', end: at(9, 10) },
        ],
        NOW
      ),
    ]).toEqual(['running', 'ahead']);
  });
});

describe('dropping a task', () => {
  it('plans an hour from the slot it lands on', () => {
    expect(droppedSessionSpan(at(8, 14, 30))).toEqual({
      start: at(8, 14, 30),
      end: at(8, 15, 30),
    });
  });

  it('carries the dragged task on its preview, and nothing else reads as one', () => {
    const preview = taskDragEventData({
      id: 'task-1',
      title: 'Write proposal',
    });
    expect(draggedTaskOf(preview.extendedProps)).toBe('task-1');
    expect(preview.create).toBe(false);
    expect(draggedTaskOf({})).toBeUndefined();
  });
});

describe('blockSpans', () => {
  it('holds from the start up to, not at, the end', () => {
    const block = { start: at(8, 11), end: at(8, 12) };
    expect(blockSpans(block, at(8, 11).getTime())).toBe(true);
    expect(blockSpans(block, at(8, 12).getTime())).toBe(false);
  });
});
