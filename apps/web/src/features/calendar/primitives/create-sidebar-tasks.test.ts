import { type Accessor, createMemo, createRoot, createSignal } from 'solid-js';
import { describe, expect, it } from 'vitest';
import type { CalendarTaskItem } from '../utils/calendar-task-entity';
import {
  createSidebarTasks,
  type SidebarTaskQuery,
  type SidebarTaskSource,
} from './create-sidebar-tasks';

const item = (id: string, due?: Date): CalendarTaskItem => ({
  id,
  title: id,
  due,
  timed: false,
  completed: false,
  canceled: false,
  entity: {
    id,
    name: id,
    ownerId: 'macro|teammate@example.com',
    type: 'document',
    fileType: 'md',
    subType: { type: 'task' },
    properties: [],
  },
});

/** The one membership owner the list and the due card share. */
function membership() {
  const [ids, setIds] = createSignal<string[]>([]);
  return {
    ids,
    add: (id: string) => setIds((previous) => [...new Set([...previous, id])]),
    remove: (id: string) =>
      setIds((previous) => previous.filter((value) => value !== id)),
  };
}

function mountList() {
  return createRoot((dispose) => {
    const server = new Map(
      [
        item('teammate-dated', new Date(2026, 11, 18)),
        item('teammate-undated'),
      ].map((task) => [task.id, task])
    );
    // A by-id read keeps its last answer while a changed read is in flight.
    const [refetching, setRefetching] = createSignal(false);
    const createSource = (
      options: Accessor<SidebarTaskQuery>
    ): SidebarTaskSource => {
      const tasks = createMemo<readonly CalendarTaskItem[]>((previous) => {
        const { ids } = options();
        if (!ids) return [];
        if (refetching()) return previous;
        return ids.flatMap((id) => server.get(id) ?? []);
      }, []);
      return {
        tasks,
        loading: () => false,
        error: () => undefined,
        hasMore: () => false,
        loadingMore: () => false,
        loadMore: async () => undefined,
        refetch: async () => undefined,
      };
    };
    const preferences = membership();
    const list = createSidebarTasks(preferences, () => [], createSource);
    return { list, preferences, server, setRefetching, dispose };
  });
}

describe('createSidebarTasks', () => {
  it('drops a dated task removed outside the list at once, while its reads still answer', () => {
    const page = mountList();
    page.list.add(page.server.get('teammate-dated')!);
    page.list.add(page.server.get('teammate-undated')!);
    expect(page.list.source.tasks().map((task) => task.id)).toEqual([
      'teammate-undated',
      'teammate-dated',
    ]);

    page.setRefetching(true);
    page.preferences.remove('teammate-dated');

    expect(page.list.source.tasks().map((task) => task.id)).toEqual([
      'teammate-undated',
    ]);
    page.dispose();
  });
});
