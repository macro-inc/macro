import { textMatches } from '@core/component/find-highlights';

/** A message find matched: a thread's root, or one of its replies. */
export type ChannelFindHit = {
  messageId: string;
  /** The thread's root, for a reply. */
  threadId?: string;
  /**
   * Set on a loaded match the channel search cannot find, such as one that
   * matched only by an attachment's name: it is counted as found in the
   * loaded messages only.
   */
  loadedOnly?: true;
};

/** A loaded message find can match, with the text its row shows. */
export type ChannelFindCandidate = ChannelFindHit & {
  senderId: string;
  /** The sender's name as the row's header shows it. */
  senderName: string;
  /** Its body as the reader sees it, mentions as their names. */
  text: string;
  /** The people and items it mentions, by id. */
  mentionIds: readonly string[];
  /** The items attached to it, by id. */
  attachmentIds: readonly string[];
  /**
   * Everything its row last rendered (dates, times, labels and the rest),
   * when the row has mounted and not changed since.
   */
  rendered?: string;
};

/** What find looks for in a channel's loaded messages. */
export type ChannelFindCriteria = {
  /** Matches the text; undefined to match every message of the senders. */
  pattern: RegExp | undefined;
  /** The senders `from:` keeps, lowercased; empty for everyone. */
  senderIds: readonly string[];
  /**
   * The channel's members whose names match, lowercased: they match the
   * messages they sent and those that mention them.
   */
  people?: readonly string[];
  /** Items whose names match: they match the messages mentioning or attaching them. */
  entityIds?: readonly string[];
  /** Whether the channel search can list the messages mentioning someone. */
  mentionsSearchable?: boolean;
};

const threadOf = (hit: ChannelFindHit) => hit.threadId ?? hit.messageId;

/**
 * The order find steps through a channel's matches, the channel search's
 * `sort: thread`: the newest thread first, and within a thread its newest
 * message first, so a thread's replies come before its root. Message ids are
 * time-ordered (UUIDv7).
 */
export function compareChannelFindHits(
  a: ChannelFindHit,
  b: ChannelFindHit
): number {
  const threadA = threadOf(a);
  const threadB = threadOf(b);
  if (threadA !== threadB) return threadA < threadB ? 1 : -1;
  if (a.messageId === b.messageId) return 0;
  return a.messageId < b.messageId ? 1 : -1;
}

/** A hit as the search names it: a root carries no thread of its own. */
export function channelFindHit(
  messageId: string,
  threadId: string | undefined
): ChannelFindHit {
  return threadId && threadId !== messageId
    ? { messageId, threadId }
    : { messageId };
}

const lowered = (ids: readonly string[]) => ids.map((id) => id.toLowerCase());

/**
 * How `candidate` matches `criteria`: not at all, by something the channel
 * search can find too, or only by what the loaded message shows.
 */
function matchOf(
  candidate: ChannelFindCandidate,
  criteria: ChannelFindCriteria,
  people: readonly string[],
  entityIds: readonly string[]
): 'none' | 'searchable' | 'loaded' {
  const { pattern, senderIds } = criteria;
  const sender = candidate.senderId.toLowerCase();
  if (senderIds.length > 0 && !senderIds.includes(sender)) return 'none';
  // `from:` alone keeps every message of its senders.
  if (!pattern) return senderIds.length > 0 ? 'searchable' : 'none';
  if (textMatches(candidate.text, pattern)) return 'searchable';
  const mentioned = lowered(candidate.mentionIds);
  const mentions = [...people, ...entityIds].some((id) =>
    mentioned.includes(id)
  );
  if (mentions && criteria.mentionsSearchable) return 'searchable';
  // A sender the search can name is a member whose name matches.
  if (textMatches(candidate.senderName, pattern))
    return people.includes(sender) ? 'searchable' : 'loaded';
  if (mentions) return 'loaded';
  const attached = lowered(candidate.attachmentIds);
  if (entityIds.some((id) => attached.includes(id))) return 'loaded';
  // Whatever else the row shows, the search can't find.
  if (candidate.rendered && textMatches(candidate.rendered, pattern))
    return 'loaded';
  return 'none';
}

/** The loaded messages `criteria` matches, in find order. */
export function matchLoadedChannelMessages(
  candidates: Iterable<ChannelFindCandidate>,
  criteria: ChannelFindCriteria
): ChannelFindHit[] {
  if (!criteria.pattern && criteria.senderIds.length === 0) return [];
  const people = lowered(criteria.people ?? []);
  const entityIds = lowered(criteria.entityIds ?? []);
  const hits: ChannelFindHit[] = [];
  const seen = new Set<string>();
  for (const candidate of candidates) {
    if (seen.has(candidate.messageId)) continue;
    const found = matchOf(candidate, criteria, people, entityIds);
    if (found === 'none') continue;
    seen.add(candidate.messageId);
    const hit = channelFindHit(candidate.messageId, candidate.threadId);
    hits.push(found === 'loaded' ? { ...hit, loadedOnly: true } : hit);
  }
  return hits.sort(compareChannelFindHits);
}

/** What one channel search has answered for the current text so far. */
export type ChannelFindServerHits = {
  /** Its hits on the pages read so far, in find order. */
  hits: readonly ChannelFindHit[];
  /** How many hits it has in all. */
  total: number;
  /** Every page is read. */
  complete: boolean;
  /**
   * Whether `total` is every hit: the index counts exactly only so far
   * (10,000 hits), and past it says "at least".
   */
  exact?: boolean;
};

export type ChannelFindMatches = {
  hits: ChannelFindHit[];
  /** How many matches there are in all, at least `hits.length`. */
  count: number;
  /** How many of them only the loaded messages show. */
  loadedOnly: number;
};

/**
 * The loaded messages' matches and the searches', as one list in find order
 * with each message once, up to the newest last hit of a search with pages
 * still to read: a later page lists what lies past it in its place, and
 * listing it now would let a step skip the matches before it.
 *
 * The count is every hit listed, plus what each search has still to list,
 * plus the loaded matches no search lists: those a search can't find (counted
 * in `loadedOnly`) and those it hasn't indexed yet. Before any search
 * answers, the loaded matches alone.
 */
export function mergeChannelFindHits(
  local: readonly ChannelFindHit[],
  servers: readonly ChannelFindServerHits[],
  /** Matches already listed, which stay listed past the frontier. */
  wasListed: (messageId: string) => boolean = () => false
): ChannelFindMatches {
  const loadedOnly = local.filter((hit) => hit.loadedOnly).length;
  if (servers.length === 0)
    return { hits: [...local], count: local.length, loadedOnly };
  const byId = new Map<string, ChannelFindHit>();
  let unlisted = 0;
  let frontier: ChannelFindHit | undefined;
  for (const server of servers) {
    for (const hit of server.hits) byId.set(hit.messageId, hit);
    unlisted += Math.max(0, server.total - server.hits.length);
    const last = server.hits.at(-1);
    if (server.complete || !last) continue;
    if (!frontier || compareChannelFindHits(last, frontier) < 0)
      frontier = last;
  }
  const listedBySearches = byId.size;
  let extra = 0;
  let extraLoadedOnly = 0;
  for (const hit of local) {
    if (byId.has(hit.messageId)) continue;
    const pastFrontier =
      !!frontier && compareChannelFindHits(hit, frontier) > 0;
    // A searchable match past what is read comes on a later page.
    if (pastFrontier && !hit.loadedOnly && !wasListed(hit.messageId)) continue;
    extra += 1;
    if (hit.loadedOnly) extraLoadedOnly += 1;
    byId.set(hit.messageId, hit);
  }
  const hits = [...byId.values()]
    .filter(
      (hit) =>
        !frontier ||
        compareChannelFindHits(hit, frontier) <= 0 ||
        wasListed(hit.messageId)
    )
    .sort(compareChannelFindHits);
  return {
    hits,
    count: Math.max(hits.length, listedBySearches + unlisted + extra),
    loadedOnly: extraLoadedOnly,
  };
}
