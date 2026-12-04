import { SYSTEM_PROPERTY_IDS } from '@property/identifiers';
import type { PropertyApiValues } from '@property/types';
import { QueryClient } from '@tanstack/solid-query';
import { err, ok } from 'neverthrow';
import { createRoot } from 'solid-js';
import { afterEach, expect, it, vi } from 'vitest';
import { TASK_PROJECT_PROPERTY } from './task-project';

const mock = vi.hoisted(() => ({
  createTask: vi.fn(),
  saveProperty: vi.fn(),
}));
vi.mock('@block-md/util/taskComposerProperties', () => ({
  createTaskWithProperties: mock.createTask,
}));
vi.mock('@queries/properties/graphql/entity', () => ({
  createGraphqlBulkSaveEntityPropertiesMutation: () => ({
    isPending: false,
    mutateAsync: mock.saveProperty,
  }),
  refetchGraphqlInitiativeProperties: vi.fn(),
}));
vi.mock('@queries/properties/definitions', () => ({}));
vi.mock('@queries/soup/graphql/active-queries', () => ({
  refreshActiveGraphqlSoupQueries: vi.fn(async () => {}),
}));
vi.mock('@queries/activity/push-registry', () => ({
  registerActivityRevalidator: vi.fn(),
  revalidateActivityQueries: vi.fn(async () => {}),
}));
const removeSearchEntities = vi.hoisted(() => vi.fn());
vi.mock('@queries/soup/cache', () => ({ removeSearchEntities }));
vi.mock('./create-project', () => ({ createProjectMutation: () => ({}) }));
vi.mock('./project-soup', () => ({}));
vi.mock('./project-identity', () => ({}));

import { revalidateActivityQueries } from '@queries/activity/push-registry';
import { refreshActiveGraphqlSoupQueries } from '@queries/soup/graphql/active-queries';
import { soupKeys } from '@queries/soup/keys';
import { createProjectSources } from './project-sources';

afterEach(() => vi.clearAllMocks());

function commands() {
  const cache = new QueryClient();
  return createRoot((dispose) => {
    const sources = createProjectSources(
      {} as never,
      { client: () => ({}) as never },
      cache,
      () => 'viewer'
    );
    return { commands: sources.createCommands(), dispose };
  });
}

it("keeps the composer's Project and adds the project only when it's missing", async () => {
  mock.createTask.mockResolvedValue({ documentId: 'task' });
  const { commands: project, dispose } = commands();
  const history = vi.fn();
  const status: [string, PropertyApiValues] = [
    'status',
    { valueType: 'SELECT_STRING', values: ['done'] },
  ];
  const other: [string, PropertyApiValues] = [
    SYSTEM_PROPERTY_IDS.PROJECT,
    {
      valueType: 'ENTITY',
      refs: [{ entity_id: 'other', entity_type: 'INITIATIVE' }],
    },
  ];
  await project.createTask(
    'project',
    'Moved',
    '',
    [status, other],
    new Map(),
    history
  );
  expect(mock.createTask).toHaveBeenLastCalledWith(
    'Moved',
    '',
    [status, other],
    new Map(),
    history
  );

  await project.createTask(
    'project',
    'Ship it',
    '',
    [status],
    new Map(),
    history
  );
  expect(mock.createTask).toHaveBeenLastCalledWith(
    'Ship it',
    '',
    [
      status,
      [
        SYSTEM_PROPERTY_IDS.PROJECT,
        {
          valueType: 'ENTITY',
          refs: [{ entity_id: 'project', entity_type: 'INITIATIVE' }],
        },
      ],
    ],
    new Map(),
    history
  );
  dispose();
});

it('sets and clears each task Project property, reporting failures per task', async () => {
  mock.saveProperty.mockImplementation(
    async ({ properties: [{ entityId }] }) => ({
      error: entityId === 'locked' ? new Error('forbidden') : undefined,
    })
  );
  const { commands: project, dispose } = commands();
  const assigned = await project.assignTasks('project', ['task', 'locked']);
  expect(mock.saveProperty).toHaveBeenCalledWith({
    properties: [
      {
        entityType: 'TASK',
        entityId: 'task',
        property: TASK_PROJECT_PROPERTY,
        apiValues: {
          valueType: 'ENTITY',
          refs: [{ entity_id: 'project', entity_type: 'INITIATIVE' }],
        },
      },
    ],
  });
  expect(assigned.map((result) => [result.taskId, !!result.error])).toEqual([
    ['task', false],
    ['locked', true],
  ]);

  mock.saveProperty.mockClear();
  await project.assignTasks(undefined, ['task']);
  expect(mock.saveProperty).toHaveBeenCalledWith({
    properties: [
      expect.objectContaining({
        entityId: 'task',
        apiValues: { valueType: 'ENTITY', refs: null },
      }),
    ],
  });
  dispose();
});

it.each([
  ['refreshes', undefined, true],
  ['leaves cache-maintained', { disabled: false }, false],
] as const)(
  '%s shared list rows after a rename',
  async (_, host, refetched) => {
    const cache = new QueryClient();
    const key = soupKeys.recentlyViewed({ limit: 1 }).queryKey;
    cache.setQueryData(key, { pages: [] });
    const search = soupKeys.search({ body: 'launch' } as never).queryKey;
    cache.setQueryData(search, { pages: [] });
    const { rename, dispose } = createRoot((dispose) => ({
      rename: createProjectSources(
        { update: async () => ok(undefined) } as never,
        { client: () => ({}) as never, cacheHost: () => host as never },
        cache,
        () => 'viewer'
      ).createCommands().rename,
      dispose,
    }));

    await rename('launch', 'Launch v2');

    expect(cache.getQueryState(key)?.isInvalidated).toBe(refetched);
    expect(cache.getQueryState(search)?.isInvalidated).toBe(true);
    dispose();
  }
);

it('drops deleted projects from cached Search pages after the refetch', async () => {
  const cache = new QueryClient();
  const { deleteMany, dispose } = createRoot((dispose) => ({
    deleteMany: createProjectSources(
      {
        delete: async (id: string) =>
          id === 'b' ? err([{ code: 'denied' }]) : ok(undefined),
      } as never,
      { client: () => ({}) as never, cacheHost: () => undefined },
      cache,
      () => 'viewer'
    ).createCommands().deleteMany,
    dispose,
  }));

  expect(await deleteMany(['a', 'b'])).toEqual(['b']);

  expect(removeSearchEntities).toHaveBeenCalledOnce();
  const [ids, matches] = removeSearchEntities.mock.calls[0] ?? [];
  expect(ids).toEqual(new Set(['a']));
  expect(matches({ type: 'project' })).toBe(true);
  expect(matches({ type: 'document' })).toBe(false);
  dispose();
});

type PageCacheHost = {
  deleteRecords(keys: string[]): Promise<unknown>;
  isReady?(): boolean;
  disabled?: boolean;
};

function pageDelete(host: PageCacheHost = { deleteRecords: async () => ({}) }) {
  const cache = new QueryClient();
  return createRoot((dispose) => ({
    remove: createProjectSources(
      {
        delete: async (id: string) =>
          id === 'refused' ? err([{ code: 'denied' }]) : ok(undefined),
      } as never,
      {
        client: () => ({}) as never,
        cacheHost: () => host as never,
      },
      cache,
      () => 'viewer'
    ).createCommands().delete,
    dispose,
  }));
}

it('drops a project its page deleted from the cache before answering', async () => {
  let drop = () => {};
  const deleteRecords = vi.fn(
    () =>
      new Promise<unknown>((resolve) => {
        drop = () => resolve({});
      })
  );
  const { remove, dispose } = pageDelete({ deleteRecords });

  let answered = false;
  const removal = (async () => {
    await remove('launch');
    answered = true;
  })();
  await vi.waitFor(() =>
    expect(deleteRecords).toHaveBeenCalledWith(['GraphqlSoupInitiative:launch'])
  );
  expect(answered).toBe(false);

  drop();
  await removal;
  expect(answered).toBe(true);
  dispose();
});

it("answers a project page's delete when the cache cannot drop it", async () => {
  const { remove, dispose } = pageDelete({
    deleteRecords: async () => {
      throw new Error('cache unavailable');
    },
  });

  await expect(remove('launch')).resolves.toBeUndefined();
  dispose();
});

it("answers a project page's delete without waiting for a cache still opening", async () => {
  const deleteRecords = vi.fn(() => new Promise<unknown>(() => {}));
  const { remove, dispose } = pageDelete({
    deleteRecords,
    isReady: () => false,
  });

  await expect(remove('launch')).resolves.toBeUndefined();
  expect(deleteRecords).toHaveBeenCalledWith(['GraphqlSoupInitiative:launch']);
  dispose();
});

it("answers a project page's delete when an open cache is slow to drop it", async () => {
  vi.useFakeTimers({ toFake: ['setTimeout', 'clearTimeout'] });
  try {
    let asked = () => {};
    const dropAsked = new Promise<void>((resolve) => {
      asked = resolve;
    });
    const deleteRecords = vi.fn(() => {
      asked();
      return new Promise<unknown>(() => {});
    });
    const { remove, dispose } = pageDelete({
      deleteRecords,
      isReady: () => true,
    });

    let answered = false;
    const removal = (async () => {
      await remove('launch');
      answered = true;
    })();
    await dropAsked;
    await vi.advanceTimersByTimeAsync(999);
    expect(answered).toBe(false);

    await vi.advanceTimersByTimeAsync(1);
    await removal;
    expect(answered).toBe(true);
    dispose();
  } finally {
    vi.useRealTimers();
  }
});

it("answers a project page's delete without asking a paused cache to drop it", async () => {
  const deleteRecords = vi.fn(async () => ({}));
  const { remove, dispose } = pageDelete({ deleteRecords, disabled: true });

  await expect(remove('launch')).resolves.toBeUndefined();
  expect(deleteRecords).not.toHaveBeenCalled();
  dispose();
});

it("answers a project page's own delete before its refresh lands", async () => {
  let land = () => {};
  vi.mocked(revalidateActivityQueries).mockImplementationOnce(
    () =>
      new Promise<void>((resolve) => {
        land = resolve;
      })
  );
  const { remove, dispose } = pageDelete();

  let answered = false;
  const removal = (async () => {
    await remove('launch');
    answered = true;
  })();
  await vi.waitFor(() => expect(answered).toBe(true));
  await removal;
  expect(removeSearchEntities).toHaveBeenCalledOnce();
  expect(removeSearchEntities).toHaveBeenLastCalledWith(
    new Set(['launch']),
    expect.any(Function)
  );

  // Search's refetch can still return it, so it drops again once read.
  land();
  await vi.waitFor(() => expect(removeSearchEntities).toHaveBeenCalledTimes(2));
  expect(removeSearchEntities).toHaveBeenLastCalledWith(
    new Set(['launch']),
    expect.any(Function)
  );
  dispose();
});

it("rejects a project page's refused delete without reading again", async () => {
  const deleteRecords = vi.fn(async () => ({}));
  const { remove, dispose } = pageDelete({ deleteRecords });

  await expect(remove('refused')).rejects.toThrow();
  expect(revalidateActivityQueries).not.toHaveBeenCalled();
  expect(removeSearchEntities).not.toHaveBeenCalled();
  expect(deleteRecords).not.toHaveBeenCalled();
  dispose();
});

it('reads again only the projects a write names, and only unmaintained lists', async () => {
  mock.saveProperty.mockResolvedValue({});
  const client = {};
  const cache = new QueryClient();
  const { commands: project, dispose } = createRoot((dispose) => ({
    commands: createProjectSources(
      {
        update: async () => ok(undefined),
        delete: async () => ok(undefined),
      } as never,
      { client: () => client as never, cacheHost: () => undefined },
      cache,
      () => 'viewer'
    ).createCommands(),
    dispose,
  }));
  const named = () =>
    vi.mocked(revalidateActivityQueries).mock.calls.map(([, ids]) => ids);

  await project.rename('launch', 'Launch v2');
  await project.deleteMany(['a', 'b']);
  await project.assignTasks('launch', ['task']);
  expect(named()).toEqual([
    new Set(['launch']),
    new Set(['a', 'b']),
    new Set(['launch']),
  ]);
  for (const [options] of vi.mocked(refreshActiveGraphqlSoupQueries).mock
    .calls) {
    expect(options).toEqual({ unmaintainedOnly: true });
  }

  // Clearing tasks' project cannot name the projects they leave.
  vi.mocked(revalidateActivityQueries).mockClear();
  await project.assignTasks(undefined, ['task']);
  expect(named()).toEqual([null]);
  dispose();
});
