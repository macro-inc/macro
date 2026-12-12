import { isNamedForPeople } from '@channel/group-chat-name';
import { createFreshSearch } from '@core/util/freshSort';
import { fuzzyMatch } from '@core/util/fuzzy';
import {
  type OutsideMember,
  onlyMemberAddressMatch,
  otherMemberAddresses,
  outsideMemberMatch,
  participantOutsideMembers,
} from '@core/util/member-address-match';
import { mergeAdjacentMacroEmTags } from '@core/util/searchHighlight';
import type { EntityData, WithSearch } from '@entity';
import type { SoupSearchPoolEntry } from './context';

/** Takes a list of entity pools and returns unique entities present in every pool. */
export function intersectEntityPools(
  pools: readonly EntityData[][]
): EntityData[] {
  if (pools.length === 0) return [];
  if (pools.length === 1) return pools[0];

  const idCounts = new Map<string, number>();
  const entityById = new Map<string, EntityData>();

  for (const pool of pools) {
    const seen = new Set<string>();
    for (const entity of pool) {
      if (seen.has(entity.id)) continue;
      seen.add(entity.id);
      idCounts.set(entity.id, (idCounts.get(entity.id) ?? 0) + 1);
      if (!entityById.has(entity.id)) entityById.set(entity.id, entity);
    }
  }

  const result: EntityData[] = [];
  for (const [id, count] of idCounts) {
    if (count === pools.length) result.push(entityById.get(id)!);
  }
  return result;
}

/** Fuzzy-matches entity names and attaches local search highlights. */
export function nameFuzzySearchFilter<TEntity extends EntityData>(
  items: TEntity[],
  query: string
): WithSearch<TEntity>[] {
  if (!query) {
    return items.map((item) => ({
      ...item,
      search: {
        nameHighlight: null,
        senderHighlightTerms: null,
        contentHitData: null,
        source: 'local',
      },
    }));
  }

  return fuzzyMatch(query, items, (item) => item.name, { noSort: true }).map(
    ({ item, nameHighlight }) => ({
      ...item,
      search: {
        nameHighlight: mergeAdjacentMacroEmTags(nameHighlight),
        senderHighlightTerms: null,
        contentHitData: null,
        source: 'local',
      },
    })
  );
}

const straightApostrophes = (text: string) =>
  text.replace(/[\u2018\u2019]/g, "'");

/**
 * How well a name matches the typed text, best first: the whole name, its
 * first word, the start of its first word, the start of a later word, inside
 * a word, or neither (a loose fuzzy match).
 */
export function nameMatchLevel(name: string, text: string) {
  const lowered = straightApostrophes(name.toLowerCase());
  const query = straightApostrophes(text.trim().toLowerCase());
  if (!query) return 5;
  if (lowered === query) return 0;
  const isWordCharacter = (char: string | undefined) =>
    char !== undefined && /[\p{L}\p{M}\p{N}]/u.test(char);
  if (lowered.startsWith(query))
    return isWordCharacter(lowered[query.length]) ? 2 : 1;
  let at = lowered.indexOf(query);
  if (at === -1) return 5;
  while (at !== -1) {
    if (!isWordCharacter(lowered[at - 1])) return 3;
    at = lowered.indexOf(query, at + 1);
  }
  return 4;
}

type NameMatchKind = 'direct-message' | 'channel' | 'item' | 'group-chat';

function nameMatchKind(entity: EntityData): NameMatchKind {
  if (entity.type !== 'channel') return 'item';
  if (entity.channelType === 'direct_message') return 'direct-message';
  if (entity.channelType === 'private' && isNamedForPeople(entity.name))
    return 'group-chat';
  return 'channel';
}

const NAME_MATCH_KIND_ORDER: Record<NameMatchKind, number> = {
  'direct-message': 0,
  channel: 0,
  item: 1,
  'group-chat': 2,
};

/**
 * Name matches in the order Search ranks its best matches: one-to-one DMs
 * whose person matches the text, then by how well the name matches (see
 * {@link nameMatchLevel}), channels before documents and tasks before group
 * chats, smaller group chats first. Ties keep the given order.
 */
export function orderByNameMatch<T>(
  matches: readonly T[],
  entityOf: (match: T) => EntityData,
  text: string
): T[] {
  return matches
    .map((match, index) => {
      const entity = entityOf(match);
      const kind = nameMatchKind(entity);
      const level = nameMatchLevel(entity.name, text);
      return {
        match,
        index,
        kind,
        level,
        leads: kind === 'direct-message' && level <= 3,
        members: kind === 'group-chat' ? entity.name.split(', ').length : 0,
      };
    })
    .sort(
      (a, b) =>
        Number(b.leads) - Number(a.leads) ||
        a.level - b.level ||
        NAME_MATCH_KIND_ORDER[a.kind] - NAME_MATCH_KIND_ORDER[b.kind] ||
        a.members - b.members ||
        a.index - b.index
    )
    .map(({ match }) => match);
}

/** Ranks the local pool for a search; a word holding `@` also finds a
 * channel by the address of a member other than `viewerId`, and any word
 * finds one through an outside member on rows that list them. With
 * `unbrokenTermsOnly`, a typed word matches a name only whole or run on
 * across words from a word's start, as the Search page asks. */
export const createSoupFreshSearch = (
  viewerId?: string,
  { unbrokenTermsOnly = false }: { unbrokenTermsOnly?: boolean } = {}
) =>
  createFreshSearch<SoupSearchPoolEntry>({
    config: {
      useViewedAt: true,
      channelBoost: 3,
      dmBoost: 1.5,
      fuzzyWeight: 0.7,
      timeWeight: 0.3,
      minFuzzyThreshold: 0.1,
      commaSeparatedChannelMatch: true,
      unbrokenTermsOnly,
    },
    getName: (item) => item.data.name,
    isChannelItem: (item) => item.data.type === 'channel',
    isDmItem: (item) => item.bucket === 'dm',
    getTimestamp: (item) => ({
      viewedAt: item.data.viewedAt,
      updatedAt: item.data.updatedAt,
    }),
    getMemberAddresses: (item) =>
      item.data.type === 'channel'
        ? otherMemberAddresses(item.data.participantIds, viewerId)
        : [],
    getOutsideMembers: (item) =>
      item.data.type === 'channel' ? item.data.outsideMembers : undefined,
  });

/** A channel's members as a row knows them: its participants, and the
 * server's list of outside members when its record has one. */
export type ChannelMembers = {
  participantIds?: readonly string[];
  outsideMembers?: readonly OutsideMember[];
};

/** Whether a result may show a member beside its name: a DM, or a group
 * chat called after its people, already shows the person. */
export function showsMatchedMember(entity: EntityData): boolean {
  if (entity.type !== 'channel') return false;
  if (entity.channelType === 'direct_message') return false;
  return !(entity.channelType === 'private' && isNamedForPeople(entity.name));
}

/**
 * The member to show beside a channel result's name. For a word holding `@`,
 * the address it found the channel by, when the name holds none of the typed
 * words. Otherwise the outside member a word found it through, by name or by
 * address, when the name doesn't hold every word; a row without the server's
 * list works them out from its participants, without names. A DM, or a group
 * chat called after its people, already shows the person. Words match as
 * unbroken runs, as Cmd+K and the Search page match them.
 */
export function shownMatchedMember(
  entity: EntityData,
  members: ChannelMembers,
  viewerId: string | undefined,
  query: string
): string | undefined {
  if (!showsMatchedMember(entity)) return undefined;
  if (query.includes('@'))
    return onlyMemberAddressMatch(
      entity.name,
      otherMemberAddresses(members.participantIds, viewerId),
      query
    );
  return outsideMemberMatch(
    entity.name,
    members.outsideMembers ??
      participantOutsideMembers(members.participantIds, viewerId),
    query,
    { unbrokenRuns: true }
  );
}
