/** How many same-domain teammates get pre-added to the invite list. */
export const PREFILL_CAP = 6;

export const isPlausibleEmail = (value: string) =>
  /^\S+@\S+\.\S+$/.test(value.trim());

/** The part after `@`, lowercased — `undefined` when it isn't an address. */
export function emailDomain(address: string | undefined): string | undefined {
  const at = address?.lastIndexOf('@') ?? -1;
  if (!address || at < 1 || at === address.length - 1) return undefined;
  return address.slice(at + 1).toLowerCase();
}

/** "macro.com" → "Macro": the domain root, capitalized. Whether a domain
 * deserves a team suggestion at all is judged server-side
 * (`suggestedTeamDomain`) — no domain list lives here. */
export function deriveTeamName(domain: string): string {
  const root = domain.split('.')[0] ?? domain;
  return root.charAt(0).toUpperCase() + root.slice(1);
}

/**
 * Same-domain teammates worth pre-adding to the invite list: the user's
 * contacts on `domain`, minus themselves, deduped and capped.
 *
 * Empty when the domain isn't team-worthy — the server decides that via
 * `suggestedTeamDomain`.
 */
export function prefillableTeammates(args: {
  contacts: readonly string[];
  domain: string | undefined;
  ownEmail: string | undefined;
}): string[] {
  const { contacts, domain, ownEmail } = args;
  if (!domain) return [];
  const teammates: string[] = [];
  const seen = new Set<string>();
  const target = domain.trim().toLowerCase();
  const self = ownEmail?.trim().toLowerCase();
  for (const address of contacts) {
    const key = address.trim().toLowerCase();
    if (key === self || seen.has(key) || emailDomain(key) !== target) continue;
    seen.add(key);
    teammates.push(address);
    if (teammates.length === PREFILL_CAP) break;
  }
  return teammates;
}

/**
 * Drops row `index`, keeping at least one (empty) row so the form never loses
 * its input.
 */
export function removeInviteSlot(slots: string[], index: number): string[] {
  const next = slots.filter((_, i) => i !== index);
  return next.length > 0 ? next : [''];
}

/** Deduped, plausible addresses that aren't the user's own. */
export function validInviteEmails(
  slots: string[],
  ownEmail: string | undefined
): string[] {
  return [...new Set(slots.map((value) => value.trim()))].filter(
    (value) => isPlausibleEmail(value) && value !== ownEmail
  );
}

/**
 * How the first step greets the viewer: welcomed to a team someone else owns
 * that they joined, asked to create their workspace, or, when their teams
 * could not be read, welcomed to Macro without promising either.
 */
export type Welcome =
  | { t: 'team'; name: string }
  | { t: 'workspace' }
  | { t: 'unknown' };

/**
 * The team someone else owns that the viewer already belongs to (an invite,
 * an invite link or a domain join): onboarding welcomes them to it instead of
 * asking them to create a workspace. A team the viewer created is their own.
 */
export function joinedTeamName(
  teams: readonly { name: string; ownerId: string }[],
  viewerId: string
): string | undefined {
  return teams.find((team) => team.ownerId !== viewerId)?.name;
}
