import { makePersistedState } from '@app/lib/persistence';
import type { createUserScopedStorage } from '@core/util/userScopedStorage';
import { type Accessor, createMemo, createSignal } from 'solid-js';
import type { LastPipeline } from '../context/pipelines';

export function createLastPipeline(
  userId: Accessor<string | undefined>,
  storage: ReturnType<typeof createUserScopedStorage>
): LastPipeline {
  const persisted = createMemo(() => {
    const user = userId();
    return makePersistedState(createSignal<string>(), {
      storages: {
        restore: () => (user ? (storage.read(user) ?? undefined) : undefined),
        write: (value) => {
          if (!user) return;
          if (value) storage.write(user, value);
          else storage.remove(user);
        },
      },
    });
  });
  return {
    known: () => userId() !== undefined,
    id: () => persisted()[0](),
    remember: (id) => persisted()[1](id),
    forget: () => persisted()[1](undefined),
  };
}
