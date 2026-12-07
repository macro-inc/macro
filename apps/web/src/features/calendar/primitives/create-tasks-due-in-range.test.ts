import {
  createMemo,
  createRenderEffect,
  createRoot,
  createSignal,
} from 'solid-js';
import { describe, expect, it } from 'vitest';
import type { CalendarTask } from '../core/calendar-task';
import type { CalendarTaskItem } from '../utils/calendar-task-entity';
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

// Sidebar reads must scale with opened pages, not unrelated account tasks.
// Keep this beside the other reactive calendar-task source coverage.
describe('calendar sidebar task windows', () => {
  for (const size of [1000, 2000]) {
    it(`bounds added-task reads with ${size} account tasks and follows a changed row`, async () => {
      const { createSidebarTasks } = await import('./create-sidebar-tasks');
      const mounted = createRoot((dispose) => {
        const records = new Map(
          Array.from({ length: size }, (_, index) => {
            const id = `task-${index}`;
            const item: CalendarTaskItem = {
              id,
              title: id,
              timed: false,
              completed: false,
              canceled: false,
              entity: {
                id,
                name: id,
                ownerId: 'viewer',
                type: 'document',
                fileType: 'md',
                subType: { type: 'task', is_completed: false },
                properties: [],
              },
            };
            return [id, createSignal(item)] as const;
          })
        );
        const [ids, setIds] = createSignal(
          Array.from({ length: size - 2 }, (_, index) => `task-${index}`)
        );
        const measured = { reads: 0, largestIds: 0, returned: 0 };
        const state = createSidebarTasks(
          {
            ids,
            add: (id) => setIds((all) => [...all, id]),
            remove: (id) =>
              setIds((all) => all.filter((value) => value !== id)),
          },
          () => [],
          (options) => {
            const rows = createMemo(() => {
              const requested = options().ids ?? [];
              measured.reads++;
              measured.largestIds = Math.max(
                measured.largestIds,
                requested.length
              );
              const result = requested.flatMap((id) => {
                const value = records.get(id)?.[0]();
                return value && !value.completed ? [value] : [];
              });
              measured.returned += result.length;
              return result;
            });
            return {
              tasks: rows,
              loading: () => false,
              error: () => undefined,
              hasMore: () => false,
              loadingMore: () => false,
              loadMore: async () => {},
              refetch: async () => {},
            };
          }
        );
        return { state, records, measured, dispose };
      });
      expect(mounted.state.source.tasks()).toHaveLength(5);
      expect(mounted.measured.largestIds).toBe(5);
      expect(mounted.measured.returned).toBe(5);
      const before = mounted.measured.reads;
      mounted.records.get(`task-${size - 1}`)![1]((value) => ({
        ...value,
        title: 'Unrelated update',
      }));
      expect(mounted.state.source.tasks()).toHaveLength(5);
      expect(mounted.measured.reads - before).toBe(0);
      mounted.records.get(`task-${size - 3}`)![1]((value) => ({
        ...value,
        completed: true,
      }));
      expect(mounted.state.source.tasks().map((value) => value.id)).toEqual([
        `task-${size - 4}`,
        `task-${size - 5}`,
        `task-${size - 6}`,
        `task-${size - 7}`,
      ]);
      expect(mounted.measured.reads - before).toBe(1);
      await mounted.state.source.loadMore();
      expect(mounted.state.source.tasks()).toHaveLength(24);
      expect(mounted.measured.largestIds).toBe(20);
      const firstAdded = mounted.records.get(`task-${size - 1}`)![0]();
      const secondAdded = mounted.records.get(`task-${size - 2}`)![0]();
      mounted.state.add(firstAdded);
      mounted.state.add(secondAdded);
      expect(
        mounted.state.source
          .tasks()
          .slice(0, 2)
          .map((value) => value.id)
      ).toEqual([secondAdded.id, firstAdded.id]);
      expect(mounted.state.source.tasks()).toHaveLength(26);
      expect(mounted.measured.largestIds).toBe(20);
      mounted.dispose();
    });
  }
});
