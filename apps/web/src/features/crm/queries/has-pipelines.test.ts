import { statusError } from '@core/util/safeFetch';
import type { AccessiblePipeline } from '@service-storage/generated/schemas/accessiblePipeline';
import { focusManager, QueryClient } from '@tanstack/solid-query';
import { err, ok } from 'neverthrow';
import { type Accessor, createRoot, createSignal } from 'solid-js';
import { afterEach, beforeEach, expect, it, onTestFinished, vi } from 'vitest';
import type { CrmQueryDependencies } from './dependencies';
import { crmKeys } from './keys';
import {
  createHasPipelines,
  createPipelinesSource,
  createPipelineTrashSource,
} from './pipelines';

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

/** The sidebar's pipeline list and the Trash, open together over one server. */
function openListAndTrash(server: {
  live: AccessiblePipeline[];
  trashed: AccessiblePipeline[];
  restore: CrmQueryDependencies['storage']['trashCrmPipeline'];
  /** Holds both lists' reads while set. */
  hold?: Promise<void>;
}) {
  const reads = { live: 0, trashed: 0 };
  const serverStorage = {
    ...storage,
    listCrmPipelines: async () => {
      reads.live += 1;
      await server.hold;
      return ok(server.live);
    },
    listTrashedCrmPipelines: async () => {
      reads.trashed += 1;
      await server.hold;
      return ok(server.trashed);
    },
    trashCrmPipeline: server.restore,
  };
  const feedback = { success: () => {}, failure: () => {} };
  const opened = createRoot((dispose) => {
    onTestFinished(dispose);
    return {
      list: createPipelinesSource(
        { storage: serverStorage, client, feedback },
        () => 'team'
      ),
      trash: createPipelineTrashSource(
        { storage: serverStorage, client },
        () => 'team'
      ),
    };
  });
  return { ...opened, reads };
}

const trashedPipeline: AccessiblePipeline = {
  ...pipeline,
  id: 'pipeline-b',
  grant: 'owner',
  trashedAt: '2026-12-11T10:00:00Z',
};

it('puts a restored pipeline back in the sidebar at once, where the server lists it, and out of the Trash', async () => {
  const first = { ...pipeline, id: 'pipeline-a' };
  const last = { ...pipeline, id: 'pipeline-c' };
  const restores: [string, boolean][] = [];
  const server = {
    live: [first, last],
    trashed: [trashedPipeline],
    hold: undefined as Promise<void> | undefined,
    restore: async (id: string, trashed: boolean) => {
      restores.push([id, trashed]);
      server.live = [first, { ...trashedPipeline, trashedAt: null }, last];
      server.trashed = [];
      return ok(undefined);
    },
  };
  const { list, trash, reads } = openListAndTrash(server);
  await vi.waitFor(() => expect(trash.query.data).toEqual([trashedPipeline]));
  await vi.waitFor(() => expect(list.pipelines()).toEqual([first, last]));

  // The server's next reads wait, so only the restore itself can show it.
  const held = Promise.withResolvers<void>();
  server.hold = held.promise;
  const before = { ...reads };
  expect(await trash.restore(trashedPipeline)).toBe('restored');

  expect(restores).toEqual([['pipeline-b', false]]);
  await vi.waitFor(() =>
    expect(reads).toEqual({
      live: before.live + 1,
      trashed: before.trashed + 1,
    })
  );
  expect(list.pipelines().map(({ id }) => id)).toEqual([
    'pipeline-a',
    'pipeline-b',
    'pipeline-c',
  ]);
  expect(list.pipelines()[1]?.trashedAt).toBeNull();
  expect(trash.query.data).toEqual([]);

  held.resolve();
  await vi.waitFor(() => expect(list.pipelines()).toEqual(server.live));
  expect(trash.query.data).toEqual([]);
});

it.each([
  ['gone', 404],
  ["no longer the viewer's to restore", 401],
])(
  'reads the Trash again when the pipeline to restore is %s, leaving the sidebar alone',
  async (_, status) => {
    const server = {
      live: [pipeline],
      trashed: [trashedPipeline],
      restore: async () => err([statusError(status)]),
    };
    const { list, trash, reads } = openListAndTrash(server);
    await vi.waitFor(() => expect(trash.query.data).toEqual([trashedPipeline]));
    await vi.waitFor(() => expect(list.pipelines()).toEqual([pipeline]));
    const before = { ...reads };

    server.trashed = [];
    expect(await trash.restore(trashedPipeline)).toBe('gone');

    await vi.waitFor(() => expect(trash.query.data).toEqual([]));
    expect(reads.trashed).toBe(before.trashed + 1);
    expect(list.pipelines()).toEqual([pipeline]);
  }
);
