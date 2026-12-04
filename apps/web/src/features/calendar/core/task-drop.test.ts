import { simulate, step } from '@macro-inc/machine';
import { describe, expect, it } from 'vitest';
import type { CalendarTask } from './calendar-task';
import {
  droppedDueDates,
  TASK_DROP_DUE_ID,
  TASK_DROP_SLOT_ID,
  taskDropPreviewEvents,
} from './task-drop';
import { taskDropQuestionDef } from './task-drop-question';

const at = (date: number, hour = 0, minute = 0) =>
  new Date(2026, 11, date, hour, minute);

describe('a dropped task awaiting a choice', () => {
  const def = taskDropQuestionDef<CalendarTask>();
  const task = {
    id: 'task-1',
    title: 'Write proposal',
    timed: false,
    completed: false,
  };
  const drop = { taskId: task.id, date: at(10, 14), allDay: false };

  it('writes only once after confirmation, never when a task read arrives after cancellation', () => {
    const cancelled = simulate(def, { t: 'closed' }, [
      { t: 'drop', drop },
      { t: 'close' },
      { t: 'loaded', task, planRefused: false },
      { t: 'confirm' },
    ]);
    expect(cancelled.state).toEqual({ t: 'closed' });
    expect(cancelled.commands).toEqual([]);

    const saved = simulate(def, { t: 'closed' }, [
      { t: 'drop', drop },
      { t: 'loaded', task, planRefused: false },
      { t: 'choose', choice: 'due' },
      { t: 'confirm' },
      { t: 'confirm' },
    ]);
    expect(saved.state).toEqual({ t: 'closed' });
    expect(saved.commands).toEqual([
      { t: 'set-due', task, at: drop.date, allDay: false },
    ]);
  });

  it('forgets the previous choice on a new drop and uses due date only when planning is refused', () => {
    const reopened = simulate(def, { t: 'closed' }, [
      { t: 'drop', drop },
      { t: 'loaded', task, planRefused: true },
      { t: 'drop', drop: { ...drop, date: at(11, 10) } },
      { t: 'loaded', task, planRefused: false },
    ]);
    expect(reopened.state).toEqual({
      t: 'choosing',
      drop: { task, start: at(11, 10), choice: 'plan' },
    });
    expect(reopened.commands).toEqual([]);
  });

  it('keeps a refused plan retryable and ignores another confirmation while saving', () => {
    const saving = simulate(def, { t: 'closed' }, [
      { t: 'drop', drop },
      { t: 'loaded', task, planRefused: false },
      { t: 'confirm' },
    ]);
    expect(saving.state.t).toBe('planning');
    expect(step(def, saving.state, { t: 'confirm' })).toBeUndefined();
    const retried = simulate(def, saving.state, [
      { t: 'planned', failure: 'The plan was refused' },
      { t: 'choose', choice: 'due' },
    ]);
    expect(retried.state).toEqual({
      t: 'choosing',
      drop: { task, start: drop.date, choice: 'due', error: undefined },
    });
    expect(retried.commands).toEqual([]);
  });
});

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

  it('preserves the start time when a whole-day drop pulls both dates back', () => {
    expect(
      droppedDueDates(
        { start: at(12, 11), due: at(14, 16), timed: true },
        at(10),
        true
      )
    ).toEqual({
      dates: {
        start: at(10, 11),
        due: new Date(2026, 11, 10, 23, 59, 59, 999),
        timed: true,
        wholeDay: 'due',
      },
      changed: ['start', 'due'],
    });
  });
});
