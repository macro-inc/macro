import { storageServiceClient } from '@service-storage/client';
import type { AccessiblePipeline } from '@service-storage/generated/schemas/accessiblePipeline';
import { cleanup, render, waitFor } from '@solidjs/testing-library';
import { QueryClient, QueryClientProvider } from '@tanstack/solid-query';
import { ok } from 'neverthrow';
import { type Accessor, createSignal } from 'solid-js';
import { afterEach, beforeEach, expect, it, vi } from 'vitest';
import { crmKeys } from './keys';
import { useHasPipelines } from './pipelines';

vi.mock('@service-storage/client', () => ({
  storageServiceClient: { listCrmPipelines: vi.fn() },
}));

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
const list = vi.mocked(storageServiceClient.listCrmPipelines);
const key = crmKeys.pipelines('team').queryKey;
let client: QueryClient;

beforeEach(() => {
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
});
afterEach(() => {
  cleanup();
  client.clear();
  showPage('visible');
  vi.clearAllMocks();
});

function showPage(state: DocumentVisibilityState) {
  Object.defineProperty(document, 'visibilityState', {
    configurable: true,
    get: () => state,
  });
  window.dispatchEvent(new Event('visibilitychange'));
}

function returnToApp() {
  showPage('hidden');
  showPage('visible');
}

function mount(teamId: Accessor<string | undefined>) {
  let has!: Accessor<boolean>;
  render(() => (
    <QueryClientProvider client={client}>
      {(() => {
        has = useHasPipelines(teamId);
        return null;
      })()}
    </QueryClientProvider>
  ));
  return () => has();
}

it('reads nothing until a team is given', async () => {
  list.mockResolvedValue(ok([pipeline]));
  const [team, setTeam] = createSignal<string>();
  const has = mount(team);
  expect(has()).toBe(false);
  expect(list).not.toHaveBeenCalled();
  setTeam('team');
  await waitFor(() => expect(has()).toBe(true));
  expect(list).toHaveBeenCalledOnce();
});

it('follows a share and an unshare when the app regains focus', async () => {
  list.mockResolvedValue(ok([]));
  const has = mount(() => 'team');
  await waitFor(() => expect(client.getQueryData(key)).toEqual([]));
  expect(has()).toBe(false);

  list.mockResolvedValue(ok([pipeline]));
  returnToApp();
  await waitFor(() => expect(has()).toBe(true));

  list.mockResolvedValue(ok([]));
  returnToApp();
  await waitFor(() => expect(has()).toBe(false));
  expect(list).toHaveBeenCalledTimes(3);
});
