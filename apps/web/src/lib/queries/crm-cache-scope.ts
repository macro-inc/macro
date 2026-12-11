import { partialMatchKey } from '@tanstack/query-core';
import { authKeys } from './auth/keys';
import { teamKeys } from './team/keys';

// The owner's own privacy controls, which the server authorizes without CRM
// viewing access.
const OWNER_PRIVACY_FAMILIES = [
  'emailPrivacy',
  'emailConsent',
  'excludedEmailThreads',
  'emailPolicy',
  'emailPolicyHistory',
  'emailPolicyRevision',
  'emailPolicyPreview',
];

/**
 * Whether a change of team, or leaving one, retires this query. It retires
 * every query, as an account change does, but the owner's privacy controls: a
 * member keeps them, and an open sharing draft with them. A key not listed is
 * retired. The account is unchanged, so its identity stays and is read again
 * in place: retiring it would unmount every signed-in route while it reloads.
 */
export function retiredByCrmTeamChange(key: readonly unknown[]): boolean {
  if (partialMatchKey(key, authKeys.userInfo.queryKey)) return false;
  const [kind, family] = key;
  return !(kind === 'crm' && OWNER_PRIVACY_FAMILIES.includes(String(family)));
}

/**
 * Whether a CRM denial or a record's visibility change within the same team
 * retires this query: as a team change, but the team stays too. It is
 * membership, not record content, and is read again in place; retiring it
 * would swap every view gated on the team for its fallback while it reloads.
 */
export function retiredByCrmDenial(key: readonly unknown[]): boolean {
  return !partialMatchKey(key, teamKeys._def) && retiredByCrmTeamChange(key);
}

const TEAM_ID_FAMILIES = ['detail', 'invites', 'inviteLink'];

/** As `retiredByCrmDenial`, but another team's details and invites go. */
export function retiredByCrmDenialIn(teamId: string) {
  return (key: readonly unknown[]) =>
    retiredByCrmDenial(key) ||
    (partialMatchKey(key, teamKeys._def) &&
      TEAM_ID_FAMILIES.includes(String(key[1])) &&
      key[2] !== teamId);
}
