/**
 * The credentials area's data from other processes, parsed at the boundary:
 * what a script sends the agent's process over the relay, the listeners file,
 * and the vault's refusals. Never a value: none of these carry one.
 */
import { z } from 'zod';
import {
  CredentialScheme,
  CredentialUse,
  ErrorBody,
  ItemKind,
  SecretFieldSchema,
} from '../secrets/wire.ts';
import type {
  Credential,
  CredentialItem,
  HttpMethod,
  HttpRequest,
  SocketRequest,
} from './runtime.ts';

/** The methods a request with a credential can use, exactly `HttpMethod`. */
const HttpMethodSchema = z.enum({
  GET: 'GET',
  HEAD: 'HEAD',
  POST: 'POST',
  PUT: 'PUT',
  PATCH: 'PATCH',
  DELETE: 'DELETE',
} as const satisfies { readonly [Method in HttpMethod]: Method });

const Item: z.ZodType<CredentialItem> = z.object({
  teamId: z.string(),
  itemId: z.string(),
  name: z.string(),
  kind: ItemKind,
  credentialUse: CredentialUse.nullable().optional(),
});

export const CredentialSchema: z.ZodType<Credential> = z.object({
  item: Item,
  field: SecretFieldSchema,
  scheme: CredentialScheme.optional(),
});

const HeaderMap = z.record(z.string(), z.string());

export const HttpRequestSchema: z.ZodType<HttpRequest> = z.object({
  credential: CredentialSchema,
  url: z.string(),
  method: HttpMethodSchema.optional(),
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
      readonly method?: HttpMethod;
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
    method: HttpMethodSchema.optional(),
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

/** A vault refusal as the SDK throws it: its HTTP status and the vault's error body. */
export const VaultRefusal = z.object({ status: z.number(), data: ErrorBody });

/** A fetched credential, as the SDK returns it. */
export const Fetched = z.object({
  value: z.string(),
  version: z.number().int(),
  use: CredentialUse,
});
