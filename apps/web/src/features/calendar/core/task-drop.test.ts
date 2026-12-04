import { describe, expect, it } from 'vitest';
import {
  droppedDueDates,
  TASK_DROP_DUE_ID,
  TASK_DROP_SLOT_ID,
  taskDropPreviewEvents,
} from './task-drop';

const at = (date: number, hour = 0, minute = 0) =>
  new Date(2026, 11, date, hour, minute);

describe('taskDropPreviewEvents', () => {
  const preview = {
    taskId: 'task-1',
    title: 'Write proposal',
    start: at(10, 14),
    saving: false,
  };

  it('draws the planned hour on the slot while Plan time is chosen', () => {
    const events = taskDropPreviewEvents({ ...preview, choice: 'plan' });
    expect(events).toHaveLength(1);
    expect(events[0]).toMatchObject({
      id: TASK_DROP_SLOT_ID,
      start: at(10, 14),
      end: at(10, 15),
      allDay: false,
    });
    expect(events[0]).not.toHaveProperty('display');
  });

  it('holds the slot behind the grid while its plan is out', () => {
    const events = taskDropPreviewEvents({
      ...preview,
      choice: 'plan',
      saving: true,
    });
    expect(events).toEqual([
      expect.objectContaining({ id: TASK_DROP_SLOT_ID, display: 'background' }),
    ]);
  });

  it("flags the drop's day and keeps its slot while Due date is chosen", () => {
    const [slot, flag] = taskDropPreviewEvents({ ...preview, choice: 'due' });
    expect(slot).toMatchObject({
      id: TASK_DROP_SLOT_ID,
      start: at(10, 14),
      display: 'background',
    });
    expect(flag).toMatchObject({
      id: TASK_DROP_DUE_ID,
      start: at(10),
      allDay: true,
    });
  });
});

describe('droppedDueDates', () => {
  it('sets the time of a drop on a task without dates', () => {
    expect(
      droppedDueDates({ start: null, due: null }, at(10, 14), false)
    ).toEqual({
      dates: { start: null, due: at(10, 14), timed: true },
      changed: ['due'],
    });
  });

  it('sets a whole day for a drop on a day', () => {
    expect(
      droppedDueDates({ start: null, due: at(11) }, at(10, 9, 30), true)
    ).toEqual({ dates: { start: null, due: at(10) }, changed: ['due'] });
  });

  it('keeps a whole-day start as the drop adds a time to the due date', () => {
    expect(
      droppedDueDates({ start: at(8), due: at(11) }, at(10, 14), false)
    ).toEqual({
      dates: { start: at(8), due: at(10, 14), timed: true, wholeDay: 'start' },
      changed: ['due'],
    });
  });

  it('pulls a later start back to the dropped day, saving the start first', () => {
    expect(
      droppedDueDates({ start: at(12), due: at(14) }, at(10, 14), false)
    ).toEqual({
      dates: { start: at(10), due: at(10, 14), timed: true, wholeDay: 'start' },
      changed: ['start', 'due'],
    });
  });
});
