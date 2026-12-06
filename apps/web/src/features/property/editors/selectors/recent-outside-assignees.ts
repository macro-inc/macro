import { makePersistedState } from '@app/lib/persistence';
import { createUserScopedStorage } from '@core/util/userScopedStorage';
import { type Accessor, createSignal, untrack } from 'solid-js';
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
 * signed-in user on this device. `userId` is read on every read and write, so
 * the store follows a user who signs in after it is created.
 */
export function createRecentOutsideAssignees(
  userId: Accessor<string | undefined>
) {
  const storage = createUserScopedStorage(RECENT_OUTSIDE_ASSIGNEES_KEY);
  const saved = () => readRecentOutsideAssignees(storage, userId());
  const [ids, setIds] = makePersistedState(createSignal<string[]>([]), {
    storages: {
      restore: () => untrack(saved),
      write: (value) => {
        const user = untrack(userId);
        if (user) storage.write(user, JSON.stringify(value));
      },
    },
  });

  return {
    ids,
    /** What the signed-in user has saved, read now; tracks only the user. */
    saved: () => saved() ?? [],
    /** Picks up what pickers elsewhere saved since this one was created. */
    reload: () => setIds(untrack(saved) ?? []),
    remember: (picked: readonly string[]) => {
      if (picked.length === 0) return;
      // Another open picker may have saved since this one was created.
      const current = untrack(saved) ?? [];
      setIds(
        [...picked, ...current.filter((id) => !picked.includes(id))].slice(
          0,
          RECENT_OUTSIDE_ASSIGNEE_LIMIT
        )
      );
    },
  };
}
