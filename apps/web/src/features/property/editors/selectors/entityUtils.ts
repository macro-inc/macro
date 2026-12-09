import type { EntityAppearance } from '@app/features/entity-appearance/core/appearance';
import { isBotPrincipalId } from '@core/constant/macroAgent';
import {
  type Bucket,
  type EntityItem,
  type QuickAccessItem,
  type UserItem,
  useQuickAccess,
} from '@core/context/quickAccess';
import { deduplicateContactItems } from '@core/context/quickAccess/crm-contacts';
import {
  BUCKET_COMBINATIONS,
  type QuickAccessListOptions,
} from '@core/context/quickAccess/types';
import type { IUser } from '@core/user';
import { isSuggestedAddress } from '@core/user/automated-address';
import {
  createFreshSearch,
  type FreshSortConfig,
  NAME_MATCH_RANKING,
  type TimestampedItem,
} from '@core/util/freshSort';
import type {
  ChannelEntity,
  ChatEntity,
  CrmCompanyEntity,
  CrmContactEntity,
  DocumentEntity,
  EmailEntity,
  EntityData,
  InitiativeEntity,
  ProjectEntity,
  TaskEntity,
} from '@entity';
import { isTaskEntity } from '@entity';
import { isTaskClosed } from '@entity/utils/task-properties';
import type { TaskStatusCategories } from '@property/utils/task-status';
import { EntityType } from '@service-properties/generated/schemas/entityType';
import { type Accessor, createMemo, untrack } from 'solid-js';
import { match, P } from 'ts-pattern';

export type DatabaseRowEntity = {
  id: string;
  tableId: string;
  databaseId: string;
  title: string;
  tableName: string;
  databaseName: string;
  databaseAppearance?: EntityAppearance;
  updatedAt: string;
};

export type EntityTypeItemMap = {
  USER: UserItem;
  CHANNEL: EntityItem<ChannelEntity>;
  DOCUMENT: EntityItem<DocumentEntity>;
  PROJECT: EntityItem<ProjectEntity>;
  CHAT: EntityItem<ChatEntity>;
  TASK: EntityItem<TaskEntity>;
  THREAD: EntityItem<EmailEntity>;
  COMPANY: EntityItem<CrmCompanyEntity>;
  CONTACT: EntityItem<CrmContactEntity>;
  INITIATIVE: EntityItem<InitiativeEntity>;
  // Call records aren't entity-reference targets in quickAccess.
  CALL_RECORD: never;
  CALENDAR_EVENT: never;
  // Database rows come from server-backed search rather than quickAccess.
  DATABASE_ROW: never;
};

/**
 * Maps EntityType to quickAccess buckets
 */
function entityTypeToBuckets(entityType: EntityType): readonly Bucket[] {
  const buckets = match(entityType)
    .with('USER', () => ['person'] as const)
    .with('CHANNEL', () => ['channel', 'dm'] as const)
    .with('DOCUMENT', () => ['document', 'note'] as const)
    .with('PROJECT', () => ['project'] as const)
    .with('CHAT', () => ['chat'] as const)
    .with('TASK', () => ['task'] as const)
    .with('THREAD', () => ['email'] as const) // Note: emails aren't in quickAccess yet, handled separately
    .with('INITIATIVE', () => ['initiative'] as const)
    .with('COMPANY', () => ['crm_company'] as const)
    .with('CONTACT', () => ['crm_contact'] as const)
    .with('CALL_RECORD', () => [] as const) // Call records aren't in quickAccess
    .with('CALENDAR_EVENT', () => [] as const) // Calendar events aren't in quickAccess
    .with('DATABASE_ROW', () => [] as const) // Database rows aren't in quickAccess
    .exhaustive(() => [] as const);
  return buckets;
}

/**
 * The kinds the entity selector can search and pick: those with a source.
 * Email threads and database rows come from their own server searches rather
 * than Quick Access.
 */
export const PICKABLE_ENTITY_TYPES: readonly EntityType[] = Object.values(
  EntityType
).filter(
  (type) => entityTypeToBuckets(type).length > 0 || type === 'DATABASE_ROW'
);

/** Whether a selector limited to `allowed` (unset: any kind) offers `type`. */
export function allowsEntityType(
  allowed: EntityType | EntityType[] | null | undefined,
  type: EntityType
): boolean {
  if (!allowed) return true;
  return Array.isArray(allowed) ? allowed.includes(type) : allowed === type;
}

/**
 * Hook to get QuickAccessItems for a given EntityType.
 * Returns items from the appropriate buckets based on entity type.
 */
export function useQuickAccessEntities<T extends EntityType>(
  entityType: Accessor<T | T[] | null | undefined>,
  searchTerm: Accessor<string> = () => '',
  enabled: Accessor<boolean> = () => true,
  excludedPeople?: Accessor<ReadonlySet<string>>,
  readsCache?: Accessor<boolean>,
  documentPermissions?: Accessor<boolean>,
  peopleMode?: Accessor<QuickAccessListOptions['peopleMode']>
) {
  const quickAccess = useQuickAccess();

  const buckets = createMemo(
    () => {
      const entityType_ = entityType();
      if (!entityType_) return null;
      if (Array.isArray(entityType_))
        return entityType_.flatMap(entityTypeToBuckets);
      return entityTypeToBuckets(entityType_);
    },
    undefined,
    {
      equals: (previous, next) =>
        previous === next ||
        (!!previous &&
          !!next &&
          previous.length === next.length &&
          previous.every((bucket, index) => bucket === next[index])),
    }
  );
  const mode = createMemo(() => peopleMode?.() ?? 'property');
  const list = createMemo(() => {
    const b = buckets();
    if (b?.length === 0) return;
    const currentMode = mode();
    // Factory setup may read query state. Only a bucket or mode change should
    // replace its owner; pagination/loading must not recreate the list at page one.
    return untrack(() =>
      quickAccess.useList({
        buckets: b ?? BUCKET_COMBINATIONS.all,
        searchTerm,
        enabled,
        peopleMode: currentMode,
        excludedPeople,
        readsCache,
        documentPermissions,
      })
    );
  });
  const items = (): EntityTypeItemMap[T][] =>
    (list()?.items() ?? []) as EntityTypeItemMap[T][];
  return {
    items,
    isLoading: () => enabled() && (list()?.isLoading() ?? false),
    /** The current search has no answer yet; a refresh of one already on
     * screen is not a search. */
    isSearching: () => enabled() && (list()?.isSearching?.() ?? false),
    isLoadingMore: () => enabled() && (list()?.isLoadingMore() ?? false),
    hasMore: () => enabled() && (list()?.hasMore() ?? false),
    error: () => (enabled() ? list()?.error() : undefined),
    windowKey: () => (enabled() ? list()?.windowKey?.() : undefined),
    loadMore: async () => {
      if (enabled()) await list()?.loadMore();
    },
    // A list without its own retry reads its next page again.
    retry: async () => {
      const current = list();
      if (!enabled() || !current) return;
      await (current.retry ? current.retry() : current.loadMore());
    },
  };
}

/** Combined entity type for unified handling across entity selectors */
export type CombinedEntity =
  | { kind: 'entity'; id: string; data: EntityData }
  | { kind: 'user'; id: string; data: IUser }
  | { kind: 'database_row'; id: string; data: DatabaseRowEntity };

/** Cached permissions only hide known view-only choices; the server authorizes saves. */
export function canChooseBlockingTask(
  entity: CombinedEntity,
  selected = false
): boolean {
  if (selected) return true;
  if (entity.kind !== 'entity' || entity.data.type !== 'document') return false;
  if (entity.data.subType?.type !== 'task') return false;
  const permission =
    'viewerPermission' in entity.data
      ? entity.data.viewerPermission
      : undefined;
  return !(
    permission?.__typename === 'GraphqlAccessLevelPermission' &&
    permission.accessLevel === 'VIEW'
  );
}

/** Selected links stay removable; only new closed-task choices are hidden. */
export function canChooseDependencyTask(
  entity: CombinedEntity,
  selected = false,
  categories?: TaskStatusCategories
): boolean {
  if (selected) return true;
  if (entity.kind !== 'entity' || !isTaskEntity(entity.data)) return true;
  return !isTaskClosed(entity.data, categories);
}

/** Selected guests stay shown; automated mailboxes are hidden until their full address is typed. */
export function canSuggestUser(
  entity: CombinedEntity,
  selected = false,
  query = ''
): boolean {
  if (selected || entity.kind !== 'user') return true;
  return isSuggestedAddress(entity.data.email, query);
}

/** Converts a QuickAccessItem to CombinedEntity */
export function quickAccessItemToEntity(item: QuickAccessItem): CombinedEntity {
  if (item.kind === 'user') {
    return { kind: 'user', id: item.id, data: item.data };
  }
  return { kind: 'entity', id: item.id, data: item.data };
}

/** Maps an EntityData to a CombinedEntity */
function entityDataToEntity(data: EntityData): CombinedEntity {
  return { kind: 'entity', id: data.id, data };
}

/** Maps an IUser to a CombinedEntity */
export function userToEntity(user: IUser): CombinedEntity {
  return { kind: 'user', id: user.id, data: user };
}

/** Maps a DatabaseRowEntity search hit to a CombinedEntity */
export function databaseRowToEntity(row: DatabaseRowEntity): CombinedEntity {
  return { kind: 'database_row', id: row.id, data: row };
}

/** Maps an email entity to a CombinedEntity (alias for entityDataToEntity) */
export function threadMapper(email: EmailEntity): CombinedEntity {
  return entityDataToEntity(email);
}

/** Gets the display name for an entity */
export function getEntityName(entity: CombinedEntity): string {
  if (entity.kind === 'user') {
    const { name, email } = entity.data;
    if (name === email) return email.split('@')[0] || email;
    return name;
  }
  if (entity.kind === 'database_row') {
    return entity.data.title || 'Untitled row';
  }

  const data = entity.data;
  if (data.type === 'email') {
    return data.name ?? 'No Subject';
  }
  return data.name ?? '';
}

/** Gets searchable text for an entity (used with createFreshSearch) */
export function getEntitySearchText(entity: CombinedEntity): string {
  if (entity.kind === 'user') {
    const { name, email } = entity.data;
    if (name === email) return `${email} | ${email}`;
    return `${name} | ${email}`;
  }
  if (entity.kind === 'database_row') {
    return `${entity.data.title || 'Untitled row'} | ${entity.data.databaseName} ${entity.data.tableName}`;
  }
  if (entity.data.type === 'crm_contact') {
    return `${entity.data.name} | ${entity.data.email}`;
  }
  if (entity.data.type === 'crm_company') {
    const domains = entity.data.domains.map(({ domain }) => domain).join(' ');
    return domains ? `${entity.data.name} | ${domains}` : entity.data.name;
  }

  return entity.data.name ?? '';
}

/**
 * The properties-service entity type for an entity, or `undefined` when the
 * properties service can't reference it.
 */
export function getEntityType(entity: CombinedEntity): EntityType | undefined {
  if (entity.kind === 'user') {
    return 'USER';
  }
  if (entity.kind === 'database_row') {
    return 'DATABASE_ROW';
  }

  return match<EntityData, EntityType | undefined>(entity.data)
    .with({ type: 'channel' }, () => 'CHANNEL')
    .with({ type: 'document' }, (data) =>
      data.subType?.type === 'task' ? 'TASK' : 'DOCUMENT'
    )
    .with({ type: 'chat' }, () => 'CHAT')
    .with({ type: 'project' }, () => 'PROJECT')
    .with({ type: 'email' }, () => 'THREAD')
    .with({ type: 'crm_company' }, () => 'COMPANY')
    .with({ type: 'crm_contact' }, () => 'CONTACT')
    .with({ type: 'initiative' }, () => 'INITIATIVE')
    .with({ type: 'call' }, () => 'CALL_RECORD')
    .with({ type: 'calendar_event' }, () => 'CALENDAR_EVENT')
    .with(
      {
        type: P.union(
          'agent_session',
          'channel_message',
          'channel_thread',
          'database',
          'form',
          'harness',
          'team',
          'routine',
          'foreign'
        ),
      },
      () => undefined
    )
    .exhaustive(() => undefined);
}

/** Check if entity is a channel */
export function isChannelEntity(item: CombinedEntity): boolean {
  return item.kind === 'entity' && item.data.type === 'channel';
}

/** Get timestamped item from combined entity */
export function getEntityTimestampedItem<T extends CombinedEntity>(
  item: T
): TimestampedItem {
  if (item.kind === 'user') {
    return {
      lastInteraction: item.data.lastInteraction,
    };
  }
  if (item.kind === 'database_row') {
    return {
      updatedAt: item.data.updatedAt,
    };
  }

  const data = item.data;
  return {
    updatedAt: data.updatedAt,
    viewedAt: data.viewedAt,
  };
}

/**
 * Creates search config for entity searches with same-domain boost and self-boost.
 * Uses the same preset as MentionsMenu and RecipientSelector for consistency.
 * When currentUserId is provided, the current user will be boosted to the top of the list.
 */
export function createEntitySearchConfig<T extends CombinedEntity>(
  currentUserDomain: Accessor<string | undefined>,
  currentUserId?: Accessor<string | undefined>
): FreshSortConfig<T> {
  const boostFn = (item: T): number => {
    // Boost self to top of list (high boost value ensures it appears first)
    if (currentUserId && item.kind === 'user') {
      const userId = currentUserId();
      if (userId && item.data.id === userId) {
        return 10; // High boost to ensure self appears at top
      }
    }

    const userDomain = currentUserDomain();
    if (!userDomain) return 0;

    // Check if this is a user entity with email
    if (item.kind === 'user' && item.data.email) {
      const email = item.data.email;
      const itemDomain = email.split('@')[1];
      return itemDomain === userDomain ? 0.5 : 0;
    }

    return 0;
  };

  return {
    fuzzyWeight: 0.5,
    timeWeight: 0.4,
    brevityWeight: 0.1,
    boostFn,
  };
}

/**
 * Searches an explicit people-and-agents roster (assignees) by name match, as
 * the @ menu does, so `rankAgentsAfterPeople` can tell how well each row matches.
 */
export function createRosterSearch(
  currentUserDomain: Accessor<string | undefined>,
  currentUserId: Accessor<string | undefined>
) {
  return createFreshSearch<CombinedEntity>({
    config: {
      ...createEntitySearchConfig(currentUserDomain, currentUserId),
      ...NAME_MATCH_RANKING,
    },
    getName: getEntitySearchText,
    getDisplayName: getEntityName,
    isPersonItem: (entity) =>
      entity.kind === 'user' && !isBotPrincipalId(entity.id),
    getTimestamp: getEntityTimestampedItem,
  });
}

/**
 * Sorts entities with the current user (self) at the top of the list.
 * Use this when displaying entities without a search query to ensure
 * the current user appears first in the assignees list.
 */
export function sortEntitiesWithSelfFirst<T extends CombinedEntity>(
  entities: T[],
  currentUserId: string | undefined
): T[] {
  if (!currentUserId) return entities;

  const selfIndex = entities.findIndex(
    (e) => e.kind === 'user' && e.data.id === currentUserId
  );

  // If self not found or already at top, return as-is
  if (selfIndex <= 0) return entities;

  // Move self to the front
  const result = [...entities];
  const [self] = result.splice(selfIndex, 1);
  result.unshift(self);
  return result;
}

const MAX_VISIBLE_ENTITIES_NO_SEARCH = 50;
const MAX_SEARCH_RESULTS = 20;

/** Server contact matches join the Quick Access rows, one row per email.
 * Rows the picker excludes leave first, so they never displace an eligible
 * record of the same email. */
export function withServerContacts(
  items: readonly QuickAccessItem[],
  server: readonly QuickAccessItem[],
  excluded: (id: string) => boolean
): readonly QuickAccessItem[] {
  if (server.length === 0) return items;
  const listed = new Set(items.map((item) => item.id));
  return deduplicateContactItems(
    [...items, ...server.filter((item) => !listed.has(item.id))].filter(
      (item) => !excluded(item.id)
    )
  );
}

export function getMaxLocalResults(
  hasExplicitUserPool: boolean,
  hasSearchTerm: boolean,
  availableResultCount: number
): number {
  // Query-backed lists already bound each loaded page. Only explicit user
  // rosters, which have no pagination, retain the local display caps.
  if (!hasExplicitUserPool) return availableResultCount;
  return hasSearchTerm ? MAX_SEARCH_RESULTS : MAX_VISIBLE_ENTITIES_NO_SEARCH;
}

/** The kind a picker lists, in its empty-state message. */
export function getEntityTypePluralLabel(
  entityType: EntityType | EntityType[] | null | undefined
): string {
  if (!entityType || Array.isArray(entityType)) return 'entities';
  switch (entityType) {
    case 'USER':
      return 'users';
    case 'DOCUMENT':
      return 'documents';
    case 'CHANNEL':
      return 'channels';
    case 'PROJECT':
      return 'projects';
    case 'CHAT':
      return 'chats';
    case 'COMPANY':
      return 'companies';
    case 'CONTACT':
      return 'contacts';
    case 'THREAD':
      return 'emails';
    case 'TASK':
      return 'tasks';
    case 'INITIATIVE':
      return 'projects';
    case 'DATABASE_ROW':
      return 'database rows';
    default:
      return 'entities';
  }
}
