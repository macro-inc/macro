const MACRO_USER_PREFIX = 'macro|';
const QUOTES = /^["“”„]+|["“”„]+$/g;

/**
 * The addresses of a channel's members other than the viewer, from its
 * participant ids, as the server's channel name search reads them: Macro
 * users only, lowercased, and none for a channel the viewer isn't in.
 */
export function otherMemberAddresses(
  participantIds: readonly string[] | undefined,
  viewerId: string | undefined
): string[] {
  if (!participantIds?.length || !viewerId) return [];
  const viewer = viewerId.toLowerCase();
  const members = participantIds.map((id) => id.toLowerCase());
  if (!members.includes(viewer)) return [];
  return members.flatMap((id) => {
    if (id === viewer || !id.startsWith(MACRO_USER_PREFIX)) return [];
    return [id.slice(MACRO_USER_PREFIX.length)];
  });
}

/**
 * The member address through which `query` finds a channel named `name`, as
 * the server's channel name search matches one: every word of the query is
 * in the name or, holding `@`, in one of the other members' `addresses`, and
 * at least one is found only in an address. `undefined` when the query finds
 * the channel by its name alone, or not at all.
 */
export function memberAddressMatch(
  name: string,
  addresses: readonly string[],
  query: string
): string | undefined {
  if (addresses.length === 0 || !query.includes('@')) return undefined;
  const words = query
    .toLowerCase()
    .split(/[\s,]+/)
    .map((word) => word.replace(QUOTES, ''))
    .filter(Boolean);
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
 * Whether what is typed after an `@` can only be part of an address, such as
 * `example.com` or `ana@example`: a dot or a second `@`, which no one's name
 * holds.
 */
export function typesAnAddress(term: string): boolean {
  return term.includes('.') || term.includes('@');
}
