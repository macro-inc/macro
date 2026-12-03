import { createPersistenceKey } from '../persistence';

/**
 * Query stores named after the cache scope. Each scope's stores hold one
 * signed-in account's records; a scope stops being read once logout rotates
 * it, so its stores are deleted rather than kept for a later session.
 */
export const ACCOUNT_SCOPED_STORES = [
  'channels',
  'email-threads',
  'soup-list-queries',
  'calendar',
  'user-info',
  'user-name-self',
] as const;

export type AccountScopedStore = (typeof ACCOUNT_SCOPED_STORES)[number];

export const accountScopedStoreName = (
  store: AccountScopedStore,
  scope: string
): string => createPersistenceKey(`${store}-${scope}`, 1);

// App scopes are UUIDs (`@graphql-cache/scope`), so no other database matches.
const SCOPED_NAME = new RegExp(
  `^(?:${ACCOUNT_SCOPED_STORES.join('|')})-([0-9a-f]{8}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{12})-persist-v\\d+$`,
  'i'
);

type Deletion = 'deleted' | 'blocked' | 'failed';

export type RetiredStoreCleanup = Readonly<{
  deleted: number;
  /** Still held open by another connection; the browser deletes them once it closes. */
  blocked: number;
  failed: number;
}>;

function deleteDatabase(name: string): Promise<Deletion> {
  return new Promise((resolve) => {
    try {
      const request = indexedDB.deleteDatabase(name);
      let settled = false;
      const settle = (outcome: Deletion) => (event: Event) => {
        // Kept after `blocked`: the queued request can still fail later.
        if (event.type === 'error') event.preventDefault();
        if (settled) return;
        settled = true;
        resolve(outcome);
      };
      request.onsuccess = settle('deleted');
      request.onerror = settle('failed');
      request.onblocked = settle('blocked');
    } catch {
      resolve('failed');
    }
  });
}

async function storedNames(fallbackScope: string): Promise<string[]> {
  try {
    if (typeof indexedDB.databases === 'function') {
      return (await indexedDB.databases()).flatMap((database) =>
        database.name ? [database.name] : []
      );
    }
  } catch {
    // Fall through to the names this page knows.
  }
  return ACCOUNT_SCOPED_STORES.map((store) =>
    accountScopedStoreName(store, fallbackScope)
  );
}

/**
 * Deletes the scoped query stores of every cache scope except `keep`, the one
 * the next session reads. `fallbackScope` names the stores to try when the
 * browser cannot list its databases. Never rejects; a deletion another
 * connection blocks settles at once and stays queued in the browser, and the
 * next session never opens a retired scope's stores.
 */
export async function deleteRetiredScopeStores(
  keep: string,
  fallbackScope: string
): Promise<RetiredStoreCleanup> {
  const retired = (await storedNames(fallbackScope)).filter((name) => {
    const scope = SCOPED_NAME.exec(name)?.[1];
    return scope !== undefined && scope.toLowerCase() !== keep.toLowerCase();
  });
  const outcomes = await Promise.all(retired.map(deleteDatabase));
  const count = (outcome: Deletion) =>
    outcomes.filter((result) => result === outcome).length;
  return {
    deleted: count('deleted'),
    blocked: count('blocked'),
    failed: count('failed'),
  };
}
