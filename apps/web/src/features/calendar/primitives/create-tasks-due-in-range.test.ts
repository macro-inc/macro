import {
  createMemo,
  createRenderEffect,
  createRoot,
  createSignal,
} from 'solid-js';
import { describe, expect, it } from 'vitest';
import type { CalendarTask, CalendarTaskRange } from '../core/calendar-task';
import type { CalendarTaskItem } from '../utils/calendar-task-entity';
import {
  createCalendarTaskDues,
  createTasksDueInRange,
  DUE_EXTRA_CHUNK_SIZE,
} from './create-tasks-due-in-range';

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

  it('merges extra sources without duplicates and keeps primary flags while extras load or fail', () => {
    const mounted = createRoot((dispose) => {
      const [primary, setPrimary] = createSignal<CalendarTask[] | undefined>([
        task('mine', new Date(2026, 11, 8)),
        task('shared', new Date(2026, 11, 10)),
      ]);
      const [extraFirst, setExtraFirst] = createSignal<
        CalendarTask[] | undefined
      >(undefined);
      const [extraSecond, setExtraSecond] = createSignal<
        CalendarTask[] | undefined
      >([
        task('shared', new Date(2026, 11, 10)),
        task('planned-other', new Date(2026, 11, 11)),
        task('out-of-range', new Date(2026, 11, 20)),
      ]);
      const tasks = createTasksDueInRange(
        () => week,
        () => [primary],
        () => [extraFirst, extraSecond]
      );
      return { tasks, setPrimary, setExtraFirst, setExtraSecond, dispose };
    });

    // While extraFirst is still loading (undefined), primary and ready extras still show.
    expect(mounted.tasks().map((due) => due.id)).toEqual([
      'mine',
      'shared',
      'planned-other',
    ]);

    // When extraFirst answers with a hand-added task due Friday, it merges in at once.
    mounted.setExtraFirst([
      task('added-other', new Date(2026, 11, 9)),
      task('mine', new Date(2026, 11, 8)),
    ]);
    expect(mounted.tasks().map((due) => due.id)).toEqual([
      'mine',
      'added-other',
      'shared',
      'planned-other',
    ]);

    // If an extra source fails (becomes undefined), primary flags stay visible.
    mounted.setExtraSecond(undefined);
    expect(mounted.tasks().map((due) => due.id)).toEqual([
      'mine',
      'added-other',
      'shared',
    ]);

    // If primary is not ready, nothing shows.
    mounted.setPrimary(undefined);
    expect(mounted.tasks()).toEqual([]);

    mounted.dispose();
  });
});

describe('createCalendarTaskDues', () => {
  it('chunks extra ids across covering windows, deduplicates, and reacts to membership or due changes', () => {
    // Spans two 91-day windows: epoch 2024-01-01 + 11 * 91 days = 2026-09-28.
    const boundaryRange: CalendarTaskRange = {
      start: new Date(2026, 8, 25),
      end: new Date(2026, 9, 2),
    };

    const mounted = createRoot((dispose) => {
      const [range, setRange] = createSignal<CalendarTaskRange | undefined>(
        boundaryRange
      );
      const [enabled, setEnabled] = createSignal(true);
      const [extraIds, setExtraIds] = createSignal<string[]>([
        ...Array.from({ length: 45 }, (_, index) => `extra-${index}`),
        'extra-0',
        'mine-1',
      ]);
      const [failChunkIndex, setFailChunkIndex] = createSignal<number | null>(
        null
      );

      const records = new Map<
        string,
        ReturnType<typeof createSignal<CalendarTask | undefined>>
      >([
        [
          'mine-1',
          createSignal<CalendarTask | undefined>(
            task('mine-1', new Date(2026, 8, 26))
          ),
        ],
        [
          'extra-0',
          createSignal<CalendarTask | undefined>(
            task('extra-0', new Date(2026, 8, 27))
          ),
        ],
        [
          'extra-25',
          createSignal<CalendarTask | undefined>(
            task('extra-25', new Date(2026, 8, 29))
          ),
        ],
        ['extra-44', createSignal<CalendarTask | undefined>(undefined)],
      ]);

      const observedExtraChunkSizes: number[] = [];
      let extraWindowCalls = 0;

      const dues = createCalendarTaskDues({
        range,
        enabled,
        extraIds,
        readWindow: (window, ids) => {
          const isExtra = ids !== undefined;
          const chunkNumber = isExtra ? extraWindowCalls++ : -1;
          const tasks = createMemo<CalendarTask[] | undefined>(() => {
            const current = window();
            if (!current) return undefined;
            if (!isExtra) {
              const mine = records.get('mine-1')?.[0]();
              return mine ? [mine] : [];
            }
            const chunk = ids();
            observedExtraChunkSizes.push(chunk.length);
            if (failChunkIndex() === chunkNumber) return undefined;
            return chunk.flatMap((id) => {
              const entry = records.get(id)?.[0]();
              return entry?.due &&
                entry.due >= current.start &&
                entry.due < current.end
                ? [entry]
                : [];
            });
          });
          return {
            active: () => window() !== undefined,
            tasks,
            failed: () => isExtra && failChunkIndex() === chunkNumber,
          };
        },
      });

      return {
        dues,
        records,
        setRange,
        setEnabled,
        setExtraIds,
        setFailChunkIndex,
        observedExtraChunkSizes,
        dispose,
      };
    });

    // 46 unique extra ids -> chunks of 20, 20, 6 across 2 covering windows.
    expect(Math.max(...mounted.observedExtraChunkSizes)).toBe(
      DUE_EXTRA_CHUNK_SIZE
    );
    expect(mounted.dues.pending()).toBe(false);
    expect(mounted.dues.failed()).toBe(false);
    expect(mounted.dues.tasks().map((due) => due.id)).toEqual([
      'mine-1',
      'extra-0',
      'extra-25',
    ]);

    // An extra task that gains a due date (e.g. dropped onto a day) shows at once.
    mounted.records.get('extra-44')![1](
      task('extra-44', new Date(2026, 8, 30))
    );
    expect(mounted.dues.tasks().map((due) => due.id)).toEqual([
      'mine-1',
      'extra-0',
      'extra-25',
      'extra-44',
    ]);

    // Removing an added task drops its due flag at once without touching mine-1.
    mounted.setExtraIds((ids) => ids.filter((id) => id !== 'extra-44'));
    expect(mounted.dues.tasks().map((due) => due.id)).toEqual([
      'mine-1',
      'extra-0',
      'extra-25',
    ]);

    // Failing an extra chunk never fails dues or blanks my own flags.
    mounted.setFailChunkIndex(0);
    expect(mounted.dues.failed()).toBe(false);
    expect(mounted.dues.pending()).toBe(false);
    expect(mounted.dues.tasks().map((due) => due.id)).toEqual([
      'mine-1',
      'extra-25',
    ]);

    // Disabling clears all flags.
    mounted.setEnabled(false);
    expect(mounted.dues.tasks()).toEqual([]);

    mounted.dispose();
  });

  for (const size of [1000, 2000]) {
    it(`bounds extra due-window reads at ${size} account tasks and isolates unrelated writes`, () => {
      const mounted = createRoot((dispose) => {
        const records = new Map(
          Array.from({ length: size }, (_, index) => {
            const id = `acct-${index}`;
            const due =
              index === 0
                ? new Date(2026, 11, 8)
                : index === 12
                  ? new Date(2026, 11, 10)
                  : index === 22
                    ? new Date(2026, 11, 11)
                    : undefined;
            return [
              id,
              createSignal<CalendarTask | undefined>(
                due ? task(id, due) : undefined
              ),
            ] as const;
          })
        );
        const extraIds = Array.from(
          { length: 25 },
          (_, index) => `acct-${index}`
        );
        const measured = {
          reads: 0,
          batches: 0,
          largestBatch: 0,
          returned: 0,
        };
        const dues = createCalendarTaskDues({
          range: () => week,
          extraIds: () => extraIds,
          readWindow: (window, ids) => {
            const isExtra = ids !== undefined;
            if (isExtra) measured.batches += 1;
            const tasks = createMemo<CalendarTask[] | undefined>(() => {
              const current = window();
              if (!current) return undefined;
              if (!isExtra) return [];
              const chunk = ids();
              measured.reads += 1;
              measured.largestBatch = Math.max(
                measured.largestBatch,
                chunk.length
              );
              const matched = chunk.flatMap((id) => {
                const entry = records.get(id)?.[0]();
                return entry?.due &&
                  entry.due >= current.start &&
                  entry.due < current.end
                  ? [entry]
                  : [];
              });
              measured.returned += matched.length;
              return matched;
            });
            return {
              active: () => window() !== undefined,
              tasks,
              failed: () => false,
            };
          },
        });
        return { dues, records, measured, dispose };
      });

      expect(mounted.dues.tasks().map((due) => due.id)).toEqual([
        'acct-0',
        'acct-12',
        'acct-22',
      ]);
      expect(mounted.measured.batches).toBe(2);
      expect(mounted.measured.largestBatch).toBe(DUE_EXTRA_CHUNK_SIZE);
      expect(mounted.measured.returned).toBe(3);

      const beforeUnrelated = mounted.measured.reads;
      mounted.records.get(`acct-${size - 1}`)![1](
        task(`acct-${size - 1}`, new Date(2026, 11, 9))
      );
      expect(mounted.dues.tasks().map((due) => due.id)).toEqual([
        'acct-0',
        'acct-12',
        'acct-22',
      ]);
      expect(mounted.measured.reads - beforeUnrelated).toBe(0);

      const beforeOneRow = mounted.measured.reads;
      mounted.records.get('acct-22')![1](
        task('acct-22', new Date(2026, 11, 12))
      );
      expect(mounted.dues.tasks().map((due) => due.id)).toEqual([
        'acct-0',
        'acct-12',
        'acct-22',
      ]);
      expect(mounted.dues.tasks()[2]?.due).toEqual(new Date(2026, 11, 12));
      expect(mounted.measured.reads - beforeOneRow).toBe(1);

      mounted.dispose();
    });
  }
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
