import type {
  EntityData,
  TaskEntityWithProperties,
} from '@entity/types/entity';
import { SYSTEM_PROPERTY_IDS } from '@property/constants';
import { PROPERTY_OPTION_IDS } from '@property/identifiers';
import type { createTaskDependencyStatesSource } from '@property/queries/task-dependencies';
import type { GroupedSoupPaging } from '@queries/soup/graphql/create-grouped-soup-live-query';
import type { CreateGroupedSoupQueriesArgs } from '@queries/soup/grouped/create-grouped-soup-queries';
import type { SoupItemsInput } from '@queries/soup/items';
import { mapGraphqlProperties } from '@service-storage/graphql-soup';
import { CombinedError } from '@urql/core';
import { createRoot, createSignal } from 'solid-js';
import { expect, it, vi } from 'vitest';

const fixture = vi.hoisted(() => ({
  query: {} as Record<string, unknown>,
  groupQueries: new Map<string, unknown>(),
  groupArgs: undefined as CreateGroupedSoupQueriesArgs | undefined,
  calls: [] as { args: () => unknown; options?: () => unknown }[],
  searchState: vi.fn(),
  mapItem: vi.fn(),
  search: undefined as Record<string, unknown> | undefined,
  dependencies: undefined as
    | ReturnType<typeof createTaskDependencyStatesSource>
    | undefined,
}));
vi.mock('@property/queries/task-dependencies', () => ({
  createTaskDependencyStatesSource: () =>
    fixture.dependencies ?? {
      states: () => new Map(),
      pending: () => false,
      error: () => undefined,
      refresh: async () => {},
    },
}));
vi.mock('@queries/properties/definitions', () => ({
  useListPropertiesQuery: () => ({ isSuccess: false, data: [] }),
}));
vi.mock('@app/features/soup', async () => ({
  ...(await import('@app/features/soup/filters')),
  ...(await import('@app/features/soup/collection/rows')),
  ...(await import('@app/features/soup/collection/row-store')),
  ...(await import('@app/features/soup/collection/transforms')),
  useSearchContext: () => ({
    entityPool: () => () => [],
    routinePool: () => [],
  }),
  createSearchState: () => {
    fixture.searchState();
    if (fixture.search) return fixture.search;
    return {
      isSearching: () => false,
      usesServiceSearch: () => false,
      isSettling: () => false,
    };
  },
}));
vi.mock('@entity', async () => ({
  ...(await import('@entity/types/entity')),
  ...(await import('@entity/utils/task-properties')),
}));
vi.mock('@components/app/GlobalAppState', () => ({
  useGlobalNotificationSource: () => ({ notificationsByEntity: () => ({}) }),
}));
vi.mock('@queries/soup/items', () => ({
  useSoupItemsQuery: (args: () => unknown, options?: () => unknown) => {
    fixture.calls.push({ args, options });
    return fixture.query;
  },
}));
vi.mock('@queries/soup/grouped/create-grouped-soup-queries', () => ({
  createGroupedSoupQueries: (args: CreateGroupedSoupQueriesArgs) => {
    fixture.groupArgs = args;
    return { map: () => fixture.groupQueries };
  },
}));

import { boardEntity, boardProperty } from '../tests/task-board-fixture';
import type { TasksTab } from '../types';
import {
  type TasksDataSource,
  type UseTasksDataSourceOptions,
  useTasksDataSource,
} from './use-tasks-query';

it('delegates grouped task pagination to the current Soup query owner', async () => {
  const [paging, setPaging] = createSignal<GroupedSoupPaging>();
  const [hasMore, setHasMore] = createSignal(true);
  const task: TaskEntityWithProperties = {
    type: 'document',
    fileType: 'md',
    id: 'task',
    name: 'Task',
    ownerId: 'viewer',
    subType: { type: 'task', is_completed: false },
    properties: [],
  };
  const fetchNextPage = vi.fn(async () => {
    setHasMore(false);
  });
  fixture.query = {
    isLoading: false,
    isPending: false,
    isPlaceholderData: false,
    get groupedPaging() {
      return paging();
    },
    data: {
      entities: [task],
      entitiesById: {},
      groups: [
        {
          key: 'todo',
          label: 'To do',
          totalCount: 2,
          itemIds: [task.id],
          nextCursor: 'next',
        },
      ],
    },
  };
  // The group reader consumes the owner's live capability, not another cursor chain.
  fixture.groupQueries = new Map([
    [
      'todo',
      {
        data: () => ({ entities: [] }),
        hasNextPage: () =>
          fixture.groupArgs?.groupedPaging?.()?.hasNextPage('todo') ?? false,
        isFetchingNextPage: () => false,
        fetchNextPage: () =>
          fixture.groupArgs?.groupedPaging?.()?.fetchNextPage('todo'),
        error: () => null,
      },
    ],
  ]);
  let cleanup = () => {};
  const source = createRoot((dispose) => {
    cleanup = dispose;
    return useTasksDataSource(
      {
        tab: 'team-tasks',
        search: '',
        facets: {},
        groupBy: 'status',
        sort: [],
      },
      {
        userId: () => 'viewer',
        tagSets: () => [],
        tagSetsReady: () => true,
        isGroupExpanded: () => true,
      }
    );
  });
  try {
    expect(source.items().some((row) => row.kind === 'load-more')).toBe(false);
    setPaging({
      hasNextPage: hasMore,
      isFetchingNextPage: () => false,
      error: () => null,
      fetchNextPage,
      resetToInitialPage: () => {},
    });
    expect(source.items().some((row) => row.kind === 'load-more')).toBe(true);
    await source.loadMoreGroup('todo');
    expect(fetchNextPage).toHaveBeenCalledExactlyOnceWith('todo');
    expect(source.items().some((row) => row.kind === 'load-more')).toBe(false);
  } finally {
    cleanup();
    fixture.groupQueries = new Map();
    fixture.groupArgs = undefined;
  }
});

it('retains referenced list rows but hides stale board groups and inaccessible tasks', () => {
  const [placeholder, setPlaceholder] = createSignal(false);
  const [enabled, setEnabled] = createSignal(true);
  const task = {
    type: 'document',
    fileType: 'md',
    id: 'task',
    name: 'Task',
    ownerId: 'viewer',
    createdAt: new Date(),
    updatedAt: new Date(),
    subType: { type: 'task', is_completed: false },
    properties: [
      {
        definition: { id: 'project-definition' },
        value: {
          type: 'EntityReference',
          value: [{ entity_type: 'INITIATIVE', entity_id: 'project' }],
        },
      },
    ],
  } as unknown as TaskEntityWithProperties;
  fixture.query = {
    isLoading: false,
    get isPlaceholderData() {
      return placeholder();
    },
    data: { entities: [task] },
  };
  createRoot((dispose) => {
    try {
      const source = useTasksDataSource(
        {
          tab: 'team-tasks',
          search: '',
          facets: {},
          groupBy: 'none',
          sort: [],
        },
        {
          userId: () => 'viewer',
          tagSets: () => [],
          tagSetsReady: () => true,
          isGroupExpanded: () => true,
          reference: () => ({
            propertyDefinitionId: 'project-definition',
            entityId: 'project',
          }),
          enabled,
        }
      );
      expect(source.items()).toHaveLength(1);
      expect(source.boardRows?.()).toHaveLength(1);
      expect(source.isLoading()).toBe(false);
      setPlaceholder(true);
      expect(source.items()).toHaveLength(1);
      expect(source.boardRows?.()).toEqual([]);
      expect(source.isLoading()).toBe(false);
      setPlaceholder(false);
      setEnabled(false);
      expect(source.items()).toEqual([]);
      expect(source.boardRows?.()).toEqual([]);
      expect(source.isLoading()).toBe(false);
    } finally {
      dispose();
    }
  });
});

it.each([false, true])(
  'scopes grouped continuation rows to the referenced entity (board: %s)',
  (board) => {
    const companies = 'companies-definition';
    const task = (id: string, companyId: string) =>
      ({
        type: 'document',
        fileType: 'md',
        id,
        name: id,
        ownerId: 'viewer',
        createdAt: new Date(),
        updatedAt: new Date(),
        subType: { type: 'task', is_completed: false },
        properties: [
          {
            definition: { id: companies },
            value: {
              type: 'EntityReference',
              value: [{ entity_type: 'COMPANY', entity_id: companyId }],
            },
          },
        ],
      }) as unknown as TaskEntityWithProperties;
    fixture.query = {
      isLoading: false,
      isPlaceholderData: false,
      data: {
        entities: [],
        entitiesById: {},
        groups: [
          {
            key: 'todo',
            label: 'To do',
            displayOrder: 0,
            totalCount: 2,
            itemIds: [],
            nextCursor: 'next',
          },
        ],
      },
    };
    // A "Load more" page holding one task that no longer references Acme.
    fixture.groupQueries = new Map([
      [
        'todo',
        {
          data: () => ({
            entities: [task('linked', 'acme'), task('unlinked', 'globex')],
          }),
          hasNextPage: () => false,
          isFetchingNextPage: () => false,
          fetchNextPage: async () => {},
        },
      ],
    ]);
    createRoot((dispose) => {
      try {
        const source = useTasksDataSource(
          {
            tab: 'team-tasks',
            search: '',
            facets: {},
            groupBy: 'status',
            sort: [],
          },
          {
            userId: () => 'viewer',
            tagSets: () => [],
            tagSetsReady: () => true,
            isGroupExpanded: () => !board,
            board: () => board,
            reference: () => ({
              propertyDefinitionId: companies,
              entityId: 'acme',
            }),
          }
        );
        const rows = board ? source.boardRows?.() : source.items();
        expect(
          rows?.flatMap((row) => (row.kind === 'entity' ? [row.entity.id] : []))
        ).toEqual(['linked']);
      } finally {
        dispose();
        fixture.groupQueries = new Map();
      }
    });
  }
);

it('exposes uncollapsed board rows and hides stale groups during query changes', () => {
  const [pending, setPending] = createSignal(false);
  const task: TaskEntityWithProperties = {
    type: 'document',
    fileType: 'md',
    id: 'task',
    name: 'Task',
    ownerId: 'viewer',
    subType: { type: 'task', is_completed: false },
    properties: [],
  };

  fixture.query = {
    get isPending() {
      return pending();
    },
    get isLoading() {
      return pending();
    },
    data: {
      entities: [task],
      entitiesById: {},
      groups: [
        { key: 'todo', label: 'To do', totalCount: 1, itemIds: ['task'] },
      ],
    },
  };
  fixture.groupQueries = new Map();

  createRoot((dispose) => {
    try {
      const source = useTasksDataSource(
        {
          tab: 'team-tasks',
          search: '',
          facets: {},
          groupBy: 'status',
          sort: [],
        },
        {
          userId: () => 'viewer',
          tagSets: () => [],
          tagSetsReady: () => true,
          isGroupExpanded: () => false,
          board: () => true,
        }
      );

      expect(
        source.items().filter((row) => row.kind === 'entity')
      ).toHaveLength(0);
      expect(
        source.boardRows?.().filter((row) => row.kind === 'entity')
      ).toHaveLength(1);

      setPending(true);

      expect(source.boardRows?.()).toEqual([]);
      expect(source.boardLoading?.()).toBe(true);

      setPending(false);

      expect(
        source.boardRows?.().filter((row) => row.kind === 'entity')
      ).toHaveLength(1);
    } finally {
      dispose();
    }
  });
});

const COMPANIES = '00000001-0000-0000-0000-00000000000c';

function crmTask(id: string, companyIds: string[] = []) {
  return {
    type: 'document',
    fileType: 'md',
    id,
    name: id,
    ownerId: 'viewer',
    createdAt: new Date(),
    updatedAt: new Date(),
    subType: { type: 'task', is_completed: false },
    properties: companyIds.length
      ? [
          {
            definition: { id: COMPANIES },
            value: {
              type: 'EntityReference',
              value: companyIds.map((entity_id) => ({
                entity_type: 'COMPANY',
                entity_id,
              })),
            },
          },
        ]
      : [],
  } as unknown as TaskEntityWithProperties;
}

function crmSource(groupBy: 'none' | 'status' = 'none') {
  return useTasksDataSource(
    { tab: 'team-tasks', search: '', facets: {}, groupBy, sort: [] },
    {
      userId: () => 'viewer',
      tagSets: () => [],
      tagSetsReady: () => true,
      isGroupExpanded: () => true,
      crm: () => ({ type: 'company', id: 'acme' }),
    }
  );
}

it('keeps server-matched CRM tasks that only mention the record', () => {
  fixture.calls = [];
  fixture.query = {
    isLoading: false,
    isPending: false,
    isPlaceholderData: false,
    data: { entities: [crmTask('mention-only'), crmTask('linked', ['acme'])] },
  };
  createRoot((dispose) => {
    try {
      const source = crmSource();
      expect(
        source
          .items()
          .flatMap((row) => (row.kind === 'entity' ? [row.entity.id] : []))
      ).toEqual(['mention-only', 'linked']);
      const query = fixture.calls[0]?.args() as SoupItemsInput;
      expect(query.filters?.crmAssociation).toEqual({ company: 'acme' });
      expect(query.filters?.propertiesFilter).toBeUndefined();
      // The search service cannot express the scope, so it is not used.
      expect(fixture.searchState).not.toHaveBeenCalled();
    } finally {
      dispose();
    }
  });
});

it('keeps CRM continuation rows the server returned for a group', () => {
  fixture.query = {
    isLoading: false,
    isPending: false,
    isPlaceholderData: false,
    data: {
      entities: [],
      entitiesById: {},
      groups: [
        {
          key: 'todo',
          label: 'To do',
          displayOrder: 0,
          totalCount: 2,
          itemIds: [],
          nextCursor: 'next',
        },
      ],
    },
  };
  fixture.groupQueries = new Map([
    [
      'todo',
      {
        data: () => ({
          entities: [crmTask('contact-mention'), crmTask('linked', ['acme'])],
        }),
        hasNextPage: () => false,
        isFetchingNextPage: () => false,
        fetchNextPage: async () => {},
      },
    ],
  ]);
  createRoot((dispose) => {
    try {
      const source = crmSource('status');
      expect(
        source
          .items()
          .flatMap((row) => (row.kind === 'entity' ? [row.entity.id] : []))
      ).toEqual(['contact-mention', 'linked']);
    } finally {
      dispose();
      fixture.groupQueries = new Map();
    }
  });
});

it('admits only optimistic CRM tasks that name the record', () => {
  fixture.calls = [];
  fixture.query = {
    isLoading: false,
    isPending: false,
    isPlaceholderData: false,
    data: { entities: [] },
  };
  createRoot((dispose) => {
    try {
      crmSource();
      const options = fixture.calls[0]?.options?.() as {
        meta: { insertFilter: (entity: EntityData) => boolean };
      };
      expect(options.meta.insertFilter(crmTask('created', ['acme']))).toBe(
        true
      );
      expect(options.meta.insertFilter(crmTask('unrelated', ['globex']))).toBe(
        false
      );
      expect(options.meta.insertFilter(crmTask('cached'))).toBe(false);
    } finally {
      dispose();
    }
  });
});

it('admits optimistic CRM tasks whose custom entity property names the record', () => {
  fixture.calls = [];
  fixture.query = {
    isLoading: false,
    isPending: false,
    isPlaceholderData: false,
    data: { entities: [] },
  };
  const taskReferencing = (
    definition: { is_system: boolean; owner: { scope: string } },
    entity_type: string,
    entity_id: string
  ) =>
    ({
      ...crmTask('custom'),
      properties: [
        {
          definition: {
            id: 'custom-contact',
            data_type: 'ENTITY',
            ...definition,
          },
          value: {
            type: 'EntityReference',
            value: [
              { entity_type: 'USER', entity_id: 'viewer' },
              { entity_type, entity_id },
            ],
          },
        },
      ],
    }) as unknown as TaskEntityWithProperties;
  const personal = { is_system: false, owner: { scope: 'user' } };
  // A row read over GraphQL carries no owner: every definition says system.
  const overGraphql = { is_system: false, owner: { scope: 'system' } };
  createRoot((dispose) => {
    try {
      crmSource();
      const options = fixture.calls[0]?.options?.() as {
        meta: { insertFilter: (entity: EntityData) => boolean };
      };
      expect(
        options.meta.insertFilter(taskReferencing(personal, 'COMPANY', 'acme'))
      ).toBe(true);
      expect(
        options.meta.insertFilter(
          taskReferencing(overGraphql, 'COMPANY', 'acme')
        )
      ).toBe(true);
      // The company's id as a contact, and another company, are not the record.
      expect(
        options.meta.insertFilter(taskReferencing(personal, 'CONTACT', 'acme'))
      ).toBe(false);
      expect(
        options.meta.insertFilter(
          taskReferencing(personal, 'COMPANY', 'globex')
        )
      ).toBe(false);
      // A built-in property and a database column are not custom properties.
      expect(
        options.meta.insertFilter(
          taskReferencing(
            { is_system: true, owner: { scope: 'system' } },
            'COMPANY',
            'acme'
          )
        )
      ).toBe(false);
      expect(
        options.meta.insertFilter(
          taskReferencing(
            { is_system: false, owner: { scope: 'database' } },
            'COMPANY',
            'acme'
          )
        )
      ).toBe(false);
    } finally {
      dispose();
    }
  });
});

it('keeps activity membership in list and grouped paging and excludes optimistic rows', () => {
  fixture.calls = [];
  fixture.query = {
    isLoading: false,
    isPending: false,
    isPlaceholderData: false,
    data: { entities: [] },
  };
  createRoot((dispose) => {
    try {
      useTasksDataSource(
        {
          tab: 'team-tasks',
          search: '',
          facets: {},
          groupBy: 'date',
          sort: [],
        },
        {
          userId: () => 'viewer',
          tagSets: () => [],
          tagSetsReady: () => true,
          isGroupExpanded: () => true,
          crm: () => ({ type: 'activity' }),
          board: () => true,
        }
      );
      const call = fixture.calls[0];
      expect(
        (call?.args() as SoupItemsInput | undefined)?.filters?.crmAssociation
      ).toEqual({ activity: true });
      const meta = call?.options?.() as {
        meta: { insertFilter: (entity: EntityData) => boolean };
      };
      expect(meta.meta.insertFilter(crmTask('linked', ['acme']))).toBe(false);
      expect(fixture.searchState).not.toHaveBeenCalled();
    } finally {
      dispose();
    }
  });
});

it('pauses task reads across project views and resumes when returning to tasks', () => {
  fixture.calls = [];
  fixture.query = {
    isLoading: false,
    isPending: false,
    data: { entities: [] },
  };
  createRoot((dispose) => {
    try {
      const [tab, setTab] = createSignal<TasksTab>('my-projects');
      useTasksDataSource(
        {
          get tab() {
            return tab();
          },
          search: '',
          facets: {},
          groupBy: 'none',
          sort: [],
        },
        {
          userId: () => 'viewer',
          tagSets: () => [],
          tagSetsReady: () => true,
          isGroupExpanded: () => true,
        }
      );
      const options = fixture.calls[0]?.options;
      expect(options?.()).toMatchObject({ enabled: false });
      setTab('created-projects');
      expect(options?.()).toMatchObject({ enabled: false });
      setTab('projects');
      expect(options?.()).toMatchObject({ enabled: false });
      setTab('my-tasks');
      expect(options?.()).toMatchObject({ enabled: true });
    } finally {
      dispose();
    }
  });
});

it.each([
  'merge',
  'missing',
  'failure',
  'recovery',
  'primary failure',
  'cleared',
  'removed',
])(
  'keeps search rows and canonical assignments correct during %s',
  (scenario) => {
    type DependencySource = ReturnType<typeof createTaskDependencyStatesSource>;
    type Facts = ReturnType<DependencySource['states']>;
    const canonical: Facts extends Map<string, infer State> ? State : never = {
      __typename: 'GraphqlTaskDependencyState',
      id: 'search-first',
      isBlocked: true,
      openBlockerIds: ['blocker'],
      visibleBlockerIds: ['blocker'],
      properties: [
        {
          id: 'canonical-status',
          propertyDefinitionId: SYSTEM_PROPERTY_IDS.STATUS,
          displayName: 'Status',
          dataType: 'SELECT_STRING',
          isMultiSelect: false,
          specificEntityType: null,
          isSystem: true,
          isMetadata: false,
          value: {
            __typename: 'GraphqlSelectOptionPropertyValue',
            optionIds: [PROPERTY_OPTION_IDS.STATUS.COMPLETED],
            selectedOptions: null,
          },
        },
      ],
    };
    const stale = mapGraphqlProperties([
      { ...canonical.properties[0], id: 'stale-status' },
      {
        ...canonical.properties[0],
        id: 'stale-depends',
        propertyDefinitionId: SYSTEM_PROPERTY_IDS.DEPENDS_ON,
      },
      {
        ...canonical.properties[0],
        id: 'stale-blocking',
        propertyDefinitionId: SYSTEM_PROPERTY_IDS.BLOCKING,
      },
      {
        ...canonical.properties[0],
        id: 'priority',
        propertyDefinitionId: SYSTEM_PROPERTY_IDS.PRIORITY,
      },
      {
        ...canonical.properties[0],
        id: 'custom',
        propertyDefinitionId: 'custom-definition',
      },
    ]);
    const first: TaskEntityWithProperties = {
      type: 'document',
      fileType: 'md',
      id: 'search-first',
      name: 'Zebra',
      ownerId: 'viewer',
      subType: {
        type: 'task',
        is_completed: scenario === 'cleared' || scenario === 'removed',
      },
      properties: stale,
    };
    const second: TaskEntityWithProperties = {
      ...first,
      id: 'search-second',
      name: 'Alpha',
      properties: [],
    };
    const [facts, setFacts] = createSignal<Facts>(new Map());
    const [failed, setFailed] = createSignal(false);
    const primaryError = new Error('primary search failed');
    fixture.dependencies = {
      states: facts,
      pending: () => false,
      error: () => {
        if (failed())
          return new CombinedError({
            networkError: new Error('enrichment failed'),
          });
        return undefined;
      },
      refresh: async () => {},
    };
    fixture.search = {
      isSearching: () => true,
      usesServiceSearch: () => true,
      isSettling: () => false,
      isLocalSearchSettling: () => false,
      data: () => [first, second],
      error: () => (scenario === 'primary failure' ? primaryError : undefined),
      isLoading: () => false,
      isFetching: () => false,
      hasNextPage: () => false,
    };
    fixture.query = { isLoading: false, data: { entities: [] } };
    createRoot((dispose) => {
      try {
        const source = useTasksDataSource(
          {
            tab: 'team-tasks',
            search: 'task',
            facets: {},
            groupBy: 'none',
            sort: [{ id: 'title' }],
          },
          {
            userId: () => 'viewer',
            tagSets: () => [],
            tagSetsReady: () => true,
            isGroupExpanded: () => true,
          }
        );
        const rows = () =>
          source
            .items()
            .flatMap((row) => (row.kind === 'entity' ? [row.entity] : []));
        expect(rows().map((task) => task.id)).toEqual([
          'search-first',
          'search-second',
        ]);
        expect(rows()[0].isBlocked).toBeUndefined();
        if (scenario !== 'missing') {
          setFacts(
            new Map([
              [
                first.id,
                scenario === 'cleared'
                  ? {
                      ...canonical,
                      properties: [{ ...canonical.properties[0], value: null }],
                    }
                  : scenario === 'removed'
                    ? { ...canonical, properties: [] }
                    : canonical,
              ],
            ])
          );
        }
        if (
          scenario === 'failure' ||
          scenario === 'recovery' ||
          scenario === 'primary failure'
        ) {
          setFailed(true);
          expect(source.error()).toBe(
            scenario === 'primary failure' ? primaryError : undefined
          );
          expect(rows()[0].isBlocked).toBeUndefined();
          expect(rows()[0].properties).toEqual(stale);
        }
        if (scenario === 'recovery') setFailed(false);
        expect(rows().map((task) => task.id)).toEqual([
          'search-first',
          'search-second',
        ]);
        if (
          scenario === 'merge' ||
          scenario === 'recovery' ||
          scenario === 'cleared' ||
          scenario === 'removed'
        ) {
          expect(rows()[0].isBlocked).toBe(true);
          expect(rows()[0].openBlockerIds).toEqual(['blocker']);
          expect(rows()[0].subType?.is_completed).toBe(
            scenario !== 'cleared' && scenario !== 'removed'
          );
          expect(rows()[0].properties?.map((property) => property.id)).toEqual(
            scenario === 'removed'
              ? ['priority', 'custom']
              : ['priority', 'custom', 'canonical-status']
          );
          expect(rows()[0].properties?.slice(0, 2)).toEqual(stale.slice(3));
          expect(rows()[1].properties).toEqual([]);
        } else {
          expect(rows()[0].properties).toEqual(stale);
          expect(rows()[0].isBlocked).toBeUndefined();
          expect(rows()[0].subType?.is_completed).toBe(false);
        }
        expect(source.error()).toBe(
          scenario === 'primary failure' ? primaryError : undefined
        );
      } finally {
        dispose();
        fixture.search = undefined;
        fixture.dependencies = undefined;
      }
    });
  }
);

it('keeps the dependency failure visible during a retry without refreshing the list', async () => {
  const id = '00000000-0000-4000-8000-000000000001';
  const task: TaskEntityWithProperties = {
    type: 'document',
    fileType: 'md',
    id,
    name: 'Task',
    ownerId: 'viewer',
    subType: { type: 'task', is_completed: false },
    properties: [],
  };
  const [failed, setFailed] = createSignal(true);
  const retrySent = Promise.withResolvers<void>();
  const retryResponse = Promise.withResolvers<void>();
  let dependencyReads = 0;
  fixture.dependencies = {
    states: () => new Map(),
    pending: () => false,
    error: () =>
      failed()
        ? new CombinedError({ networkError: new Error('offline') })
        : undefined,
    refresh: async () => {
      dependencyReads++;
      setFailed(false);
      retrySent.resolve();
      await retryResponse.promise;
    },
  };
  fixture.search = {
    isSearching: () => true,
    usesServiceSearch: () => true,
    isSettling: () => false,
    isLocalSearchSettling: () => false,
    data: () => [task, { ...task, id: 'local-task' }],
    error: () => undefined,
    isLoading: () => false,
    isFetching: () => false,
    hasNextPage: () => false,
  };
  fixture.query = { isLoading: false, data: { entities: [] } };
  const dispose = createRoot((dispose) => {
    const source = useTasksDataSource(
      {
        tab: 'team-tasks',
        search: 'task',
        facets: {},
        groupBy: 'none',
        sort: [],
      },
      {
        userId: () => 'viewer',
        tagSets: () => [],
        tagSetsReady: () => true,
        isGroupExpanded: () => true,
      }
    );
    const load = source.dependencyLoad;
    if (!load) throw new Error('missing dependency load');
    expect(load.error()).toBe(true);
    expect(load.appliesTo(id)).toBe(true);
    expect(load.appliesTo('local-task')).toBe(false);
    const retry = load.refresh();
    return { dispose, load, retry };
  });
  try {
    await retrySent.promise;
    expect(dispose.load.error()).toBe(true);
    expect(dispose.load.retrying?.()).toBe(true);
    retryResponse.resolve();
    await dispose.retry;
    expect(dispose.load.error()).toBe(false);
    expect(dispose.load.retrying?.()).toBe(false);
    expect(dependencyReads).toBe(1);
  } finally {
    dispose.dispose();
    fixture.search = undefined;
    fixture.dependencies = undefined;
  }
});
it('sends the whole-day zone the host gives with the list input, and none without one', () => {
  fixture.calls = [];
  fixture.query = {
    isLoading: false,
    isPending: false,
    isPlaceholderData: false,
    data: { entities: [] },
  };
  createRoot((dispose) => {
    try {
      const [zone, setZone] = createSignal<string | undefined>(
        'Pacific/Auckland'
      );
      useTasksDataSource(
        {
          tab: 'team-tasks',
          search: '',
          facets: {},
          groupBy: 'none',
          sort: [{ id: 'due_date_earliest' }],
        },
        {
          userId: () => 'viewer',
          tagSets: () => [],
          tagSetsReady: () => true,
          isGroupExpanded: () => true,
          wholeDayZone: zone,
        }
      );
      const input = () =>
        fixture.calls[0]?.args() as SoupItemsInput | undefined;
      expect(input()?.timeZone).toBe('Pacific/Auckland');
      setZone(undefined);
      expect(input()).not.toHaveProperty('timeZone');
    } finally {
      dispose();
    }
  });
});

it('applies view facets to canonical search properties without reordering survivors', () => {
  type DependencySource = ReturnType<typeof createTaskDependencyStatesSource>;
  type Facts = ReturnType<DependencySource['states']>;
  const status = (id: string, optionIds: string[]) => ({
    __typename: 'GraphqlTaskDependencyState' as const,
    id,
    isBlocked: false,
    completionPolicyEnabled: false,
    openBlockerIds: [],
    visibleBlockerIds: [],
    properties: [
      {
        id: `status-${id}`,
        propertyDefinitionId: SYSTEM_PROPERTY_IDS.STATUS,
        displayName: 'Status',
        dataType: 'SELECT_STRING' as const,
        isMultiSelect: false,
        specificEntityType: null,
        isSystem: true,
        isMetadata: false,
        value: {
          __typename: 'GraphqlSelectOptionPropertyValue' as const,
          optionIds,
          selectedOptions: null,
        },
      },
    ],
  });
  const staleStatus = mapGraphqlProperties(
    status('first', [PROPERTY_OPTION_IDS.STATUS.IN_PROGRESS]).properties
  );
  const first: TaskEntityWithProperties = {
    type: 'document',
    fileType: 'md',
    id: 'first',
    name: 'Zebra',
    ownerId: 'viewer',
    subType: { type: 'task', is_completed: false },
    properties: staleStatus,
  };
  const second: TaskEntityWithProperties = {
    ...first,
    id: 'second',
    name: 'Alpha',
    properties: [],
  };
  const [facts, setFacts] = createSignal<Facts>(new Map());
  fixture.dependencies = {
    states: facts,
    pending: () => false,
    error: () => undefined,
    refresh: async () => {},
  };
  fixture.search = {
    isSearching: () => true,
    usesServiceSearch: () => true,
    isSettling: () => false,
    isLocalSearchSettling: () => false,
    data: () => [first, second],
    error: () => undefined,
    isLoading: () => false,
    isFetching: () => false,
    hasNextPage: () => false,
  };
  fixture.query = { isLoading: false, data: { entities: [] } };
  createRoot((dispose) => {
    try {
      const source = useTasksDataSource(
        {
          tab: 'team-tasks',
          search: 'task',
          facets: { status: ['in-progress'] },
          groupBy: 'none',
          sort: [{ id: 'title' }],
        },
        {
          userId: () => 'viewer',
          tagSets: () => [],
          tagSetsReady: () => true,
          isGroupExpanded: () => true,
        }
      );
      const ids = () =>
        source
          .items()
          .flatMap((row) => (row.kind === 'entity' ? [row.entity.id] : []));
      expect(ids()).toEqual(['first']);
      setFacts(
        new Map([
          ['first', status('first', [PROPERTY_OPTION_IDS.STATUS.COMPLETED])],
          [
            'second',
            status('second', [PROPERTY_OPTION_IDS.STATUS.IN_PROGRESS]),
          ],
        ])
      );
      expect(ids()).toEqual(['second']);
    } finally {
      dispose();
      fixture.search = undefined;
      fixture.dependencies = undefined;
    }
  });
});

function treeTask(id: string, parentId?: string): TaskEntityWithProperties {
  if (!parentId) return boardEntity(id);
  return boardEntity(id, [
    boardProperty(SYSTEM_PROPERTY_IDS.PARENT_TASK, {
      type: 'EntityReference',
      value: [{ entity_id: parentId, entity_type: 'TASK' }],
    }),
  ]);
}

/** Serves `tasks` as the loaded page; `groups` maps each group to its task IDs. */
function serveTasks(
  tasks: TaskEntityWithProperties[],
  groups?: Record<string, string[]>
) {
  fixture.query = {
    isLoading: false,
    isPending: false,
    isPlaceholderData: false,
    data: {
      entities: tasks,
      entitiesById: {},
      groups:
        groups &&
        Object.entries(groups).map(([key, itemIds]) => ({
          key,
          label: key,
          totalCount: itemIds.length,
          itemIds,
        })),
    },
  };
}

function treeSource(
  groupBy: 'none' | 'status',
  options: Pick<UseTasksDataSourceOptions, 'tree' | 'isTaskCollapsed'> = {
    tree: () => true,
  }
) {
  return useTasksDataSource(
    { tab: 'team-tasks', search: '', facets: {}, groupBy, sort: [] },
    {
      userId: () => 'viewer',
      tagSets: () => [],
      tagSetsReady: () => true,
      isGroupExpanded: () => true,
      ...options,
    }
  );
}

/** Runs `run` in a reactive root, then drops the root and the fixtures it set. */
function inRoot(run: () => void) {
  createRoot((dispose) => {
    try {
      run();
    } finally {
      dispose();
      fixture.groupQueries = new Map();
      fixture.search = undefined;
    }
  });
}

/**
 * The list as text: `# group (count)` for a header, a task ID indented two
 * spaces per tree level, and `+ load-more`.
 */
function outline(source: TasksDataSource): string[] {
  return source.items().map((row) => {
    if (row.kind === 'group-header') return `# ${row.groupId} (${row.count})`;
    if (row.kind !== 'entity') return `+ ${row.kind}`;
    const depth = source.treeMeta?.(row.id)?.depth ?? 0;
    return `${'  '.repeat(depth)}${row.entity.id}`;
  });
}

function treeMetaOf(source: TasksDataSource, taskId: string, groupId?: string) {
  const row = source
    .items()
    .find(
      (candidate) =>
        candidate.kind === 'entity' &&
        candidate.entity.id === taskId &&
        candidate.groupId === groupId
    );
  if (!row) throw new Error(`No row for task ${taskId}`);
  return source.treeMeta?.(row.id);
}

it('puts a child row right after its parent in the tree layout, one level deeper', () => {
  serveTasks([
    treeTask('child', 'parent'),
    treeTask('other'),
    treeTask('parent'),
  ]);
  inRoot(() => {
    const source = treeSource('none');
    expect(outline(source)).toEqual(['other', 'parent', '  child']);
    expect(treeMetaOf(source, 'parent')).toMatchObject({
      depth: 0,
      childCount: 1,
    });
    expect(treeMetaOf(source, 'child')).toMatchObject({
      depth: 1,
      childCount: 0,
    });
  });
});

it('nests a child only under a parent in its own group', () => {
  serveTasks(
    [
      treeTask('near', 'parent'),
      treeTask('far', 'parent'),
      treeTask('both', 'parent'),
      treeTask('parent'),
    ],
    { todo: ['near', 'parent', 'both'], done: ['far', 'both'] }
  );
  inRoot(() => {
    const source = treeSource('status');
    expect(outline(source)).toEqual([
      '# todo (3)',
      'parent',
      '  near',
      '  both',
      '# done (2)',
      'far',
      'both',
    ]);
    const near = treeMetaOf(source, 'near', 'todo');
    expect(near).toMatchObject({ depth: 1, childCount: 0 });
    expect(near?.detachedParentId).toBeUndefined();
    expect(treeMetaOf(source, 'far', 'done')).toMatchObject({
      depth: 0,
      childCount: 0,
      detachedParentId: 'parent',
    });
    // A task in two groups has one tree position per group.
    expect(treeMetaOf(source, 'both', 'todo')).toMatchObject({ depth: 1 });
    expect(treeMetaOf(source, 'both', 'done')).toMatchObject({
      depth: 0,
      detachedParentId: 'parent',
    });
  });
});

it('hides the rows under a collapsed parent and keeps the parent row', () => {
  serveTasks([
    treeTask('parent'),
    treeTask('child', 'parent'),
    treeTask('grandchild', 'child'),
    treeTask('other'),
  ]);
  const [collapsed, setCollapsed] = createSignal(['parent']);
  inRoot(() => {
    const source = treeSource('none', {
      tree: () => true,
      isTaskCollapsed: (taskId) => collapsed().includes(taskId),
    });
    expect(outline(source)).toEqual(['parent', 'other']);
    expect(treeMetaOf(source, 'parent')).toMatchObject({ childCount: 1 });
    expect(source.boardRows?.()).toHaveLength(4);

    setCollapsed(['child']);
    expect(outline(source)).toEqual(['parent', '  child', 'other']);

    setCollapsed([]);
    expect(outline(source)).toEqual([
      'parent',
      '  child',
      '    grandchild',
      'other',
    ]);
  });
});

it("keeps a group's count and its load-more row last in the tree layout", () => {
  serveTasks(
    [treeTask('child', 'parent'), treeTask('parent'), treeTask('late')],
    {
      todo: ['child', 'parent'],
      done: ['late'],
    }
  );
  fixture.groupQueries = new Map([
    [
      'todo',
      {
        data: () => ({ entities: [treeTask('loaded-child', 'parent')] }),
        hasNextPage: () => true,
        isFetchingNextPage: () => false,
        fetchNextPage: async () => {},
        error: () => null,
      },
    ],
  ]);
  const [collapsed, setCollapsed] = createSignal<string[]>([]);
  inRoot(() => {
    const source = treeSource('status', {
      tree: () => true,
      isTaskCollapsed: (taskId) => collapsed().includes(taskId),
    });
    expect(outline(source)).toEqual([
      '# todo (2)',
      'parent',
      '  child',
      '  loaded-child',
      '+ load-more',
      '# done (1)',
      'late',
    ]);

    setCollapsed(['parent']);
    expect(outline(source)).toEqual([
      '# todo (2)',
      'parent',
      '+ load-more',
      '# done (1)',
      'late',
    ]);
  });
});

it('orders a text search as one tree, without groups', () => {
  fixture.search = {
    isSearching: () => true,
    usesServiceSearch: () => true,
    isSettling: () => false,
    isLocalSearchSettling: () => false,
    data: () => [treeTask('child', 'parent'), treeTask('parent')],
    error: () => undefined,
    isLoading: () => false,
    isFetching: () => false,
    hasNextPage: () => false,
  };
  serveTasks([], { todo: [] });
  inRoot(() => {
    const source = useTasksDataSource(
      {
        tab: 'team-tasks',
        search: 'task',
        facets: {},
        groupBy: 'status',
        sort: [],
      },
      {
        userId: () => 'viewer',
        tagSets: () => [],
        tagSetsReady: () => true,
        isGroupExpanded: () => true,
        tree: () => true,
      }
    );
    expect(outline(source)).toEqual(['parent', '  child']);
  });
});

it('builds the same rows as before when the tree layout is off', () => {
  serveTasks(
    [treeTask('child', 'parent'), treeTask('other'), treeTask('parent')],
    { todo: ['child', 'other', 'parent'] }
  );
  const [tree, setTree] = createSignal(false);
  const [collapsed, setCollapsed] = createSignal(true);
  inRoot(() => {
    const today = treeSource('status', {});
    const source = treeSource('status', { tree, isTaskCollapsed: collapsed });
    // Each source attaches its own notification reader to a task, so compare
    // every row field with the task as its ID.
    const rows = (from: TasksDataSource) =>
      from
        .items()
        .map((row) =>
          row.kind === 'entity' ? { ...row, entity: row.entity.id } : { ...row }
        );
    const rowIds = (from: TasksDataSource) => from.items().map((row) => row.id);

    expect(rows(source)).toEqual(rows(today));
    expect(outline(source)).toEqual(['# todo (3)', 'child', 'other', 'parent']);
    expect(treeMetaOf(source, 'child', 'todo')).toBeUndefined();

    // The tree layout reorders the same rows, so focus and selection survive.
    setCollapsed(false);
    setTree(true);
    expect(outline(source)).toEqual([
      '# todo (3)',
      'other',
      'parent',
      '  child',
    ]);
    expect(rowIds(source).toSorted()).toEqual(rowIds(today).toSorted());

    setCollapsed(true);
    setTree(false);
    expect(rows(source)).toEqual(rows(today));
  });
});
