import { z } from 'zod';
import type { PersistenceStorage } from './make-persisted-state';

const dismissedIdSchema = z.string().min(1);

/**
 * A dismissed notice's id in localStorage under `storageKey`, shared by every
 * account on this device, for `makePersistedState`. Storage failures degrade
 * to not remembering the dismissal.
 */
export function dismissedIdStorage(
  storageKey: string
): PersistenceStorage<string | undefined> {
  return {
    restore: () => {
      try {
        const result = dismissedIdSchema.safeParse(
          localStorage.getItem(storageKey)
        );
        return result.success ? result.data : undefined;
      } catch {
        return undefined;
      }
    },
    write: (id) => {
      try {
        if (id) localStorage.setItem(storageKey, id);
        else localStorage.removeItem(storageKey);
      } catch {
        // Unavailable storage only loses the dismissal across reloads.
      }
    },
  };
}
