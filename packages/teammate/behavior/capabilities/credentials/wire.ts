/**
 * The credentials area's data from other processes, parsed at the boundary:
 * what a script sends the agent's process over the relay, the listeners file,
 * and the vault's refusals. Never a value: none of these carry one.
 */
import { z } from 'zod';
import type { CredentialScheme, CredentialUse } from './pin.ts';
import type {
  Credential,
  CredentialItem,
  HttpRequest,
  Refusal,
  SocketRequest,
} from './runtime.ts';

const Scheme: z.ZodType<CredentialScheme> = z.union([
  z.literal('bearer'),
  z.strictObject({ header: z.string() }),
]);

export const Use: z.ZodType<CredentialUse> = z.object({
  hosts: z.array(z.string()),
  scheme: Scheme,
});

const Item: z.ZodType<CredentialItem> = z.object({
  teamId: z.string(),
  itemId: z.string(),
  name: z.string(),
  kind: z.string(),
  credentialUse: Use.nullable().optional(),
});

export const CredentialSchema: z.ZodType<Credential> = z.object({
  item: Item,
  field: z.enum(['username', 'password', 'key', 'secret']),
  scheme: Scheme.optional(),
});

const HeaderMap = z.record(z.string(), z.string());

export const HttpRequestSchema: z.ZodType<HttpRequest> = z.object({
  credential: CredentialSchema,
  url: z.string(),
  method: z.string().optional(),
  headers: HeaderMap.optional(),
  json: z.unknown().optional(),
  body: z.string().optional(),
});

export const SocketRequestSchema: z.ZodType<SocketRequest> = z.object({
  credential: CredentialSchema,
  url: z.string(),
  headers: HeaderMap.optional(),
});

/** How a listener opens its socket: straight to a pinned wss host with the credential, or from an https call that answers the socket's URL. */
export type ListenerOpen =
  | {
      readonly credential: Credential;
      /** The https call that answers a one-time socket URL. */
      readonly url: string;
      readonly method?: string;
      readonly headers?: Readonly<Record<string, string>>;
      readonly json?: unknown;
      /** The dotted path of the socket's wss URL in that call's JSON answer (`url`). */
      readonly urlFrom: string;
    }
  | {
      readonly credential: Credential;
      /** A wss URL on one of the item's pinned hosts. */
      readonly url: string;
      readonly headers?: Readonly<Record<string, string>>;
    };

/** A listener the agent's process keeps: how to open its socket, how to ack a message, what a wake shows. */
export type ListenerSpec = {
  /** Names the listener: declaring one with the same name replaces it. */
  readonly name: string;
  readonly open: ListenerOpen;
  /**
   * Acknowledge each JSON message that has `idFrom` (a dotted path) by
   * sending `reply` as JSON, with every `"$id"` in it replaced by that id.
   * Only such messages wake the agent when this is given.
   */
  readonly ack?: { readonly idFrom: string; readonly reply: unknown };
  /** What a wake shows of a message: the values at these dotted paths, or the whole message. */
  readonly wake?: { readonly summaryFrom?: readonly string[] };
};

const ListenerOpenSchema: z.ZodType<ListenerOpen> = z.union([
  z.object({
    credential: CredentialSchema,
    url: z.string(),
    method: z.string().optional(),
    headers: HeaderMap.optional(),
    json: z.unknown().optional(),
    urlFrom: z.string(),
  }),
  z.object({
    credential: CredentialSchema,
    url: z.string(),
    headers: HeaderMap.optional(),
  }),
]);

export const ListenerSpecSchema: z.ZodType<ListenerSpec> = z.object({
  name: z.string(),
  open: ListenerOpenSchema,
  ack: z.object({ idFrom: z.string(), reply: z.unknown() }).optional(),
  wake: z.object({ summaryFrom: z.array(z.string()).optional() }).optional(),
});

export const ListenersFile = z.array(ListenerSpecSchema);

const RefusalCode: z.ZodType<Refusal> = z.enum([
  'unauthorized',
  'invalid_agent',
  'invalid_session_attribution',
  'not_found',
  'not_granted',
  'pending',
  'forbidden',
  'invalid_request',
  'unsupported_kind',
  'credential_use_required',
  'field_not_set',
  'rate_limited',
  'version_conflict',
  'vault_busy',
  'vault_unavailable',
  'vault_not_provisioned',
]);

/** A vault refusal as the SDK throws it: its HTTP status and the vault's error body. */
export const VaultRefusal = z.object({
  status: z.number(),
  data: z.object({
    code: RefusalCode,
    retryAfterMs: z.number().int().nonnegative().optional(),
  }),
});

/** A fetched credential, as the SDK returns it. */
export const Fetched = z.object({
  value: z.string(),
  version: z.number().int(),
  use: Use,
});
