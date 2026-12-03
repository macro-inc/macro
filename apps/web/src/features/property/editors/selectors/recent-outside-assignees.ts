import { makePersistedState } from '@app/lib/persistence';
import { createUserScopedStorage } from '@core/util/userScopedStorage';
import { createSignal } from 'solid-js';
import { z } from 'zod';

const RECENT_OUTSIDE_ASSIGNEE_LIMIT = 8;
const RECENT_OUTSIDE_ASSIGNEES_KEY = 'macro:assignees:recent-outside:v1';
const STORED_IDS = z.array(z.string());

function readRecentOutsideAssignees(
  storage: ReturnType<typeof createUserScopedStorage>,
  userId: string | undefined
): string[] | undefined {
  if (!userId) return;
  const raw = storage.read(userId);
  if (!raw) return;
  try {
    const stored = STORED_IDS.safeParse(JSON.parse(raw));
    if (stored.success)
      return stored.data.slice(0, RECENT_OUTSIDE_ASSIGNEE_LIMIT);
  } catch {
    return;
  }
}

/**
 * People outside the team the viewer assigned, newest first, kept for the
 * signed-in user on this device.
 */
export function createRecentOutsideAssignees(userId: string | undefined) {
  const storage = createUserScopedStorage(RECENT_OUTSIDE_ASSIGNEES_KEY);
  const [ids, setIds] = makePersistedState(createSignal<string[]>([]), {
    storages: {
      restore: () => readRecentOutsideAssignees(storage, userId),
      write: (value) => {
        if (userId) storage.write(userId, JSON.stringify(value));
      },
    },
  });

  return {
    ids,
    /** Picks up what pickers elsewhere saved since this one was created. */
    reload: () => setIds(readRecentOutsideAssignees(storage, userId) ?? []),
    remember: (picked: readonly string[]) => {
      if (picked.length === 0) return;
      // Another open picker may have saved since this one was created.
      const saved = readRecentOutsideAssignees(storage, userId) ?? ids();
      setIds(
        [...picked, ...saved.filter((id) => !picked.includes(id))].slice(
          0,
          RECENT_OUTSIDE_ASSIGNEE_LIMIT
        )
      );
    },
  };
}
