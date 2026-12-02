/**
 * @vitest-environment jsdom
 */

import 'fake-indexeddb/auto';
import { expect, it } from 'vitest';
import {
  ACCOUNT_SCOPED_STORES,
  accountScopedStoreName,
  deleteRetiredScopeStores,
} from './account-scoped-stores';

async function create(name: string) {
  await new Promise<void>((resolve, reject) => {
    const request = indexedDB.open(name, 1);
    request.onsuccess = () => {
      request.result.close();
      resolve();
    };
    request.onerror = () => reject(request.error);
  });
}

const names = async () =>
  (await indexedDB.databases()).flatMap((database) =>
    database.name ? [database.name] : []
  );

it("deletes only other scopes' account stores", async () => {
  const keep = crypto.randomUUID();
  const retired = crypto.randomUUID();
  const kept = [
    ...ACCOUNT_SCOPED_STORES.map((store) =>
      accountScopedStoreName(store, keep)
    ),
    'native-document-open-persist-v1',
    'channels-not-a-scope-persist-v1',
    `graphql-cache:${retired}`,
    'macro-recent-background-images',
  ];
  const deleted = ACCOUNT_SCOPED_STORES.map((store) =>
    accountScopedStoreName(store, retired)
  );
  for (const name of [...kept, ...deleted]) await create(name);

  expect(await deleteRetiredScopeStores(keep, keep)).toEqual({
    deleted: ACCOUNT_SCOPED_STORES.length,
    blocked: 0,
    failed: 0,
  });
  expect((await names()).sort()).toEqual([...kept].sort());
});

it('falls back to the given scope when databases cannot be listed', async () => {
  const keep = crypto.randomUUID();
  const retired = crypto.randomUUID();
  const name = accountScopedStoreName('channels', retired);
  await create(name);
  const list = indexedDB.databases;
  indexedDB.databases = () => Promise.reject(new Error('unsupported'));
  try {
    const result = await deleteRetiredScopeStores(keep, retired);
    expect(result.deleted).toBe(ACCOUNT_SCOPED_STORES.length);
  } finally {
    indexedDB.databases = list;
  }
  expect(await names()).not.toContain(name);
});
