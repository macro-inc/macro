import { arrayEquals } from '@core/util/compareUtils';
import { debouncedDependent } from '@core/util/debounce';
import type { EntityData } from '@entity';
import { queryReadyGate } from '@queries/gate';
import type { SoupEntityRef } from '@queries/soup/graphql/entity-input';
import { chainTrees, literalTree } from '@queries/soup/graphql/filter-ast';
import { useSoupItemsQuery } from '@queries/soup/items';
import type { SoupInitialInput } from '@service-storage/graphql/generated/graphql';
import { type Accessor, createMemo } from 'solid-js';
import {
  compileGraphqlFilterTrees,
  defineQueryFilters,
  queryStateFrom,
  soupInputFromTrees,
} from '../filters/filter-store';
import { rankBestMatches } from '../soup-view/featured-search-results';

/** Featured rows change with every keystroke; read the ones typing settles on. */
const FEATURED_READ_DEBOUNCE_MS = 150;

/**
 * The kinds of local name match a search features whose list rows Soup reads
 * by id, with their cache entity type.
 */
const FEATURED_ROW_KINDS = {
  document: 'DOCUMENT',
  channel: 'CHANNEL',
  chat: 'CHAT',
  project: 'PROJECT',
} as const satisfies Record<string, SoupEntityRef['entityType']>;

/** The filter that names each kind's rows by id, but folders'. */
const FEATURED_ROW_INCLUDE = {
  document: 'documentId',
  channel: 'channelId',
  chat: 'chatId',
} as const;

type FeaturedRowKind = keyof typeof FEATURED_ROW_KINDS;

/** A featured local name match Soup can read the list row of. */
export type FeaturedRowRef = { type: FeaturedRowKind; id: string };

const isFeaturedRowKind = (type: string): type is FeaturedRowKind =>
  type in FEATURED_ROW_KINDS;

/** The local name matches whose list rows come from Soup. */
function featuredRowRefs(local: readonly EntityData[]): FeaturedRowRef[] {
  return local.flatMap((entity) =>
    isFeaturedRowKind(entity.type) ? [{ type: entity.type, id: entity.id }] : []
  );
}

/**
 * The featured rows a list reads, in two reads. On Search, `listed` holds the
 * name matches it lists but the chats it folds behind its best matches, and
 * `unfolded` those chats once they are listed: a read of their own, so
 * unfolding them leaves the rows already read in place. Elsewhere, `listed`
 * holds the documents among the name matches.
 */
export function featuredRowReads(
  local: readonly EntityData[],
  list: { searchView: boolean; text: string; chatsFolded: boolean }
): { listed: FeaturedRowRef[]; unfolded: FeaturedRowRef[] } {
  const refs = featuredRowRefs(local);
  if (!list.searchView)
    return {
      listed: refs.filter((ref) => ref.type === 'document'),
      unfolded: [],
    };
  const folded = new Set(rankBestMatches(local, list.text).moreChats);
  const isFolded = (ref: FeaturedRowRef) =>
    ref.type === 'channel' && folded.has(ref.id);
  return {
    listed: refs.filter((ref) => !isFolded(ref)),
    unfolded: list.chatsFolded ? [] : refs.filter(isFolded),
  };
}

export function featuredRowsSoupInput(
  refs: readonly FeaturedRowRef[]
): SoupInitialInput {
  const include: Record<string, string[]> = {};
  const folderIds: string[] = [];
  for (const { type, id } of refs) {
    if (type === 'project') {
      folderIds.push(id);
      continue;
    }
    const field = FEATURED_ROW_INCLUDE[type];
    include[field] = [...(include[field] ?? []), id];
  }
  const trees = compileGraphqlFilterTrees(
    queryStateFrom(defineQueryFilters({ include }))
  );
  // `folderId` names a folder's subfolders; the folder's own row is
  // `projectIdSelf`.
  if (folderIds.length > 0)
    trees.pf = chainTrees(
      'or',
      folderIds.map((projectIdSelf) => literalTree({ projectIdSelf }))
    );
  return soupInputFromTrees(trees, {
    limit: Math.max(1, refs.length),
    sort: { method: 'UPDATED_AT' },
  }).initial;
}

const refKey = ({ type, id }: FeaturedRowRef) => `${type}:${id}`;

/**
 * The list rows of the documents, tasks, channels, chats and folders a search
 * features by name. Local name matches carry no list properties, so the
 * featured ones are read as Soup rows: from the cache when it holds them,
 * from the server otherwise.
 */
export function useFeaturedRows(
  refs: Accessor<readonly FeaturedRowRef[]>
): Accessor<EntityData[]> {
  const featured = createMemo(
    () => {
      const byKey = new Map(refs().map((ref) => [refKey(ref), ref]));
      return [...byKey.keys()].sort().map((key) => byKey.get(key)!);
    },
    [],
    { equals: (a, b) => arrayEquals(a.map(refKey), b.map(refKey)) }
  );
  const settled = debouncedDependent(featured, FEATURED_READ_DEBOUNCE_MS);
  const query = useSoupItemsQuery(
    () => featuredRowsSoupInput(settled()),
    () => ({
      enabled: settled().length > 0,
      staleTime: 30_000,
      graphqlCacheFirstEntities: settled().map(({ type, id }) => ({
        entityType: FEATURED_ROW_KINDS[type],
        entityId: id,
      })),
    })
  );
  return () =>
    settled().length > 0 && queryReadyGate(query) ? query.data.entities : [];
}
