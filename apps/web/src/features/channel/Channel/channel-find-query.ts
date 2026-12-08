import type { SearchOperatorPerson } from '@app/features/next-soup/core/search-operator-completions';
import {
  namesTooManyPeople,
  personNamesOf,
  type SearchOperatorScope,
  searchQueryParts,
  splitOperatorTerms,
  withOrsBetween,
} from '@app/features/next-soup/core/search-operators';
import { startsWordsOf } from '@core/util/name-match-score';

export async function loadNextChannelFindPage(query: {
  readonly data: { pageCount: number } | undefined;
  readonly hasNextPage: boolean;
  fetchNextPage: (options: { cancelRefetch: false }) => Promise<unknown>;
}) {
  const pageCount = query.data?.pageCount ?? 0;
  await query.fetchNextPage({ cancelRefetch: false });
  // A background refresh can satisfy the first call without loading a page.
  if (query.hasNextPage && (query.data?.pageCount ?? 0) === pageCount) {
    await query.fetchNextPage({ cancelRefetch: false });
  }
}

/**
 * Find in a channel searches its messages, and of the Search view's operators
 * applies `from:`: its people are the messages' senders. Every other operator
 * is a word there.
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
  /** A sender named by name is still being looked up. */
  | { kind: 'waiting' }
  | { kind: 'nothing' };

/** Who a name typed after `from:` names here. */
export type ChannelFindPeople = {
  /**
   * The user ids of the people a name names in the viewer's directory, as
   * the Search view resolves it, or undefined while its answer is coming.
   */
  named: (name: string) => readonly string[] | undefined;
  /** The channel's members, empty while they load. */
  members: () => readonly { id: string; name: string }[];
};

const NOTHING: ChannelFindQuery = { kind: 'nothing' };
const WAITING: ChannelFindQuery = { kind: 'waiting' };

/** How many members `from:` offers at once. */
const MAX_MEMBERS_OFFERED = 8;

/**
 * The members `from:` offers for what is typed after it: those whose name has
 * a word starting with each typed word, or whose address starts with it, in
 * the members' order; every member before anything is typed. An address being
 * typed offers only the addresses it starts, as the Search view does. The viewer is
 * left out while `me` offers them (the typed text starts `me`), and offered
 * by name or address otherwise, as the Search view's people are.
 */
export function channelMembersTyped(
  members: readonly { id: string; email: string; name: string }[],
  typed: string,
  viewerId?: string
): SearchOperatorPerson[] {
  const text = typed.trim().toLowerCase();
  const others = 'me'.startsWith(text)
    ? members.filter(
        (member) => member.id.toLowerCase() !== viewerId?.toLowerCase()
      )
    : members;
  const offered = text
    ? others.filter(
        (member) =>
          member.email.toLowerCase().startsWith(text) ||
          // An address being typed matches addresses only.
          (!text.includes('@') && startsWordsOf(member.name, text))
      )
    : others;
  return offered.slice(0, MAX_MEMBERS_OFFERED).map((member) => ({
    id: member.id,
    email: member.email,
    ...(member.name ? { name: member.name } : {}),
  }));
}

/** The names typed after `from:` in the find bar's text, for its lookup. */
export function channelFindPersonNames(text: string): string[] {
  return personNamesOf(searchQueryParts(text, [], CHANNEL_FIND_SCOPE).read);
}

/**
 * Everyone `name` names here, or undefined while the Search view's answer is
 * coming: the people that answer names, and the members a word of whose
 * name starts with each typed word, as the suggestions offer them, since the
 * answer stops at its first people. The channel search keeps only the
 * messages sent in this channel, by members or by people who have left.
 */
function peopleNamed(
  name: string,
  people: ChannelFindPeople | undefined
): string[] | undefined {
  if (!people) return [];
  const named = people.named(name);
  if (named === undefined) return undefined;
  const members = people
    .members()
    .filter((member) => startsWordsOf(member.name, name))
    .map((member) => member.id);
  return [...named, ...members];
}

/**
 * Reads the find bar's text as the Search view reads it with `type:channel`:
 * `from:` names senders, `me` being `viewerId` and a name the people it names
 * (`people`), and the words beside it are matched. Operators
 * one channel can't apply (`status:`, `tag:`, `type:doc`, `in:#`) and Mail's
 * stay words, as the field draws them.
 */
export function readChannelFindQuery(
  text: string,
  viewerId: string | undefined,
  people?: ChannelFindPeople
): ChannelFindQuery {
  const { read } = searchQueryParts(text, [], CHANNEL_FIND_SCOPE);
  // Past the names the Search view resolves, it finds nothing; so does find.
  if (namesTooManyPeople(read)) return NOTHING;
  // Each `from:` keeps the messages one of its people sent; two of them keep
  // only the senders both name.
  let senders: string[] | undefined;
  for (const group of read.groups) {
    if (group.name !== 'from') continue;
    // Ids compare ignoring case, as the search reads them.
    const named: string[] = [];
    for (const value of group.values) {
      if (value.kind !== 'person') continue;
      const { person } = value;
      if (person.me) {
        if (viewerId) named.push(viewerId.toLowerCase());
      } else if ('userId' in person) named.push(person.userId.toLowerCase());
      else {
        const ids = peopleNamed(person.name, people);
        if (ids === undefined) return WAITING;
        named.push(...ids.map((id) => id.toLowerCase()));
      }
    }
    senders = senders ? senders.filter((id) => named.includes(id)) : named;
    if (senders.length === 0) return NOTHING;
  }
  // Two words or more are found as one phrase, `OR` and all (`more or less`).
  const words = withOrsBetween(splitOperatorTerms(text), read.terms).join(' ');
  if (!words && !senders) return NOTHING;
  return { kind: 'search', words, senderIds: [...new Set(senders ?? [])] };
}
