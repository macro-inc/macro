import {
  compileGraphqlFilterTrees,
  defineQueryFilters,
  queryStateFrom,
  soupInputFromTrees,
} from '@app/features/next-soup/filters/filter-store';
import { getEntityNotifications } from '@app/features/soup/entity-notifications';
import { arrayEquals } from '@core/util/compareUtils';
import { fireAndForget } from '@core/util/fireAndForget';
import type { EntityData } from '@entity';
import {
  createEffectOnEntityTypeNotification,
  notificationIsRead,
} from '@notifications/notification-helpers';
import type { NotificationSource } from '@notifications/notification-source';
import { queryReadyGate } from '@queries/gate';
import type { SoupEntityRef } from '@queries/soup/graphql/entity-input';
import { chainTrees, literalTree } from '@queries/soup/graphql/filter-ast';
import { type SoupItemsQuery, useSoupItemsQuery } from '@queries/soup/items';
import type { Favorite } from '@service-storage/generated/schemas/favorite';
import type { SoupInitialInput } from '@service-storage/graphql/generated/graphql';
import { type Accessor, createMemo, mapArray } from 'solid-js';

type FavoriteRef = Pick<Favorite, 'entityId' | 'entityType'>;

/** Favorites per read; Soup caps a client page at 500. */
const BATCH = 200;

/** The favorite kinds with an unread state, and their cache entity type. */
const UNREAD_KINDS = {
  document: 'DOCUMENT',
  project: 'PROJECT',
} as const satisfies Record<string, SoupEntityRef['entityType']>;

type UnreadKind = keyof typeof UNREAD_KINDS;

export type UnreadRef = { entityType: UnreadKind; entityId: string };

const isUnreadKind = (type: string): type is UnreadKind =>
  Object.hasOwn(UNREAD_KINDS, type);

const unreadKey = (type: string, id: string) => `${type}:${id}`;

const refKey = ({ entityType, entityId }: FavoriteRef) =>
  unreadKey(entityType, entityId);

const sameRefs = (a: readonly FavoriteRef[], b: readonly FavoriteRef[]) =>
  arrayEquals(a.map(refKey), b.map(refKey));

/** Where the unread state is read, and new notifications are heard. */
export type FavoritesUnreadSource = Pick<
  NotificationSource,
  'subscribe' | 'notificationsByEntity' | 'withLocalOverrides'
>;

/** Reads one batch of favorites' entities: `useSoupItemsQuery` in the app. */
export type ReadFavoriteEntities = (
  input: Accessor<SoupInitialInput | undefined>,
  options: Accessor<{
    enabled: boolean;
    keepPreviousData: true;
    graphqlCacheFirstEntities: SoupEntityRef[];
  }>
) => Pick<
  SoupItemsQuery,
  'data' | 'hasPageData' | 'isPending' | 'isEnabled' | 'refresh'
>;

/**
 * One Soup read of the given documents' and folders' own rows: for one
 * favorite, the input `favoriteUnreadSoupInput` sends.
 */
export function favoritesUnreadSoupInput(
  refs: readonly UnreadRef[]
): SoupInitialInput {
  const documentId: string[] = [];
  const folderId: string[] = [];
  for (const { entityType, entityId } of refs)
    (entityType === 'document' ? documentId : folderId).push(entityId);
  const trees = compileGraphqlFilterTrees(
    queryStateFrom(
      defineQueryFilters({
        include: {
          ...(documentId.length > 0 ? { documentId } : {}),
          ...(folderId.length > 0 ? { folderId } : {}),
        },
      })
    )
  );
  // folderId selects children; a favorite targets the folder itself.
  if (folderId.length > 0)
    trees.pf = chainTrees(
      'or',
      folderId.map((projectIdSelf) => literalTree({ projectIdSelf }))
    );
  return soupInputFromTrees(trees, {
    limit: Math.max(1, refs.length),
    sort: { method: 'UPDATED_AT' },
  }).initial;
}

/**
 * The documents and folders among `favorites`, once each and in key order,
 * split into the batches one read covers.
 */
export function favoriteUnreadBatches(
  favorites: readonly FavoriteRef[]
): UnreadRef[][] {
  const byKey = new Map<string, UnreadRef>();
  for (const { entityType, entityId } of favorites) {
    if (isUnreadKind(entityType))
      byKey.set(unreadKey(entityType, entityId), { entityType, entityId });
  }
  const refs = [...byKey.keys()].sort().map((key) => byKey.get(key)!);
  const batches: UnreadRef[][] = [];
  for (let start = 0; start < refs.length; start += BATCH)
    batches.push(refs.slice(start, start + BATCH));
  return batches;
}

/**
 * Which favorites have an unread notification, in one Soup read per 200
 * documents and folders instead of one per favorite. Each read answers from
 * the cache when it holds the rows, then from the server. A notification about
 * one of them reads its batch again. Database and form favorites have no
 * unread state.
 */
export function createFavoritesUnread(options: {
  favorites: Accessor<readonly FavoriteRef[]>;
  authenticated: Accessor<boolean | undefined>;
  source: FavoritesUnreadSource;
  read?: ReadFavoriteEntities;
}): (favorite: FavoriteRef) => boolean {
  const read = options.read ?? useSoupItemsQuery;
  const batches = createMemo(
    () => favoriteUnreadBatches(options.favorites()),
    [],
    { equals: (a, b) => sameRefs(a.flat(), b.flat()) }
  );
  const indexes = createMemo(() => batches().map((_, index) => index), [], {
    equals: arrayEquals,
  });
  // One read per batch position, so a changed batch reads again in place and
  // keeps its previous answer until the new one lands.
  const reads = createMemo(
    mapArray(indexes, (index) => {
      const refs = createMemo(() => batches()[index] ?? [], [], {
        equals: sameRefs,
      });
      const query = read(
        () =>
          refs().length > 0 ? favoritesUnreadSoupInput(refs()) : undefined,
        () => ({
          enabled: options.authenticated() === true && refs().length > 0,
          keepPreviousData: true,
          graphqlCacheFirstEntities: refs().map(({ entityType, entityId }) => ({
            entityType: UNREAD_KINDS[entityType],
            entityId,
          })),
        })
      );
      return { refs, query };
    })
  );

  for (const type of ['document', 'project'] as const) {
    createEffectOnEntityTypeNotification(
      options.source,
      type,
      (notification) => {
        const key = unreadKey(type, notification.entity_id);
        const batch = reads().find(({ refs }) =>
          refs().some((ref) => refKey(ref) === key)
        );
        if (batch?.query.isEnabled)
          fireAndForget(batch.query.refresh(), 'favorite-notifications');
      }
    );
  }

  const hasUnread = (entity: EntityData) =>
    getEntityNotifications(entity, options.source).some(
      (notification) => !notificationIsRead(notification)
    );

  // Sorted, so rows hear of a change only when the unread favorites change.
  const unreadKeys = createMemo(
    (previous: string[]) => {
      const unread: string[] = [];
      if (options.authenticated() !== true) return unread;
      const missing = new Set<string>();
      for (const { refs, query } of reads()) {
        const wanted = new Set(refs().map(refKey));
        if (queryReadyGate(query)) {
          for (const entity of query.data.entities) {
            const key = unreadKey(entity.type, entity.id);
            if (!wanted.delete(key)) continue;
            if (hasUnread(entity)) unread.push(key);
          }
        }
        // Until a batch answers for the favorites it holds now, it shows its
        // previous answer, which lacks one that moved into it when an earlier
        // favorite was removed: that favorite keeps its last state meanwhile.
        if (!query.hasPageData) for (const key of wanted) missing.add(key);
      }
      for (const key of previous) if (missing.has(key)) unread.push(key);
      return unread.sort();
    },
    [],
    { equals: arrayEquals }
  );

  return (favorite) => unreadKeys().includes(refKey(favorite));
}
