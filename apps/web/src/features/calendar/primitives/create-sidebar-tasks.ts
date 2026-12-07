import type { TaskDatePredicate } from '@app/features/tasks-view/core/task-due-date';
import {
  type Accessor,
  batch,
  createMemo,
  createSignal,
  indexArray,
} from 'solid-js';
import type { CalendarTaskItem } from '../utils/calendar-task-entity';
import type { createSidebarTaskPreferences } from './create-sidebar-task-preferences';

export interface SidebarTaskSource {
  tasks: () => readonly CalendarTaskItem[];
  loading: () => boolean;
  error: () => unknown;
  hasMore: () => boolean;
  loadingMore: () => boolean;
  loadMore: () => Promise<unknown>;
  refetch: () => Promise<unknown>;
}

export type SidebarTaskQuery = {
  enabled?: boolean;
  dueDate?: TaskDatePredicate;
  ids?: readonly string[];
  pageSize?: number;
};

/** Merge paged dated tasks with planned and explicitly added tasks without duplicates. */
export function createSidebarTasks(
  preferences: ReturnType<typeof createSidebarTaskPreferences>,
  plannedIds: Accessor<readonly string[]>,
  createSource: (options: Accessor<SidebarTaskQuery>) => SidebarTaskSource
) {
  const [reveal, setReveal] = createSignal<string>();
  const [picked, setPicked] = createSignal<CalendarTaskItem>();
  const [selectedIds, setSelectedIds] = createSignal<string[]>([]);
  const due = createSource(() => ({ dueDate: { hasDate: true }, pageSize: 5 }));
  const ids = createMemo(() => [
    ...new Set([...plannedIds(), ...preferences.ids()]),
  ]);
  const [extraLimit, setExtraLimit] = createSignal(5);
  const chunks = createMemo(() => {
    const visible = [
      ...new Set([...ids().slice(0, extraLimit()), ...selectedIds()]),
    ];
    const pages: string[][] = [];
    for (let index = 0; index < visible.length; index += 20)
      pages.push(visible.slice(index, index + 20));
    return pages;
  });
  const extras = indexArray(chunks, (chunk) =>
    createSource(() => ({ ids: chunk(), pageSize: chunk().length }))
  );
  const hasMoreExtras = () => ids().length > extraLimit();
  const recent = createSource(() => ({
    ids: picked() ? [picked()!.id] : [],
    pageSize: 1,
  }));
  const tasks = createMemo(() => {
    const byId = new Map(
      [
        ...due.tasks(),
        ...extras().flatMap((source) => source.tasks()),
        ...recent.tasks(),
      ].map((task) => [task.id, task])
    );
    const immediate = picked();
    if (
      recent.loading() &&
      immediate &&
      preferences.ids().includes(immediate.id) &&
      !byId.has(immediate.id)
    )
      byId.set(immediate.id, immediate);
    const all = [...byId.values()];
    const dated = all.filter(
      (task) => task.due || plannedIds().includes(task.id)
    );
    dated.sort(
      (a, b) => (a.due?.getTime() ?? Infinity) - (b.due?.getTime() ?? Infinity)
    );
    const added = preferences.ids().flatMap((id) => {
      const task = byId.get(id);
      return task && !task.due && !plannedIds().includes(id) ? [task] : [];
    });
    return [...dated, ...added];
  });
  return {
    source: {
      tasks,
      loading: () =>
        (due.loading() ||
          extras().some((source) => source.loading()) ||
          recent.loading()) &&
        tasks().length === 0,
      error: () =>
        due.error() ||
        recent.error() ||
        extras()
          .find((source) => source.error())
          ?.error(),
      hasMore: () => due.hasMore() || hasMoreExtras(),
      loadingMore: () =>
        due.loadingMore() || extras().some((source) => source.loading()),
      loadMore: async () => {
        if (due.hasMore()) await due.loadMore();
        else if (hasMoreExtras()) setExtraLimit((value) => value + 20);
      },
      refetch: () =>
        Promise.all([
          due.refetch(),
          recent.refetch(),
          ...extras().map((source) => source.refetch()),
        ]),
    },
    added: preferences.ids,
    add: (task: CalendarTaskItem) => {
      batch(() => {
        setPicked(task);
        preferences.add(task.id);
        setSelectedIds((previous) => [...new Set([...previous, task.id])]);
        setReveal(task.id);
      });
    },
    remove: (id: string) => {
      if (picked()?.id === id) setPicked(undefined);
      setSelectedIds((previous) =>
        previous.filter((selected) => selected !== id)
      );
      preferences.remove(id);
    },
    reveal,
  };
}
