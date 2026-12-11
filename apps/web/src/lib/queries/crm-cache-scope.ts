import { partialMatchKey } from '@tanstack/query-core';
import { authKeys } from './auth/keys';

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
 * Whether a proven CRM denial retires this query. It retires every query, as
 * an account change does, but the owner's privacy controls: a member keeps
 * them, and an open sharing draft with them. A key not listed is retired. The
 * account is unchanged, so its identity stays and is read again in place:
 * retiring it would unmount every signed-in route while it reloads.
 */
export function retiredByCrmDenial(key: readonly unknown[]): boolean {
  if (partialMatchKey(key, authKeys.userInfo.queryKey)) return false;
  const [kind, family] = key;
  return !(kind === 'crm' && OWNER_PRIVACY_FAMILIES.includes(String(family)));
}
