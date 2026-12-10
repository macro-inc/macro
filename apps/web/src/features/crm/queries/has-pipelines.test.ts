import type { AccessiblePipeline } from '@service-storage/generated/schemas/accessiblePipeline';
import { focusManager, QueryClient } from '@tanstack/solid-query';
import { ok } from 'neverthrow';
import { type Accessor, createRoot, createSignal } from 'solid-js';
import { afterEach, beforeEach, expect, it, onTestFinished, vi } from 'vitest';
import { crmKeys } from './keys';
import { createHasPipelines, createPipelinesSource } from './pipelines';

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
  createCrmPipeline: async () => ok(pipeline),
  renameCrmPipeline: async () => ok(undefined),
  trashCrmPipeline: async () => ok(undefined),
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

function hasPipelines(teamId: Accessor<string | undefined>) {
  return createRoot((dispose) => {
    onTestFinished(dispose);
    return createHasPipelines({ storage, client }, teamId);
  });
}

function returnToApp() {
  focusManager.setFocused(false);
  focusManager.setFocused(true);
}

it('reads nothing until a team is given', async () => {
  shared = [pipeline];
  const [team, setTeam] = createSignal<string>();
  const has = hasPipelines(team);
  expect(has()).toBe(false);
  expect(reads).toBe(0);
  setTeam('team');
  await vi.waitFor(() => expect(has()).toBe(true));
  expect(reads).toBe(1);
});

it('follows a share and an unshare when the app regains focus', async () => {
  const has = hasPipelines(() => 'team');
  await vi.waitFor(() =>
    expect(client.getQueryData(crmKeys.pipelines('team').queryKey)).toEqual([])
  );
  expect(has()).toBe(false);

  shared = [pipeline];
  returnToApp();
  await vi.waitFor(() => expect(has()).toBe(true));

  shared = [];
  returnToApp();
  await vi.waitFor(() => expect(has()).toBe(false));
  expect(reads).toBe(3);
});

it('reads the list again when Customers opens, so a pipeline created elsewhere since shows', async () => {
  const feedback = { success: () => {}, failure: () => {} };
  const open = () =>
    createRoot((dispose) => ({
      dispose,
      source: createPipelinesSource(
        { storage, client, feedback },
        () => 'team'
      ),
    }));
  const first = open();
  await vi.waitFor(() => expect(first.source.readAt()).toBeDefined());
  expect(first.source.pipelines()).toEqual([]);
  first.dispose();

  shared = [pipeline];
  const reopened = open();
  onTestFinished(reopened.dispose);
  await vi.waitFor(() =>
    expect(reopened.source.pipelines()).toEqual([pipeline])
  );
  expect(reads).toBe(2);
});
