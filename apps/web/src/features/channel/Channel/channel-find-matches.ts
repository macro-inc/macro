import { textMatches } from '@core/component/find-highlights';

/** A message find matched: a thread's root, or one of its replies. */
export type ChannelFindHit = {
  messageId: string;
  /** The thread's root, for a reply. */
  threadId?: string;
};

/** A loaded message find can match. */
export type ChannelFindCandidate = ChannelFindHit & {
  senderId: string;
  /** Its text as the reader sees it. */
  text: string;
};

/** What find looks for in a channel's loaded messages. */
export type ChannelFindCriteria = {
  /** Matches the text; undefined to match every message of the senders. */
  pattern: RegExp | undefined;
  /** The senders to keep, lowercased; empty for everyone. */
  senderIds: readonly string[];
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

/** The loaded messages `criteria` matches, in find order. */
export function matchLoadedChannelMessages(
  candidates: Iterable<ChannelFindCandidate>,
  criteria: ChannelFindCriteria
): ChannelFindHit[] {
  const { pattern, senderIds } = criteria;
  if (!pattern && senderIds.length === 0) return [];
  const hits: ChannelFindHit[] = [];
  const seen = new Set<string>();
  for (const candidate of candidates) {
    if (seen.has(candidate.messageId)) continue;
    if (
      senderIds.length > 0 &&
      !senderIds.includes(candidate.senderId.toLowerCase())
    )
      continue;
    if (pattern && !textMatches(candidate.text, pattern)) continue;
    seen.add(candidate.messageId);
    hits.push(channelFindHit(candidate.messageId, candidate.threadId));
  }
  return hits.sort(compareChannelFindHits);
}

/** What the channel search has answered for the current text so far. */
export type ChannelFindServerHits = {
  /** Its hits on the pages read so far, in find order. */
  hits: readonly ChannelFindHit[];
  /** How many hits it has in all. */
  total: number;
  /** Every page is read. */
  complete: boolean;
};

export type ChannelFindMatches = {
  hits: ChannelFindHit[];
  /** How many matches there are in all, at least `hits.length`. */
  count: number;
};

/**
 * The loaded messages' matches and the search's, as one list in find order
 * with each message once, up to the last hit the search has listed so far.
 * The count is the search's total plus the loaded matches it doesn't list
 * where it has read (messages it hasn't indexed yet); before it answers, the
 * loaded matches alone.
 */
export function mergeChannelFindHits(
  local: readonly ChannelFindHit[],
  server: ChannelFindServerHits | undefined
): ChannelFindMatches {
  if (!server) return { hits: [...local], count: local.length };
  const byId = new Map<string, ChannelFindHit>();
  for (const hit of server.hits) byId.set(hit.messageId, hit);
  const last = server.hits.at(-1);
  let unlisted = 0;
  for (const hit of local) {
    if (byId.has(hit.messageId)) continue;
    // Past the search's last read hit, a later page lists it in its place;
    // listing it now would let a step skip the matches before it.
    if (!server.complete && last && compareChannelFindHits(hit, last) > 0)
      continue;
    byId.set(hit.messageId, hit);
    unlisted += 1;
  }
  const hits = [...byId.values()].sort(compareChannelFindHits);
  return {
    hits,
    count: Math.max(hits.length, server.total + unlisted),
  };
}
