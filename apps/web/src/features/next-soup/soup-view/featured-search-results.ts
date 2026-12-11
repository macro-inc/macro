import { orderByNameMatch } from '@app/features/soup/search/utils';
import type { EntityData } from '@entity';
import type { WithSearch } from '@entity/types/search';

/**
 * Gives each local name match the row data its Soup record carries, keeping
 * the match's own highlight.
 */
export function withFeaturedRowData<T extends WithSearch<EntityData>>(
  local: readonly T[],
  rows: readonly EntityData[]
): T[] {
  if (rows.length === 0) return [...local];
  const byId = new Map(rows.map((row) => [row.id, row]));
  return local.map((entity) => {
    const row = byId.get(entity.id);
    if (!row || row.type !== entity.type) return entity;
    return { ...row, search: entity.search } as T;
  });
}

/**
 * Moves the featured rows that the list still shows to its top, and the
 * leading rows right after them. A featured id the view's filters dropped is
 * not featured. Folded ids leave the list until they are featured.
 */
export function featureSearchResults<T extends { id: string }>(
  entities: readonly T[],
  featuredIds: readonly string[],
  foldedIds: readonly string[] = [],
  leadingIds: readonly string[] = []
): { entities: T[]; featuredIds: string[] } {
  const folded = new Set(foldedIds);
  const listed = folded.size
    ? entities.filter((entity) => !folded.has(entity.id))
    : entities;
  if (featuredIds.length === 0 && leadingIds.length === 0)
    return { entities: [...listed], featuredIds: [] };
  const byId = new Map(listed.map((entity) => [entity.id, entity]));
  const pick = (ids: readonly string[]) =>
    ids.flatMap((id) => {
      const entity = byId.get(id);
      return entity ? [entity] : [];
    });
  const featured = pick(featuredIds);
  const shown = new Set(featured.map((entity) => entity.id));
  const leading = pick(leadingIds).filter((entity) => !shown.has(entity.id));
  for (const entity of leading) shown.add(entity.id);
  return {
    entities: [
      ...featured,
      ...leading,
      ...listed.filter((entity) => !shown.has(entity.id)),
    ],
    featuredIds: featured.map((entity) => entity.id),
  };
}

/** The most name matches Search lists above the rest of its results. */
const BEST_MATCH_COUNT = 3;

/**
 * Search's best matches among the local name matches: one-to-one DMs whose
 * person matches the text, then everything else by how well its name matches
 * (whole name, first word, its start, a later word, inside a word), channels before
 * documents and tasks before group chats, smaller group chats first. The
 * first {@link BEST_MATCH_COUNT} lead the list; the other chats wait behind
 * one row, so a first name shared by dozens of chats stays one screen of
 * results, and the other matches start the rest. Ties keep the local
 * search's own order.
 */
export function rankBestMatches(
  local: readonly EntityData[],
  text: string
): { best: string[]; moreChats: string[]; others: string[] } {
  const ranked = orderByNameMatch(local, (entity) => entity, text);
  const rest = ranked.slice(BEST_MATCH_COUNT);
  return {
    best: ranked.slice(0, BEST_MATCH_COUNT).map((entity) => entity.id),
    moreChats: rest
      .filter((entity) => entity.type === 'channel')
      .map((entity) => entity.id),
    others: rest
      .filter((entity) => entity.type !== 'channel')
      .map((entity) => entity.id),
  };
}

/**
 * The chats Search folds behind its best matches: its other name matches,
 * then the chats among its other results that the name search matched past
 * the most it lists by name, which the search service's pages bring in.
 */
export function foldedChats(
  entities: readonly { id: string }[],
  ranked: { best: readonly string[]; moreChats: readonly string[] },
  channelMatchIds: readonly string[]
): string[] {
  const matched = new Set(channelMatchIds);
  const placed = new Set([...ranked.best, ...ranked.moreChats]);
  return [
    ...ranked.moreChats,
    ...entities
      .filter((entity) => matched.has(entity.id) && !placed.has(entity.id))
      .map((entity) => entity.id),
  ];
}
