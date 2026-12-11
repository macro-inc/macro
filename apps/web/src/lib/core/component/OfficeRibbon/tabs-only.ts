import type { PersistenceStorage } from '@app/lib/persistence';
import { useOptionalUserContext } from '@core/context/user';
import { createUserScopedStorage } from '@core/util/userScopedStorage';
import { type Accessor, createMemo } from 'solid-js';

export type RibbonTabsOnlyStore = ReturnType<typeof createUserScopedStorage>;

/**
 * Creates a user-scoped store for an editor's Show-tabs-only preference.
 * Each editor owns its own storage key; renaming a key drops saved settings.
 */
export function createRibbonTabsOnlyStore(
  storageKey: string
): RibbonTabsOnlyStore {
  return createUserScopedStorage(storageKey);
}

/**
 * Remembers, per person on this device, whether an editor's ribbon shows
 * tabs only. Nothing is kept for someone not signed in.
 */
export function createRibbonTabsOnlyStorage(
  store: RibbonTabsOnlyStore,
  userId: string | undefined
): PersistenceStorage<boolean> | undefined {
  if (!userId) return undefined;
  return {
    restore: () => {
      const stored = store.read(userId);
      return stored === null ? undefined : stored === 'true';
    },
    write: (on) => store.write(userId, String(on)),
  };
}

/** Reactive `createRibbonTabsOnlyStorage` for the person signed in, if any. */
export function useRibbonTabsOnlyStorage(
  store: () => RibbonTabsOnlyStore | undefined
): Accessor<PersistenceStorage<boolean> | undefined> {
  const user = useOptionalUserContext();
  return createMemo(() => {
    const active = store();
    return active
      ? createRibbonTabsOnlyStorage(active, user?.userId())
      : undefined;
  });
}
