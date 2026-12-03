import type { AccessiblePipeline } from '@service-storage/generated/schemas/accessiblePipeline';
import {
  focusManager,
  QueryClient,
  QueryObserver,
} from '@tanstack/solid-query';
import { ok } from 'neverthrow';
import { afterEach, beforeEach, expect, it, vi } from 'vitest';
import { watchedPipelinesQueryOptions } from './pipelines';

const pipeline: AccessiblePipeline = {
  id: 'pipeline',
  teamId: 'team',
  name: 'Example pipeline',
  userId: 'owner',
  recordType: 'company',
  databaseId: 'database',
  tableId: 'records',
  primaryColumnId: 'company',
  sharing: 'private',
  grant: 'view',
  commercialFields: {},
  createdAt: '2026-10-01T00:00:00Z',
  trashedAt: null,
};

let client: QueryClient;
let shared: AccessiblePipeline[];
let reads: number;
const storage = {
  listCrmPipelines: async () => {
    reads += 1;
    return ok(shared);
  },
};

beforeEach(() => {
  shared = [];
  reads = 0;
  // The app's defaults, which leave a read alone for five minutes and on focus.
  client = new QueryClient({
    defaultOptions: {
      queries: {
        retry: false,
        staleTime: 5 * 60 * 1000,
        refetchOnWindowFocus: false,
      },
    },
  });
  // As the app's provider does, so focus and reconnect reach its queries.
  client.mount();
});
afterEach(() => {
  client.unmount();
  client.clear();
  focusManager.setFocused(undefined);
});

function watch(teamId: string | undefined) {
  const observer = new QueryObserver(
    client,
    watchedPipelinesQueryOptions({ storage }, teamId)
  );
  const unsubscribe = observer.subscribe(() => {});
  return {
    names: () => observer.getCurrentResult().data?.map((p) => p.name),
    unsubscribe,
  };
}

function returnToApp() {
  focusManager.setFocused(false);
  focusManager.setFocused(true);
}

it('reads nothing until a team is given', () => {
  shared = [pipeline];
  const list = watch(undefined);
  expect(list.names()).toBeUndefined();
  expect(reads).toBe(0);
  list.unsubscribe();
});

it('follows a share and an unshare when the app regains focus', async () => {
  const list = watch('team');
  await vi.waitFor(() => expect(list.names()).toEqual([]));

  shared = [pipeline];
  returnToApp();
  await vi.waitFor(() => expect(list.names()).toEqual(['Example pipeline']));

  shared = [];
  returnToApp();
  await vi.waitFor(() => expect(list.names()).toEqual([]));
  expect(reads).toBe(3);
  list.unsubscribe();
});
