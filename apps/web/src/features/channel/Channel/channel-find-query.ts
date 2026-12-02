import {
  type SearchOperatorScope,
  searchOperatorIndexes,
  searchQueryParts,
} from '@app/features/next-soup/core/search-operators';

/**
 * Find in a channel searches its messages, and of the Search view's operators
 * applies `from:`: its people are the messages' senders.
 */
export const CHANNEL_FIND_SCOPE: SearchOperatorScope = {
  kinds: ['channel'],
  operators: ['from'],
};

/**
 * What find in a channel asks the channel's search for: the words to match
 * and the senders to keep, or nothing, when no message can match or there is
 * nothing to look for.
 */
export type ChannelFindQuery =
  | { kind: 'search'; words: string; senderIds: string[] }
  | { kind: 'nothing' };

const NOTHING: ChannelFindQuery = { kind: 'nothing' };

/**
 * Reads the find bar's text as the Search view reads it with `type:channel`:
 * `from:` names senders, `me` being `viewerId`, and the words beside it are
 * matched. An operator that leaves channel messages out (`status:`, `tag:`,
 * `type:doc`) or that one channel can't apply (`in:#`, another channel)
 * leaves nothing to match, as the Search view matches nothing once its
 * operators leave no kind to search. Mail's operators stay words.
 */
export function readChannelFindQuery(
  text: string,
  viewerId: string | undefined
): ChannelFindQuery {
  const { read } = searchQueryParts(text, [], CHANNEL_FIND_SCOPE);
  if (!searchOperatorIndexes(read).includes('channels')) return NOTHING;
  // Each `from:` keeps the messages one of its people sent; two of them keep
  // only the senders both name.
  let senders: string[] | undefined;
  for (const group of read.groups) {
    if (group.name === 'type') continue;
    if (group.name !== 'from') return NOTHING;
    const named = group.values.flatMap((value) => {
      if (value.kind !== 'person') return [];
      if (value.person.me) return viewerId ? [viewerId] : [];
      // A name names no one here yet: find in a channel reads people by
      // address or `me`.
      return 'userId' in value.person ? [value.person.userId] : [];
    });
    senders = senders ? senders.filter((id) => named.includes(id)) : named;
    if (senders.length === 0) return NOTHING;
  }
  const words = read.terms.join(' ');
  if (!words && !senders) return NOTHING;
  return { kind: 'search', words, senderIds: [...new Set(senders ?? [])] };
}
