/** Wire and persistence schemas for the account manager capability. */
import { ACCOUNT_MANAGER_SCOPES } from '@macro-inc/sdk';
import { z } from 'zod';
import { MacroUserId } from '../../context/user-id.ts';

export const GrantStatusSchema = z.enum([
  'pending',
  'approved',
  'active',
  'declined',
  'revoked',
  'expired',
]);
export type GrantStatus = z.infer<typeof GrantStatusSchema>;

/** An area of a person's account a grant reaches (`mail_read`, `mail_send`, `documents`, `tasks`, `channels`, `calendar`, `databases`). */
export const AccountManagerScopeSchema = z.enum(ACCOUNT_MANAGER_SCOPES);
export type AccountManagerScope = z.infer<typeof AccountManagerScopeSchema>;

/** A non-empty list of scopes, as a request names them. */
export const ScopeListSchema = z.array(AccountManagerScopeSchema).min(1);

export const GrantRoleSchema = z.enum(['managed', 'manager']);
export type GrantRole = z.infer<typeof GrantRoleSchema>;

/** Sanitized view of an account manager grant returned to scripts and the LLM: never includes a token. */
export const ManagedAccountGrantSchema = z.object({
  grantId: z.string().min(1),
  person: MacroUserId,
  manager: MacroUserId,
  status: GrantStatusSchema,
  requestedBy: GrantRoleSchema,
  createdAt: z.string(),
  expiresAt: z.string().nullable(),
  claimedAt: z.string().nullable(),
  lastUsedAt: z.string().nullable(),
  /** What the grant reaches: the scopes asked for while pending, the scopes approved from then on. */
  scopes: z.array(AccountManagerScopeSchema),
  /** True when this teammate holds the claimed token for this grant and can call `managedMacro`. */
  ready: z.boolean(),
  /**
   * True when access you claimed has expired (30 days from approval, or a week
   * unused). Ask the person to renew it in Macro; a stored token works again
   * once they do.
   */
  accessExpired: z.boolean(),
});
export type ManagedAccountGrant = z.infer<typeof ManagedAccountGrantSchema>;

/** One locally stored managed account, with opaque ids only: never its token. */
export const ManagedAccountSummarySchema = z.object({
  person: MacroUserId,
  grantId: z.string().min(1),
  claimedAt: z.string(),
});
export type ManagedAccountSummary = z.infer<typeof ManagedAccountSummarySchema>;

/** Result of revoking a grant and dropping its locally stored token. */
export const RevokedGrantSchema = z.object({
  person: MacroUserId,
  grantId: z.string().min(1),
  status: z.literal('revoked'),
  tokenRemoved: z.boolean(),
});
export type RevokedGrant = z.infer<typeof RevokedGrantSchema>;

/** Persisted record for one claimed managed-account token, readable only by the agent's own process. */
export const StoredTokenSchema = z.object({
  version: z.literal(1),
  grantId: z.string().min(1),
  person: MacroUserId,
  token: z.string().min(1),
  claimedAt: z.string(),
});
export type StoredToken = z.infer<typeof StoredTokenSchema>;

/** Addresses a grant by the person whose account it covers, or by the grant id from a DM card. */
export type GrantTarget =
  | { readonly person: string; readonly grantId?: never }
  | { readonly grantId: string; readonly person?: never };

export const GrantTargetSchema = z.union([
  z.object({ person: MacroUserId }).strict(),
  z.object({ grantId: z.string().trim().min(1) }).strict(),
]);

/** Shape of an HTTP error thrown by `@macro-inc/sdk`'s `MacroApiError`. */
export const SdkApiErrorSchema = z.object({
  status: z.number(),
  message: z.string().optional(),
});

/** Validates and returns a Macro user id (`macro|...`), throwing a plain error when malformed. */
export const checkPerson = (person: string): MacroUserId => {
  const parsed = MacroUserId.safeParse(person);
  if (!parsed.success)
    throw new Error(`person: expected a Macro user id (macro|...)`);
  return parsed.data;
};

/** Validates a list of scopes, throwing a plain error naming the valid ones when it is empty or holds an unknown name. */
export const checkScopes = (
  scopes: readonly string[]
): readonly AccountManagerScope[] => {
  const parsed = ScopeListSchema.safeParse(scopes);
  if (!parsed.success)
    throw new Error(
      `scopes: expected a non-empty list of ${ACCOUNT_MANAGER_SCOPES.join(', ')}`
    );
  return parsed.data;
};

/** Validates a grant target (`{ person }` or `{ grantId }`), throwing a plain error when malformed. */
export const checkTarget = (
  target: GrantTarget
): { readonly person: MacroUserId } | { readonly grantId: string } => {
  const hasPerson = 'person' in target && target.person !== undefined;
  const hasGrantId = 'grantId' in target && target.grantId !== undefined;
  if (hasPerson && hasGrantId)
    throw new Error('give either person or grantId, not both');
  if (hasPerson) return { person: checkPerson(target.person) };
  if (hasGrantId) {
    const trimmed = target.grantId.trim();
    if (trimmed === '') throw new Error('grantId: empty');
    return { grantId: trimmed };
  }
  throw new Error('give either person or grantId');
};
