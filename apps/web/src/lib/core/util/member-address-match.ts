const MACRO_USER_PREFIX = 'macro|';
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
