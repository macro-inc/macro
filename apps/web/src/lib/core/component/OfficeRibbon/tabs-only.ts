import type { PersistenceStorage } from '@app/lib/persistence';
import { useOptionalUserContext } from '@core/context/user';
import { createUserScopedStorage } from '@core/util/userScopedStorage';

/** One key per editor: PowerPoint's predates the shared ribbon. */
const STORES = {
  pptx: createUserScopedStorage('pptx-ribbon-tabs-only-v1'),
  spreadsheet: createUserScopedStorage('spreadsheet-ribbon-tabs-only-v1'),
  docx: createUserScopedStorage('docx-ribbon-tabs-only-v1'),
};

export type RibbonEditor = keyof typeof STORES;

/**
 * Remembers, per person on this device and per editor, whether the ribbon
 * shows tabs only. Nothing is kept for someone not signed in.
 */
export function ribbonTabsOnlyStorage(
  editor: RibbonEditor,
  userId: string | undefined
): PersistenceStorage<boolean> | undefined {
  if (!userId) return undefined;
  const store = STORES[editor];
  return {
    restore: () => {
      const stored = store.read(userId);
      return stored === null ? undefined : stored === 'true';
    },
    write: (on) => store.write(userId, String(on)),
  };
}

/** `ribbonTabsOnlyStorage` for the person signed in, if any. */
export function useRibbonTabsOnlyStorage(editor: RibbonEditor) {
  return ribbonTabsOnlyStorage(editor, useOptionalUserContext()?.userId());
}
