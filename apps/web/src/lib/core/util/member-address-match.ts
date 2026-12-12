import {
  holdsTokenRun,
  isCharacterSubsequence,
  markTopLevelLabel,
  queryTokens,
} from './string';

const MACRO_USER_PREFIX = 'macro|';
const AGENT_DOMAIN_SUFFIX = '.invalid';

/**
 * A member a viewer would not know a channel by, as the server lists a
 * channel's `outsideMembers` for that viewer: not on their team or their work
 * domain. `domain` is the address's work domain, null for a free-mail one.
 */
export type OutsideMember = {
  name: string | null;
  email: string;
  domain: string | null;
};

const QUOTES = /^["“”„]+|["“”„]+$/g;

/**
 * The addresses of a channel's members other than the viewer, from its
 * participant ids, as the server's channel name search reads them: Macro
 * users only, lowercased, and none for a channel the viewer isn't in.
 */
export function otherMemberAddresses(
  // A thin record's participants can lack an id.
  participantIds: readonly (string | null)[] | undefined,
  viewerId: string | undefined
): string[] {
  if (!participantIds?.length || !viewerId) return [];
  const viewer = viewerId.toLowerCase();
  const members = participantIds.flatMap((id) =>
    id == null ? [] : [id.toLowerCase()]
  );
  if (!members.includes(viewer)) return [];
  return members.flatMap((id) => {
    if (id === viewer || !id.startsWith(MACRO_USER_PREFIX)) return [];
    return [id.slice(MACRO_USER_PREFIX.length)];
  });
}

function queryWords(query: string): string[] {
  return query
    .toLowerCase()
    .split(/[\s,]+/)
    .map((word) => word.replace(QUOTES, ''))
    .filter(Boolean);
}

/**
 * The member address through which `query` finds a channel named `name`, as
 * the server's channel name search matches one: every word of the query is
 * in the name or, holding `@`, in one of the other members' `addresses`, and
 * at least one is found only in an address. `undefined` when the query finds
 * the channel by its name alone, or not at all. A quoted address matches in
 * part here, as local rows match names loosely; the server's results hold
 * only the whole address.
 */
export function memberAddressMatch(
  name: string,
  addresses: readonly string[],
  query: string
): string | undefined {
  if (addresses.length === 0 || !query.includes('@')) return undefined;
  const words = queryWords(query);
  const lowerName = name.toLowerCase();
  let matched: string | undefined;
  for (const word of words) {
    if (lowerName.includes(word)) continue;
    if (!word.includes('@')) return undefined;
    const address = addresses.find((candidate) => candidate.includes(word));
    if (!address) return undefined;
    matched ??= address;
  }
  return matched;
}

/**
 * The member address through which `query` finds a channel named `name` when
 * its name holds none of the typed words, so the row would otherwise look
 * unrelated to the search.
 */
export function onlyMemberAddressMatch(
  name: string,
  addresses: readonly string[],
  query: string
): string | undefined {
  const lowerName = name.toLowerCase();
  if (queryWords(query).some((word) => lowerName.includes(word)))
    return undefined;
  return memberAddressMatch(name, addresses, query);
}

/**
 * Whether a word a minus leaves out, holding `@`, is in the address of one of
 * the channel's other members, as the server's channel name search leaves
 * such a channel out.
 */
export function leavesOutMemberAddress(
  participantIds: readonly (string | null)[] | undefined,
  viewerId: string | undefined,
  leftOutWords: readonly string[]
): boolean {
  const addressWords = leftOutWords
    .filter((word) => word.includes('@'))
    .map((word) => word.toLowerCase());
  if (addressWords.length === 0) return false;
  const addresses = otherMemberAddresses(participantIds, viewerId);
  return addressWords.some((word) =>
    addresses.some((address) => address.includes(word))
  );
}

/**
 * Whether what is typed after an `@` reads as part of an address, such as
 * `example.com` or `ana@example`: a dot or a second `@`. A person shown by an
 * address or a dotted name (`john.doe@example.com`, `J.R.`) is mentioned by
 * picking them before typing the dot.
 */
export function typesAnAddress(term: string): boolean {
  return term.includes('.') || term.includes('@');
}

const holdsWord = (text: string, word: string, unbrokenRuns: boolean) =>
  unbrokenRuns ? holdsTokenRun(text, word) : isCharacterSubsequence(word, text);

/**
 * What to show for the outside member through which `query` finds a channel
 * named `name`, as the cache's search and the server's channel name search
 * match one: every word is in the name or in some member's name, address
 * local part or work domain, and at least one is in a member's alone. The
 * member is shown by name when that word is in their name, otherwise by
 * address. `undefined` when the name holds every word, or the query doesn't
 * find the channel. Words match as the list matches them: as unbroken runs,
 * or with their letters in order.
 */
export function outsideMemberMatch(
  name: string,
  members: readonly OutsideMember[],
  query: string,
  { unbrokenRuns }: { unbrokenRuns: boolean }
): string | undefined {
  if (members.length === 0) return undefined;
  const lowerName = name.toLowerCase();
  let shown: string | undefined;
  for (const word of queryTokens(query)) {
    if (holdsWord(lowerName, word, unbrokenRuns)) continue;
    let found: string | undefined;
    for (const member of members) {
      const memberName = member.name?.toLowerCase();
      if (memberName && holdsWord(memberName, word, unbrokenRuns)) {
        found = member.name ?? undefined;
        break;
      }
      const email = member.email.toLowerCase();
      const at = email.indexOf('@');
      const localPart = at < 0 ? email : email.slice(0, at);
      if (
        holdsWord(localPart, word, unbrokenRuns) ||
        (member.domain != null &&
          holdsWord(
            markTopLevelLabel(member.domain.toLowerCase()),
            word,
            unbrokenRuns
          ))
      ) {
        found = member.email;
        break;
      }
    }
    if (found === undefined) return undefined;
    shown ??= found;
  }
  return shown;
}

/**
 * Outside members worked out from a channel's participant ids, for a row
 * whose record predates the server's list: Macro users other than the viewer
 * and off the viewer's domain, agents left out, without names. Teammates and
 * free-mail domains aren't known here, so this only shows which member a
 * found row matched; it never finds a row.
 */
export function participantOutsideMembers(
  participantIds: readonly (string | null)[] | undefined,
  viewerId: string | undefined
): OutsideMember[] {
  const viewerDomain = viewerId?.slice(viewerId.lastIndexOf('@') + 1);
  return otherMemberAddresses(participantIds, viewerId).flatMap((email) => {
    const domain = email.slice(email.lastIndexOf('@') + 1);
    if (domain.endsWith(AGENT_DOMAIN_SUFFIX)) return [];
    if (viewerDomain && domain === viewerDomain.toLowerCase()) return [];
    return [{ name: null, email, domain }];
  });
}
