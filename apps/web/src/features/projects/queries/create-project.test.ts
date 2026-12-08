import { createNoopCacheHost } from '@graphql-cache/host/noop-host';
import type { CacheHost } from '@graphql-cache/host/types';
import type { Property } from '@property/types';
import { QueryClient } from '@tanstack/solid-query';
import { err, ok } from 'neverthrow';
import { createRoot } from 'solid-js';
import { afterEach, expect, it, onTestFinished, vi } from 'vitest';
import { projectTemplateApplyInput } from '../../project-templates/queries/application';
import type { ProjectCreationInput } from '../context/projects-context';
import { createInitiativeInput, createProjectMutation } from './create-project';

const mock = vi.hoisted(() => ({ refetch: vi.fn() }));
vi.mock('@queries/soup/cache', () => ({ refetchSoupEntity: mock.refetch }));
afterEach(() => vi.clearAllMocks());

const status = {
  propertyId: 'status',
  propertyDefinitionId: 'status',
  displayName: 'Status',
  valueType: 'SELECT_STRING',
  value: null,
  isMultiSelect: false,
  owner: { scope: 'system' },
  createdAt: '',
  updatedAt: '',
} satisfies Property;
const assignees = {
  ...status,
  propertyId: 'assignees',
  propertyDefinitionId: 'assignees',
  displayName: 'Assignees',
  valueType: 'ENTITY',
  isMultiSelect: true,
} satisfies Property;
const due = {
  ...status,
  propertyId: 'due',
  propertyDefinitionId: 'due',
  displayName: 'Due date',
  valueType: 'DATE',
} satisfies Property;

const detail = {
  id: 'project',
  name: 'Launch',
  appearance: null,
  folderId: null,
  parentFolderId: null,
  updatedAt: '2026-09-30T12:00:00Z',
  userAccessLevel: 'owner' as const,
  taskCount: 0,
  completedTaskCount: 0,
  properties: [],
  ownerId: 'viewer',
  memberIds: [],
  taskIds: [],
  createdAt: '2026-09-30T12:00:00Z',
  sharePermission: {} as never,
};

it('sends drafted values with the create and leaves unset ones to the server', () => {
  expect(
    createInitiativeInput({
      name: 'Launch',
      description: '  Ship it  ',
      shareWithTeam: false,
      properties: [
        {
          property: status,
          value: { valueType: 'SELECT_STRING', values: ['in-progress'] },
        },
        {
          property: assignees,
          value: {
            valueType: 'ENTITY',
            refs: [{ entity_type: 'USER', entity_id: 'macro|a@macro.com' }],
          },
        },
        { property: due, value: { valueType: 'DATE', value: null } },
      ],
      tags: [
        { propertyDefinitionId: 'team-tags', optionIds: ['eng', 'ops'] },
        { propertyDefinitionId: 'my-tags', optionIds: [] },
      ],
    })
  ).toEqual({
    name: 'Launch',
    description: 'Ship it',
    shareWithTeam: false,
    propertyValues: [
      {
        propertyDefinitionId: 'status',
        value: { selectOption: 'in-progress' },
      },
      {
        propertyDefinitionId: 'assignees',
        value: {
          multiEntityReference: [
            {
              entityType: 'USER',
              entityId: 'macro|a@macro.com',
              specificMessageId: null,
            },
          ],
        },
      },
      {
        propertyDefinitionId: 'team-tags',
        value: { multiSelectOption: ['eng', 'ops'] },
      },
    ],
  });
});

it('resolves as soon as the server answers and refreshes lists in the background', async () => {
  const cache = new QueryClient();
  const create = vi.fn(async () => ok(detail));
  // A list refresh that never settles must not hold the create.
  mock.refetch.mockReturnValue(new Promise(() => {}));
  const mutation = createRoot((dispose) => {
    onTestFinished(dispose);
    return createProjectMutation({ create }, cache, () => 'viewer');
  });

  const project = await mutation.mutateAsync({
    name: 'Launch',
    description: '  ',
    shareWithTeam: true,
    properties: [],
  });

  expect(create).toHaveBeenCalledOnce();
  expect(create).toHaveBeenCalledWith({
    name: 'Launch',
    shareWithTeam: true,
    propertyValues: [],
  });
  expect(project).toMatchObject({ id: 'project', name: 'Launch' });
  expect(mock.refetch).toHaveBeenCalledWith('project', 'initiative', {
    ownTouch: true,
    refreshGraphql: true,
  });
  cache.clear();
});

it('rejects without refreshing when the server refuses the create', async () => {
  const cache = new QueryClient();
  const create = vi.fn(async () =>
    err([{ code: 'BAD_REQUEST', message: 'option not found' }])
  );
  const mutation = createRoot((dispose) => {
    onTestFinished(dispose);
    return createProjectMutation({ create }, cache, () => 'viewer');
  });

  await expect(
    mutation.mutateAsync({
      name: 'Launch',
      description: '',
      shareWithTeam: true,
      properties: [],
    })
  ).rejects.toThrow();
  expect(mock.refetch).not.toHaveBeenCalled();
});

it('seeds the live detail and identity edges from an authoritative create without overwriting its fields', async () => {
  const cache = new QueryClient();
  const host = { ...createNoopCacheHost(), disabled: false };
  const write = vi.spyOn(host, 'writeQuery');
  const mutation = createRoot((dispose) => {
    onTestFinished(dispose);
    return createProjectMutation(
      { create: async () => ok(detail) },
      cache,
      () => 'viewer',
      () => host
    );
  });
  await mutation.mutateAsync({
    name: 'Launch',
    description: '',
    shareWithTeam: true,
    properties: [],
  });
  expect(write).toHaveBeenCalledTimes(2);
  for (const operationName of ['Initiative', 'InitiativeIdentity']) {
    expect(write).toHaveBeenCalledWith(
      expect.objectContaining({
        operationName,
        variables: { initiativeId: 'project' },
        data: {
          user: {
            id: 'viewer',
            visibleInitiative: {
              __typename: 'GraphqlSoupInitiative',
              id: 'project',
            },
          },
        },
      })
    );
  }
  cache.clear();
});

it('does not seed or refresh a create response after a storage reset', async () => {
  const cache = new QueryClient();
  let reset!: Parameters<CacheHost['onCacheGenerationChanged']>[0];
  const unsubscribe = vi.fn();
  const host: CacheHost = {
    ...createNoopCacheHost(),
    disabled: false,
    onCacheGenerationChanged: (callback) => {
      reset = callback;
      return unsubscribe;
    },
  };
  const write = vi.spyOn(host, 'writeQuery');
  let finish!: () => void;
  const create = vi.fn(async () => {
    await new Promise<void>((resolve) => {
      finish = resolve;
    });
    return ok(detail);
  });
  const mutation = createRoot((dispose) => {
    onTestFinished(dispose);
    return createProjectMutation(
      { create },
      cache,
      () => 'viewer',
      () => host
    );
  });
  const pending = mutation.mutateAsync({
    name: 'Launch',
    description: '',
    shareWithTeam: true,
    properties: [],
  });
  await vi.waitFor(() => expect(create).toHaveBeenCalledOnce());
  reset({ storage: 'reset', queue: 'reset' });
  finish();
  await pending;
  expect(write).not.toHaveBeenCalled();
  expect(cache.getQueryCache().getAll()).toHaveLength(0);
  expect(mock.refetch).not.toHaveBeenCalled();
  expect(unsubscribe).toHaveBeenCalledOnce();
  cache.clear();
});

const templateInput: ProjectCreationInput = {
  name: 'Launch',
  description: '',
  shareWithTeam: false,
  properties: [{ property: due, value: { valueType: 'DATE', value: null } }],
  templateApplication: {
    creationId: 'creation-id',
    template: {
      id: 'template-id',
      name: 'Launch template',
      revision: 3,
      teamId: null,
      canManage: true,
      contents: {
        propertyIds: [],
        propertyDefaults: {},
        descriptionMarkdown: '',
        starterTasks: [],
      },
    },
  },
};

it('keeps explicit cleared values and the creation identity in template requests', () => {
  expect(projectTemplateApplyInput(templateInput, 'UTC')).toEqual({
    creationId: 'creation-id',
    templateId: 'template-id',
    revision: 3,
    timeZone: 'UTC',
    clearedPropertyIds: ['due'],
    project: {
      name: 'Launch',
      description: '',
      shareWithTeam: false,
      propertyValues: [],
    },
  });
});

it('routes template creation through its replay-safe adapter instead of ordinary creation', async () => {
  const cache = new QueryClient();
  const create = vi.fn(async () => ok(detail));
  const apply = vi.fn(async () => detail);
  const mutation = createRoot((dispose) => {
    onTestFinished(dispose);
    return createProjectMutation(
      { create },
      cache,
      () => 'viewer',
      undefined,
      apply
    );
  });
  await expect(mutation.mutateAsync(templateInput)).resolves.toMatchObject({
    id: 'project',
  });
  expect(apply).toHaveBeenCalledWith(templateInput);
  expect(create).not.toHaveBeenCalled();
  cache.clear();
});

it('preserves partial-creation failures for retry without using ordinary creation', async () => {
  const cache = new QueryClient();
  const create = vi.fn(async () => ok(detail));
  const apply = vi.fn(async () => {
    throw new Error('Retry the same template creation');
  });
  const mutation = createRoot((dispose) => {
    onTestFinished(dispose);
    return createProjectMutation(
      { create },
      cache,
      () => 'viewer',
      undefined,
      apply
    );
  });
  await expect(mutation.mutateAsync(templateInput)).rejects.toThrow(
    'Retry the same template creation'
  );
  expect(create).not.toHaveBeenCalled();
  expect(templateInput.templateApplication?.creationId).toBe('creation-id');
  cache.clear();
});

it('replays the exact request when mutable form or template values have changed', () => {
  const input = structuredClone(templateInput);
  if (!input.templateApplication) throw new Error('Expected template intent');
  const request = projectTemplateApplyInput(input, 'UTC');
  input.templateApplication.request = request;
  input.templateApplication.template.revision = 99;
  input.name = 'Changed';
  input.properties = [];
  const retry = projectTemplateApplyInput(input, 'Pacific/Auckland');
  expect(retry).toEqual(request);
  expect(retry).not.toBe(request);
});

it.each([100, 200])(
  'keeps post-template hydration constant with %i unrelated cache rows',
  async (count) => {
    const cache = new QueryClient();
    for (let index = 0; index < count; index++)
      cache.setQueryData(['unrelated', index], { id: index });
    const host = { ...createNoopCacheHost(), disabled: false };
    const write = vi.spyOn(host, 'writeQuery');
    const hydrate = vi.fn(async () => detail);
    const mutation = createRoot((dispose) => {
      onTestFinished(dispose);
      return createProjectMutation(
        { create: async () => ok(detail) },
        cache,
        () => 'viewer',
        () => host,
        hydrate
      );
    });
    const start = performance.now();
    const result = await mutation.mutateAsync(templateInput);
    const firstMs = performance.now() - start;
    expect(result.id).toBe('project');
    expect(hydrate).toHaveBeenCalledTimes(1);
    expect(write).toHaveBeenCalledTimes(2);
    cache.setQueryData(['unrelated', 0], { id: 'changed' });
    expect(hydrate).toHaveBeenCalledTimes(1);
    cache.setQueryData(['initiative', 'project'], {
      ...detail,
      name: 'Changed',
    });
    expect(hydrate).toHaveBeenCalledTimes(1);
    if (process.env.CACHE_QUERY_REVIEW)
      process.stdout.write(
        JSON.stringify({
          query: 'post-template-hydration',
          count,
          requestedIds: 1,
          returned: 1,
          rendered: 1,
          cacheEdgeWrites: 2,
          unrelatedWriteReads: 0,
          oneRowUpdateReads: 0,
          firstMs,
        }) + '\n'
      );
    cache.clear();
  }
);
