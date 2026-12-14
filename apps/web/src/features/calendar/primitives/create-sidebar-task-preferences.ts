import { makePersistedState } from '@app/lib/persistence';
import { beginInteraction } from '@app/observability/flow';
import { createUserScopedStorage } from '@core/util/userScopedStorage';
import { type Accessor, createMemo, createSignal } from 'solid-js';
import { z } from 'zod';
import type { CalendarTaskSurface } from '../hooks/use-calendar-task-actions';

const schema = z.array(z.string());

/** Sidebar membership is a per-user, per-browser preference, like collapsed sections. */
export function createSidebarTaskPreferences(
  userId: Accessor<string | undefined>
) {
  const storage = createUserScopedStorage('calendar-added-tasks:v1');
  const state = createMemo(() => {
    const viewer = userId();
    return makePersistedState(createSignal<string[]>([]), {
      storages: {
        restore: () => {
          const raw = viewer && storage.read(viewer);
          if (!raw) return undefined;
          const parsed = schema.safeParse(JSON.parse(raw));
          return parsed.success ? [...new Set(parsed.data)] : undefined;
        },
        write: (ids) => {
          if (viewer) storage.write(viewer, JSON.stringify(ids));
        },
      },
    });
  });
  const change = (
    id: string,
    added: boolean,
    surface: CalendarTaskSurface = 'sidebar'
  ) => {
    if (!userId()) return;
    const interaction = beginInteraction(
      added ? 'calendar.tasks.add' : 'calendar.tasks.remove',
      {
        attributes: { 'task.id': id, 'calendar.tasks.surface': surface },
      }
    );
    try {
      state()[1]((ids) =>
        added ? [...new Set([...ids, id])] : ids.filter((value) => value !== id)
      );
    } finally {
      interaction.end();
    }
  };
  return {
    ids: () => state()[0](),
    add: (id: string) => change(id, true),
    remove: (id: string, surface?: CalendarTaskSurface) =>
      change(id, false, surface),
  };
}
