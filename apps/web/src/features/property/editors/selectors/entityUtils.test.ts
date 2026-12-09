import type { QuickAccessList } from '@core/context/quickAccess/types';
import type { EntityData, TaskEntity, TaskEntityWithProperties } from '@entity';
import { dependencyExcludedIds } from '@property/core/task-dependencies';
import {
  PROPERTY_OPTION_IDS,
  SYSTEM_PROPERTY_IDS,
} from '@property/identifiers';
import type { EntityProperty, Property } from '@property/types';
import { updateEntityReferences } from '@property/utils/entityConversion';
import type { TaskStatusCategory } from '@property/utils/task-status';
import { createRoot, createSignal } from 'solid-js';
import { describe, expect, it, vi } from 'vitest';

const lists = vi.hoisted(() => ({ create: vi.fn<() => QuickAccessList>() }));

// Mock @core/context/quickAccess to break the import chain that pulls in
// LexicalMarkdown plugins -> themeSignals -> window.matchMedia
vi.mock('@core/context/quickAccess', () => ({
  useQuickAccess: () => ({
    useList: lists.create,
    isLoading: () => false,
    refresh: () => {},
    getById: () => undefined,
  }),
  ALL_BUCKETS: [],
  isEntityItem: () => false,
  isUserItem: () => false,
  isEntityOfType: () => false,
  isFromBucket: () => false,
  exclude: () => () => true,
}));

import type { IUser } from '@core/user';
import type { CombinedEntity } from './entityUtils';
import {
  allowsEntityType,
  canChooseBlockingTask,
  canChooseDependencyTask,
  canSuggestUser,
  createEntitySearchConfig,
  databaseRowToEntity,
  getEntityName,
  getEntitySearchText,
  getEntityTimestampedItem,
  getEntityType,
  getEntityTypePluralLabel,
  PICKABLE_ENTITY_TYPES,
  sortEntitiesWithSelfFirst,
  useQuickAccessEntities,
} from './entityUtils';

describe('getEntityType', () => {
  it('has no properties-service type for an agent session', () => {
    const agentSession: CombinedEntity = {
      kind: 'entity',
      id: 'session-1',
      data: {
        type: 'agent_session',
        id: 'session-1',
        name: 'Fix the build',
        ownerId: 'owner-1',
        botId: 'bot-1',
        status: 'running',
      },
    };

    expect(getEntityType(agentSession)).toBeUndefined();
  });

  it('maps a call to its call record', () => {
    const call: CombinedEntity = {
      kind: 'entity',
      id: 'call-1',
      data: {
        type: 'call',
        id: 'call-1',
        name: 'Standup',
        ownerId: 'owner-1',
        isActive: false,
        status: 'ATTENDED',
        attended: true,
        participantIds: [],
      },
    };

    expect(getEntityType(call)).toBe('CALL_RECORD');
  });
});

describe('Blocking cached access', () => {
  it('allows unknown grants, rejects known View, and retains selected removal', () => {
    const task: { kind: 'entity'; id: string; data: TaskEntity } = {
      kind: 'entity',
      id: 'task',
      data: {
        type: 'document',
        id: 'task',
        name: 'Task',
        ownerId: 'owner',
        fileType: 'md',
        subType: { type: 'task' },
      },
    };
    expect(canChooseBlockingTask(task)).toBe(true);
    task.data.viewerPermission = {
      __typename: 'GraphqlAccessLevelPermission',
      accessLevel: 'EDIT',
    };
    expect(canChooseBlockingTask(task)).toBe(true);
    task.data.viewerPermission = {
      __typename: 'GraphqlAccessLevelPermission',
      accessLevel: 'OWNER',
    };
    expect(canChooseBlockingTask(task)).toBe(true);
    task.data.viewerPermission = {
      __typename: 'GraphqlAccessLevelPermission',
      accessLevel: 'VIEW',
    };
    expect(canChooseBlockingTask(task)).toBe(false);
    expect(canChooseBlockingTask(task, true)).toBe(true);
    task.data.viewerPermission = { __typename: 'GraphqlTeamRolePermission' };
    expect(canChooseBlockingTask(task)).toBe(true);
    task.data.viewerPermission = null;
    expect(canChooseBlockingTask(task)).toBe(true);
  });

  it('permits removing an opaque selected reference', () => {
    const selected: CombinedEntity = {
      kind: 'entity',
      id: 'unreadable',
      data: {
        type: 'document',
        id: 'unreadable',
        name: '',
        ownerId: '',
        fileType: 'md',
        subType: { type: 'task' },
      },
    };
    expect(canChooseBlockingTask(selected, true)).toBe(true);
  });
});

describe('dependency task choices', () => {
  it('filters finished categories but retains selected links and unknown statuses', () => {
    const task: { kind: 'entity'; id: string; data: TaskEntityWithProperties } =
      {
        kind: 'entity',
        id: 'task',
        data: {
          type: 'document',
          id: 'task',
          name: 'Task',
          ownerId: 'owner',
          fileType: 'md',
          subType: { type: 'task', is_completed: true },
          properties: [
            {
              id: 'status-assignment',
              definition: {
                id: SYSTEM_PROPERTY_IDS.STATUS,
                display_name: 'Status',
                data_type: 'SELECT_STRING',
                is_multi_select: false,
                specific_entity_type: null,
                is_metadata: false,
                is_system: true,
                owner: { scope: 'system' },
                created_at: '2026-01-01T00:00:00Z',
                updated_at: '2026-01-01T00:00:00Z',
              },
              value: {
                type: 'SelectOption',
                value: [PROPERTY_OPTION_IDS.STATUS.COMPLETED],
              },
            },
          ],
        },
      };
    const categories = new Map<string, TaskStatusCategory>([
      [PROPERTY_OPTION_IDS.STATUS.COMPLETED, 'started'],
      ['custom-complete', 'completed'],
      ['duplicate-canceled', 'canceled'],
    ]);
    expect(canChooseDependencyTask(task)).toBe(false);
    expect(canChooseDependencyTask(task, true)).toBe(true);
    expect(canChooseDependencyTask(task, false, categories)).toBe(true);

    task.data.properties![0].value = {
      type: 'SelectOption',
      value: ['custom-complete'],
    };
    expect(canChooseDependencyTask(task, false, categories)).toBe(false);
    expect(canChooseDependencyTask(task, true, categories)).toBe(true);
    task.data.properties![0].value = {
      type: 'SelectOption',
      value: ['duplicate-canceled'],
    };
    expect(canChooseDependencyTask(task, false, categories)).toBe(false);
    task.data.properties![0].value = {
      type: 'SelectOption',
      value: ['unmapped'],
    };
    expect(canChooseDependencyTask(task, false, categories)).toBe(true);
    task.data.properties![0].value = {
      type: 'SelectOption',
      value: [PROPERTY_OPTION_IDS.STATUS.IN_PROGRESS],
    };
    expect(canChooseDependencyTask(task)).toBe(true);
  });
});
const dependencyProperty = (id: string, refs: string[]): EntityProperty => ({
  propertyId: id,
  propertyDefinitionId: id,
  displayName: id,
  isMultiSelect: true,
  owner: { scope: 'system' },
  createdAt: '2026-01-01T00:00:00Z',
  updatedAt: '2026-01-01T00:00:00Z',
  valueType: 'ENTITY',
  value: refs.map((entity_id) => ({ entity_id, entity_type: 'TASK' })),
});

describe('dependency picker exclusions', () => {
  const properties: Property[] = [
    dependencyProperty(SYSTEM_PROPERTY_IDS.DEPENDS_ON, [
      'opaque-blocker',
      'completed-blocker',
    ]),
    dependencyProperty(SYSTEM_PROPERTY_IDS.BLOCKING, [
      'opaque-dependent',
      'completed-dependent',
    ]),
  ];

  it('excludes self and all canonical Blocking IDs when choosing Blocked by', () => {
    expect(
      dependencyExcludedIds(properties, [], 'current', 'blockers')
    ).toEqual(new Set(['current', 'opaque-dependent', 'completed-dependent']));
  });

  it('excludes self and all canonical Blocked by IDs when choosing Blocking', () => {
    expect(
      dependencyExcludedIds(properties, [], 'current', 'dependents')
    ).toEqual(new Set(['current', 'opaque-blocker', 'completed-blocker']));
    expect(dependencyExcludedIds([], [], 'current', 'dependents')).toEqual(
      new Set(['current'])
    );
  });

  it('uses complete host relationships when canonical state is unavailable', () => {
    expect(
      dependencyExcludedIds(undefined, properties, 'current', 'blockers')
    ).toEqual(new Set(['current', 'opaque-dependent', 'completed-dependent']));
    expect(
      dependencyExcludedIds(undefined, properties, 'current', 'dependents')
    ).toEqual(new Set(['current', 'opaque-blocker', 'completed-blocker']));
  });

  it('prefers canonical relationships and does not restore stale host links', () => {
    expect(
      dependencyExcludedIds(
        [
          dependencyProperty(SYSTEM_PROPERTY_IDS.BLOCKING, [
            'canonical-dependent',
          ]),
        ],
        properties,
        'current',
        'blockers'
      )
    ).toEqual(new Set(['current', 'canonical-dependent']));
    expect(
      dependencyExcludedIds(
        [dependencyProperty(SYSTEM_PROPERTY_IDS.BLOCKING, [])],
        properties,
        'current',
        'blockers'
      )
    ).toEqual(new Set(['current']));
    expect(
      dependencyExcludedIds([], properties, 'current', 'dependents')
    ).toEqual(new Set(['current']));
  });

  it('retains unchanged selected references even when an opposite link now excludes them', () => {
    const selected = [
      { entity_id: 'opaque-dependent', entity_type: 'TASK' as const },
      { entity_id: 'completed-dependent', entity_type: 'TASK' as const },
    ];
    const excluded = dependencyExcludedIds(
      properties,
      [],
      'current',
      'blockers'
    );
    expect(selected.every((ref) => excluded.has(ref.entity_id))).toBe(true);
    const updated = updateEntityReferences(
      selected,
      new Set([...selected.map((ref) => ref.entity_id), 'new']),
      [{ id: 'new', entity_type: 'TASK' }]
    );
    expect(updated).toEqual([
      ...selected,
      { entity_id: 'new', entity_type: 'TASK' },
    ]);
  });
});

describe('useQuickAccessEntities', () => {
  it('does not recreate a paged list when its factory reads reactive loading state', () => {
    createRoot((dispose) => {
      try {
        const [loading, setLoading] = createSignal(false);
        const [field, setField] = createSignal<{
          kind: 'USER' | 'DOCUMENT';
          label: string;
        }>({ kind: 'USER', label: 'Initial' });
        lists.create.mockImplementation(() => {
          loading();
          return {
            items: () => [],
            totalCount: () => 0,
            isLoading: loading,
            isLoadingMore: loading,
            error: () => undefined,
            hasMore: () => false,
            loadMore: async () => {},
          };
        });
        const source = useQuickAccessEntities(() => field().kind);
        expect(lists.create).toHaveBeenCalledOnce();
        setLoading(true);
        expect(source.isLoading()).toBe(true);
        expect(source.items()).toEqual([]);
        expect(lists.create).toHaveBeenCalledOnce();
        setField({ kind: 'USER', label: 'Renamed without changing scope' });
        expect(lists.create).toHaveBeenCalledOnce();
        setField({ kind: 'DOCUMENT', label: 'Document scope' });
        expect(lists.create).toHaveBeenCalledTimes(2);
      } finally {
        dispose();
        lists.create.mockReset();
      }
    });
  });

  it('lists nothing for an entity type a newer service added', () => {
    const fromNewerService = JSON.parse('"AGENT_SESSION"');

    expect(useQuickAccessEntities(() => fromNewerService).items()).toEqual([]);
  });

  it('defaults to property people mode and forwards recipient mode when requested', () => {
    createRoot((dispose) => {
      try {
        lists.create.mockImplementation(() => ({
          items: () => [],
          totalCount: () => 0,
          isLoading: () => false,
          isLoadingMore: () => false,
          error: () => undefined,
          hasMore: () => false,
          loadMore: async () => {},
        }));
        useQuickAccessEntities(() => 'USER');
        useQuickAccessEntities(
          () => 'USER',
          () => '',
          () => true,
          undefined,
          undefined,
          undefined,
          () => 'recipient'
        );
        expect(lists.create).toHaveBeenNthCalledWith(
          1,
          expect.objectContaining({ peopleMode: 'property' })
        );
        expect(lists.create).toHaveBeenNthCalledWith(
          2,
          expect.objectContaining({ peopleMode: 'recipient' })
        );
      } finally {
        dispose();
        lists.create.mockReset();
      }
    });
  });
});

describe('canSuggestUser', () => {
  const user = (email: string, name: string): CombinedEntity => ({
    kind: 'user',
    id: `macro|${email}`,
    data: { id: `macro|${email}`, email, name },
  });

  it('hides unselected automated addresses until their full address is typed', () => {
    const noreply = user('noreply@example.com', 'No Reply');
    const notifications = user('notifications@example.com', 'Alerts');
    const person = user('alice@example.com', 'Alice');

    expect(canSuggestUser(person, false, '')).toBe(true);
    expect(canSuggestUser(person, false, 'ali')).toBe(true);

    expect(canSuggestUser(noreply, false, '')).toBe(false);
    expect(canSuggestUser(noreply, false, 'noreply')).toBe(false);
    expect(canSuggestUser(notifications, false, 'notif')).toBe(false);

    expect(canSuggestUser(noreply, false, 'noreply@example.com')).toBe(true);
    expect(canSuggestUser(noreply, false, ' NOREPLY@example.com ')).toBe(true);
    expect(canSuggestUser(noreply, false, 'macro|noreply@example.com')).toBe(
      true
    );
  });

  it('keeps an automated guest shown when already selected', () => {
    const noreply = user('noreply@example.com', 'No Reply');

    expect(canSuggestUser(noreply, true, '')).toBe(true);
    expect(canSuggestUser(noreply, true, 'noreply')).toBe(true);
  });
});

describe('createEntitySearchConfig', () => {
  it('should return correct search config with same weights as MentionsMenu', () => {
    const [domain] = createSignal('example.com');
    const config = createEntitySearchConfig(domain);

    expect(config.fuzzyWeight).toBe(0.5);
    expect(config.timeWeight).toBe(0.4);
    expect(config.brevityWeight).toBe(0.1);
    expect(config.boostFn).toBeDefined();
  });

  it('should boost users with same domain', () => {
    const [domain] = createSignal('example.com');
    const config = createEntitySearchConfig(domain);

    const userEntity: CombinedEntity = {
      kind: 'user',
      id: 'user-1',
      data: {
        id: 'user-1',
        email: 'test@example.com',
        name: 'Test User',
      } as IUser,
    };

    const boost = config.boostFn!(userEntity);
    expect(boost).toBe(0.5);
  });

  it('should not boost users with different domain', () => {
    const [domain] = createSignal('example.com');
    const config = createEntitySearchConfig(domain);

    const userEntity: CombinedEntity = {
      kind: 'user',
      id: 'user-1',
      data: {
        id: 'user-1',
        email: 'test@other.com',
        name: 'Test User',
      } as IUser,
    };

    const boost = config.boostFn!(userEntity);
    expect(boost).toBe(0);
  });

  it('should not boost non-user entities', () => {
    const [domain] = createSignal('example.com');
    const config = createEntitySearchConfig(domain);

    const channelEntity: CombinedEntity = {
      kind: 'entity',
      id: 'channel-1',
      data: {
        type: 'channel',
        id: 'channel-1',
        name: 'Test Channel',
        ownerId: 'owner-1',
        channelType: 'public',
      },
    };

    const boost = config.boostFn!(channelEntity);
    expect(boost).toBe(0);
  });

  it('should be reactive to domain changes', () => {
    const [domain, setDomain] = createSignal('example.com');
    const config = createEntitySearchConfig(domain);

    const userEntity: CombinedEntity = {
      kind: 'user',
      id: 'user-1',
      data: {
        id: 'user-1',
        email: 'test@example.com',
        name: 'Test User',
      } as IUser,
    };

    expect(config.boostFn!(userEntity)).toBe(0.5);

    setDomain('other.com');
    expect(config.boostFn!(userEntity)).toBe(0);
  });

  it('should boost current user (self) to top with high boost value', () => {
    const [domain] = createSignal('example.com');
    const [userId] = createSignal('current-user-id');
    const config = createEntitySearchConfig(domain, userId);

    const selfEntity: CombinedEntity = {
      kind: 'user',
      id: 'current-user-id',
      data: {
        id: 'current-user-id',
        email: 'self@example.com',
        name: 'Current User',
      } as IUser,
    };

    const boost = config.boostFn!(selfEntity);
    expect(boost).toBe(10); // High boost for self
  });

  it('should prioritize self-boost over domain boost', () => {
    const [domain] = createSignal('example.com');
    const [userId] = createSignal('current-user-id');
    const config = createEntitySearchConfig(domain, userId);

    // Self user with same domain - should get self boost (10), not domain boost (0.5)
    const selfEntity: CombinedEntity = {
      kind: 'user',
      id: 'current-user-id',
      data: {
        id: 'current-user-id',
        email: 'self@example.com',
        name: 'Current User',
      } as IUser,
    };

    const boost = config.boostFn!(selfEntity);
    expect(boost).toBe(10);
  });

  it('should still apply domain boost for non-self users when currentUserId is provided', () => {
    const [domain] = createSignal('example.com');
    const [userId] = createSignal('current-user-id');
    const config = createEntitySearchConfig(domain, userId);

    const otherUserSameDomain: CombinedEntity = {
      kind: 'user',
      id: 'other-user-id',
      data: {
        id: 'other-user-id',
        email: 'other@example.com',
        name: 'Other User',
      } as IUser,
    };

    const boost = config.boostFn!(otherUserSameDomain);
    expect(boost).toBe(0.5); // Domain boost for same domain
  });

  it('should not boost non-self users with different domain', () => {
    const [domain] = createSignal('example.com');
    const [userId] = createSignal('current-user-id');
    const config = createEntitySearchConfig(domain, userId);

    const otherUserDifferentDomain: CombinedEntity = {
      kind: 'user',
      id: 'other-user-id',
      data: {
        id: 'other-user-id',
        email: 'other@different.com',
        name: 'Other User',
      } as IUser,
    };

    const boost = config.boostFn!(otherUserDifferentDomain);
    expect(boost).toBe(0);
  });
});

describe('sortEntitiesWithSelfFirst', () => {
  it('should move self to the front of the list', () => {
    const entities: CombinedEntity[] = [
      {
        kind: 'user',
        id: 'user-1',
        data: {
          id: 'user-1',
          email: 'user1@example.com',
          name: 'User 1',
        } as IUser,
      },
      {
        kind: 'user',
        id: 'current-user',
        data: {
          id: 'current-user',
          email: 'me@example.com',
          name: 'Me',
        } as IUser,
      },
      {
        kind: 'user',
        id: 'user-2',
        data: {
          id: 'user-2',
          email: 'user2@example.com',
          name: 'User 2',
        } as IUser,
      },
    ];

    const result = sortEntitiesWithSelfFirst(entities, 'current-user');

    expect(result[0].id).toBe('current-user');
    expect(result[1].id).toBe('user-1');
    expect(result[2].id).toBe('user-2');
  });

  it('should return entities unchanged if self is already first', () => {
    const entities: CombinedEntity[] = [
      {
        kind: 'user',
        id: 'current-user',
        data: {
          id: 'current-user',
          email: 'me@example.com',
          name: 'Me',
        } as IUser,
      },
      {
        kind: 'user',
        id: 'user-1',
        data: {
          id: 'user-1',
          email: 'user1@example.com',
          name: 'User 1',
        } as IUser,
      },
    ];

    const result = sortEntitiesWithSelfFirst(entities, 'current-user');

    expect(result).toEqual(entities);
  });

  it('should return entities unchanged if self is not in the list', () => {
    const entities: CombinedEntity[] = [
      {
        kind: 'user',
        id: 'user-1',
        data: {
          id: 'user-1',
          email: 'user1@example.com',
          name: 'User 1',
        } as IUser,
      },
      {
        kind: 'user',
        id: 'user-2',
        data: {
          id: 'user-2',
          email: 'user2@example.com',
          name: 'User 2',
        } as IUser,
      },
    ];

    const result = sortEntitiesWithSelfFirst(entities, 'current-user');

    expect(result).toEqual(entities);
  });

  it('should return entities unchanged if currentUserId is undefined', () => {
    const entities: CombinedEntity[] = [
      {
        kind: 'user',
        id: 'user-1',
        data: {
          id: 'user-1',
          email: 'user1@example.com',
          name: 'User 1',
        } as IUser,
      },
    ];

    const result = sortEntitiesWithSelfFirst(entities, undefined);

    expect(result).toEqual(entities);
  });

  it('should only move user entities, not other entity types', () => {
    const entities: CombinedEntity[] = [
      {
        kind: 'entity',
        id: 'current-user',
        data: {
          type: 'channel',
          id: 'current-user',
          name: 'Channel',
        } as EntityData,
      },
      {
        kind: 'user',
        id: 'user-1',
        data: {
          id: 'user-1',
          email: 'user1@example.com',
          name: 'User 1',
        } as IUser,
      },
    ];

    const result = sortEntitiesWithSelfFirst(entities, 'current-user');

    // Should not move the channel entity even though ID matches
    expect(result[0].kind).toBe('entity');
    expect(result[1].kind).toBe('user');
  });

  it('should not mutate the original array', () => {
    const entities: CombinedEntity[] = [
      {
        kind: 'user',
        id: 'user-1',
        data: {
          id: 'user-1',
          email: 'user1@example.com',
          name: 'User 1',
        } as IUser,
      },
      {
        kind: 'user',
        id: 'current-user',
        data: {
          id: 'current-user',
          email: 'me@example.com',
          name: 'Me',
        } as IUser,
      },
    ];

    const originalFirst = entities[0];
    sortEntitiesWithSelfFirst(entities, 'current-user');

    expect(entities[0]).toBe(originalFirst);
  });
});

describe('DATABASE_ROW entity support', () => {
  it('includes DATABASE_ROW in PICKABLE_ENTITY_TYPES and maps row metadata cleanly', () => {
    expect(PICKABLE_ENTITY_TYPES).toContain('DATABASE_ROW');
    expect(allowsEntityType('DATABASE_ROW', 'DATABASE_ROW')).toBe(true);
    expect(allowsEntityType(undefined, 'DATABASE_ROW')).toBe(true);
    expect(allowsEntityType('TASK', 'DATABASE_ROW')).toBe(false);
    expect(getEntityTypePluralLabel('DATABASE_ROW')).toBe('database rows');

    const row = databaseRowToEntity({
      id: 'row-1',
      tableId: 'table-1',
      databaseId: 'db-1',
      title: 'Launch checklist',
      tableName: 'Milestones',
      databaseName: 'Ops',
      updatedAt: '2026-12-09T18:00:00Z',
    });

    expect(getEntityType(row)).toBe('DATABASE_ROW');
    expect(getEntityName(row)).toBe('Launch checklist');
    expect(getEntitySearchText(row)).toBe('Launch checklist | Ops Milestones');
    expect(getEntityTimestampedItem(row)).toEqual({
      updatedAt: '2026-12-09T18:00:00Z',
    });

    const untitled = databaseRowToEntity({
      id: 'row-2',
      tableId: 'table-1',
      databaseId: 'db-1',
      title: '',
      tableName: 'Milestones',
      databaseName: 'Ops',
      updatedAt: '2026-12-09T18:00:00Z',
    });
    expect(getEntityName(untitled)).toBe('Untitled row');
  });
});
