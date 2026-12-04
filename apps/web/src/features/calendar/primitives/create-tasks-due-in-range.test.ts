import { createRenderEffect, createRoot, createSignal } from 'solid-js';
import { describe, expect, it } from 'vitest';
import type { CalendarTask } from '../core/calendar-task';
import { createTasksDueInRange } from './create-tasks-due-in-range';

const task = (
  id: string,
  due: Date,
  overrides: Partial<CalendarTask> = {}
): CalendarTask => ({
  id,
  title: id,
  due,
  timed: false,
  completed: false,
  ...overrides,
});

const week = { start: new Date(2026, 11, 6), end: new Date(2026, 11, 13) };

const firstRead = () => [
  task('review', new Date(2026, 11, 8)),
  task('ship', new Date(2026, 11, 11)),
];

function mountWeek() {
  return createRoot((dispose) => {
    const [first, setFirst] = createSignal<CalendarTask[] | undefined>(
      firstRead()
    );
    const [second, setSecond] = createSignal<CalendarTask[] | undefined>([
      task('ship', new Date(2026, 11, 11)),
      task('later', new Date(2026, 11, 20)),
    ]);
    const tasks = createTasksDueInRange(
      () => week,
      () => [first, second]
    );
    const seen = { wakes: 0 };
    createRenderEffect(() => {
      tasks();
      seen.wakes += 1;
    });
    return { tasks, setFirst, setSecond, seen, dispose };
  });
}

describe('createTasksDueInRange', () => {
  it('keeps the list when a window reads the same tasks again, and takes a changed one', () => {
    const page = mountWeek();
    const shown = page.tasks();
    expect(shown.map((due) => due.id)).toEqual(['review', 'ship']);

    page.setFirst(firstRead());
    expect({ same: page.tasks() === shown, wakes: page.seen.wakes }).toEqual({
      same: true,
      wakes: 1,
    });

    page.setFirst([
      task('review', new Date(2026, 11, 8), { title: 'Review the draft' }),
      task('ship', new Date(2026, 11, 11)),
    ]);
    expect(page.tasks()[0]?.title).toBe('Review the draft');
    expect(page.seen.wakes).toBe(2);

    page.setFirst([
      task('review', new Date(2026, 11, 9), { title: 'Review the draft' }),
      task('ship', new Date(2026, 11, 11)),
    ]);
    expect(page.tasks()[0]?.due).toEqual(new Date(2026, 11, 9));
    expect(page.seen.wakes).toBe(3);

    page.setSecond(undefined);
    expect(page.tasks()).toEqual([]);
    page.dispose();
  });
});
