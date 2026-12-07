/**
 * The vault API's JSON, in one place: what its answers look like, and the
 * selectors and secret payloads a request carries, as frozen in the agent
 * vault contract (rev 4). Agents use two kinds, `login` and `api`, and only
 * their fixed fields; every other kind shows in search but can't be copied
 * or written.
 */

import type { VaultItemKind, VaultRefusalCode } from '@macro-inc/sdk';
import { z } from 'zod';
import type {
  CredentialScheme as CredentialSchemeType,
  CredentialUse as CredentialUseType,
  SecretFieldName,
} from '../../contracts.ts';

/** Every item kind the vault has: exactly the SDK's, which the type checks both ways. */
export const ItemKind = z.enum({
  login: 'login',
  api: 'api',
  card: 'card',
  note: 'note',
  identity: 'identity',
  verification_code: 'verification_code',
} as const satisfies { readonly [Kind in VaultItemKind]: Kind });
export type ItemKind = z.infer<typeof ItemKind>;

/** The fields an agent may copy or write, per kind. */
export const kindFields = {
  login: ['username', 'password'],
  api: ['key', 'secret'],
} as const;
export type AgentKind = keyof typeof kindFields;
export type FieldOf<Kind extends AgentKind> = (typeof kindFields)[Kind][number];
export type SecretField = FieldOf<AgentKind>;

/** The field each agent kind can't be created without. */
export const requiredField = { login: 'password', api: 'secret' } as const;

/**
 * Every field an agent may copy or write, as one schema: exactly the
 * contract's `SecretFieldName`, and exactly the fields of `kindFields`,
 * which the types check both ways.
 */
export const SecretFieldSchema = z.enum({
  username: 'username',
  password: 'password',
  key: 'key',
  secret: 'secret',
} as const satisfies { readonly [Field in SecretFieldName]: Field } & {
  readonly [Field in SecretField]: Field;
});

export const isAgentKind = (kind: ItemKind): kind is AgentKind =>
  kind in kindFields;

export const SecretSelector = z.discriminatedUnion('kind', [
  z.strictObject({
    kind: z.literal('login'),
    field: z.enum(kindFields.login),
  }),
  z.strictObject({ kind: z.literal('api'), field: z.enum(kindFields.api) }),
]);
export type SecretSelector = z.infer<typeof SecretSelector>;

/** The fields an item of `kind` can be copied from: none for a kind agents can't use. */
export const fieldsOf = (kind: ItemKind): readonly SecretField[] =>
  isAgentKind(kind) ? kindFields[kind] : [];

/** The selector for one field of an item of `kind`, or undefined if that kind has no such field. */
export const selectorFor = (
  kind: ItemKind,
  field: SecretField
): SecretSelector | undefined => {
  const parsed = SecretSelector.safeParse({ kind, field });
  return parsed.success ? parsed.data : undefined;
};

export const ItemSecret = z.discriminatedUnion('kind', [
  z.strictObject({
    kind: z.literal('login'),
    username: z.string().optional(),
    password: z.string(),
  }),
  z.strictObject({
    kind: z.literal('api'),
    key: z.string().optional(),
    secret: z.string(),
  }),
]);
export type ItemSecret = z.infer<typeof ItemSecret>;

export const ItemSecretPatch = z.discriminatedUnion('kind', [
  z.strictObject({
    kind: z.literal('login'),
    username: z.string().optional(),
    password: z.string().optional(),
  }),
  z.strictObject({
    kind: z.literal('api'),
    key: z.string().optional(),
    secret: z.string().optional(),
  }),
]);
export type ItemSecretPatch = z.infer<typeof ItemSecretPatch>;

export const AgentEditableMetadata = z.strictObject({
  name: z.string().optional(),
  url: z.string().nullable().optional(),
});
export type AgentEditableMetadata = z.infer<typeof AgentEditableMetadata>;

/** Why a value is disclosed: to the clipboard, the usual one. */
export const purpose = 'copy';

/** The other purpose: one request header the agent's own process sends to an MCP server it added. */
export const headerPurpose = 'request_header';
export type Purpose = typeof purpose | typeof headerPurpose;

// The vault's answers.

export const Permission = z.enum(['view', 'edit']);
export type Permission = z.infer<typeof Permission>;

export const AccessStatus = z.enum(['usable', 'request_access', 'pending']);
export type AccessStatus = z.infer<typeof AccessStatus>;

export const AgentItemAccess = z.object({
  status: AccessStatus,
  useBasis: z.enum(['creator_grant', 'approved_grant']).nullable(),
  canUpdate: z.boolean(),
  canSetTotp: z.boolean(),
  permissionRevision: z.number().int(),
  pendingRequestId: z.string().nullable(),
});
export type AgentItemAccess = z.infer<typeof AgentItemAccess>;

/** How an item's value is sent as a credential: a bearer token or one named header. */
export const CredentialScheme: z.ZodType<CredentialSchemeType> = z.union([
  z.literal('bearer'),
  z.strictObject({ header: z.string() }),
]);

/** Where and how an item's value may be sent as a credential (`contracts.ts`). */
export const CredentialUse: z.ZodType<CredentialUseType> = z.object({
  hosts: z.array(z.string()),
  scheme: CredentialScheme,
});

export const AgentSearchHit = z.object({
  id: z.string(),
  name: z.string(),
  kind: ItemKind,
  url: z.string().nullable(),
  version: z.number().int(),
  access: AgentItemAccess,
  credentialUse: CredentialUse.nullable().optional(),
});
export type AgentSearchHit = z.infer<typeof AgentSearchHit>;

export const SearchPage = z.object({
  items: z.array(AgentSearchHit),
  nextCursor: z.string().nullable(),
});

export const Disclosed = z.object({
  value: z.string(),
  version: z.number().int(),
  selector: SecretSelector,
});

/** A one-time code; `validForMs` is how long it has left when the vault answered, which is all the agent trusts. */
export const TotpCode = z.object({
  code: z.string(),
  expiresAt: z.string(),
  periodSeconds: z.number().int(),
  validForMs: z.number().int().positive(),
});
export type TotpCode = z.infer<typeof TotpCode>;

export const Written = z.object({
  item: AgentSearchHit,
  version: z.number().int(),
});
export type Written = z.infer<typeof Written>;

export const RequestStatus = z.enum([
  'none',
  'pending',
  'approved',
  'denied',
  'revoked',
]);
export type RequestStatus = z.infer<typeof RequestStatus>;

export const AccessRequestState = z.object({
  requestId: z.string().nullable(),
  itemId: z.string(),
  agentAccountId: z.string(),
  permission: Permission.nullable(),
  status: RequestStatus,
  revision: z.number().int(),
  access: AgentItemAccess,
  updatedAt: z.string().nullable(),
});
export type AccessRequestState = z.infer<typeof AccessRequestState>;

/** What a person is asked for in a request card. */
export const CredentialNeed = z.enum(['login', 'card', 'code', 'api_key']);
export type CredentialNeed = z.infer<typeof CredentialNeed>;

/**
 * A request card's state (`/credential-requests`): open, answered with an
 * item (its handle only, never a value), waiting on the item's reviewers,
 * declined or expired.
 */
export const CredentialRequestState = z.object({
  requestId: z.string(),
  status: z.enum(['open', 'answered', 'pending_review', 'declined', 'expired']),
  item: z
    .object({
      teamId: z.string(),
      itemId: z.string(),
      kind: ItemKind,
      version: z.number().int(),
    })
    .nullable()
    // Left out while unanswered.
    .default(null),
  expiresAt: z.string(),
});
export type CredentialRequestState = z.infer<typeof CredentialRequestState>;

/** Every code the vault refuses an agent with: exactly the SDK's, which the type checks both ways. */
export const ErrorCode = z.enum({
  unauthorized: 'unauthorized',
  invalid_agent: 'invalid_agent',
  invalid_session_attribution: 'invalid_session_attribution',
  not_found: 'not_found',
  not_granted: 'not_granted',
  pending: 'pending',
  forbidden: 'forbidden',
  invalid_request: 'invalid_request',
  unsupported_kind: 'unsupported_kind',
  credential_use_required: 'credential_use_required',
  field_not_set: 'field_not_set',
  rate_limited: 'rate_limited',
  version_conflict: 'version_conflict',
  vault_busy: 'vault_busy',
  vault_unavailable: 'vault_unavailable',
  vault_not_provisioned: 'vault_not_provisioned',
  vault_setting_up: 'vault_setting_up',
  vault_setup_failed: 'vault_setup_failed',
  vault_needs_recovery: 'vault_needs_recovery',
} as const satisfies { readonly [Code in VaultRefusalCode]: Code });
export type ErrorCode = z.infer<typeof ErrorCode>;

export const ErrorBody = z.object({
  code: ErrorCode,
  retryAfterMs: z.number().int().nonnegative().optional(),
});

/** Where the agent routes are, under the document storage service. */
export const agentBase = (teamId: string): string =>
  `/passwords/agent/teams/${encodeURIComponent(teamId)}`;

/** The request headers of the contract. */
export const headers = {
  key: 'x-macro-user-api-key',
  wake: 'x-macro-agent-session-id',
  mutation: 'x-macro-passwords',
} as const;
