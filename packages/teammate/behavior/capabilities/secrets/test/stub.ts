/**
 * A stand-in for Macro's vault API (the agent routes of the "Vault API
 * contract", with the selectors and payloads of the selector proposal, rev
 * 4): the same routes, statuses, camelCase JSON and error precedence, over
 * memory, as a fetch handler a test hands the client. The owner's side
 * (sharing, approving, denying, revoking) is plain functions, since the
 * agent never calls it.
 *
 * Precedence, for every agent route: the key (401 unauthorized), the wake id
 * (400 invalid_session_attribution), the feature flags (404 not_found, as the
 * human routes answer a flag that is off), the team (403 invalid_agent), the
 * mutation header (400 invalid_request), the route and body (404 / 400), the
 * item (404 not_found, also for a person's private item), then access:
 * usable, else pending (a live request, or a shared grant without approval;
 * never for an item the agent created), else not_granted; then the kind and
 * selector (unsupported_kind, invalid_request, field_not_set), forbidden and
 * version_conflict.
 *
 * Items are stored as the vault stores them today, four untyped slots: a
 * login's username and password, and an API credential's key and secret in
 * the same two. Notes and custom fields are never selectable, and a patch
 * keeps them as they were.
 */
import type { Clock } from '@macro-inc/muppet/utilities/time';
import { isoText } from '@macro-inc/muppet/utilities/time';
import { z } from 'zod';
import { totp } from '../../tools/totp.ts';
import { attributionProblem, wakeInstant } from '../attribution.ts';
import {
  type AccessRequestState,
  AgentEditableMetadata,
  type AgentItemAccess,
  type AgentSearchHit,
  CredentialUse,
  type ErrorCode,
  headers,
  type ItemKind,
  ItemSecret,
  ItemSecretPatch,
  isAgentKind,
  Permission,
  type RequestStatus,
  SecretSelector,
} from '../wire.ts';

/** What the vault stores for an item: today's SecretValues. */
export type Slots = {
  username: string;
  password: string;
  notes: string;
  fields: readonly { readonly label: string; readonly value: string }[];
};

type Item = {
  readonly id: string;
  readonly teamId: string;
  name: string;
  readonly kind: ItemKind;
  url: string | null;
  slots: Slots;
  version: number;
  /** Whether this agent created it. */
  readonly creator: boolean;
  /** Shared with the team, or private to the person who made it. */
  readonly share: 'team' | 'private';
  totpSeed?: string;
  /** Where its value may be sent as a credential; agents can't change it once set. */
  use?: z.infer<typeof CredentialUse>;
};

type Grant = { permission: Permission; approved: boolean };

type Request = {
  requestId: string;
  permission: Permission;
  status: Exclude<RequestStatus, 'none'>;
  revision: number;
  updatedAt: Temporal.Instant;
};

type Written = { readonly status: number; readonly body: unknown };

export type Call = {
  readonly method: string;
  readonly path: string;
  readonly headers: Readonly<Record<string, string>>;
  /** The request body as sent, so a test can see a value did go to the vault. */
  readonly body: string;
};

const json = (status: number, body: unknown): Response =>
  new Response(body === undefined ? null : JSON.stringify(body), {
    status,
    headers: {
      'content-type': 'application/json',
      'cache-control': 'private, no-store',
    },
  });

const statusOf: Record<ErrorCode, number> = {
  unauthorized: 401,
  invalid_agent: 403,
  invalid_session_attribution: 400,
  not_found: 404,
  not_granted: 403,
  pending: 403,
  forbidden: 403,
  invalid_request: 400,
  unsupported_kind: 400,
  credential_use_required: 409,
  field_not_set: 409,
  rate_limited: 429,
  version_conflict: 409,
  vault_busy: 409,
  vault_unavailable: 503,
  vault_not_provisioned: 409,
  vault_setting_up: 409,
  vault_setup_failed: 409,
  vault_needs_recovery: 409,
};

const refuse = (code: ErrorCode, retryAfterMs?: number): Response =>
  json(statusOf[code], {
    code,
    ...(retryAfterMs === undefined ? {} : { retryAfterMs }),
  });

/** The stored slot each selectable field is, per the contract's mapping table. */
const slotOf = {
  login: { username: 'username', password: 'password' },
  api: { key: 'username', secret: 'password' },
} as const;

const UuidV7 = z.string().refine((id) => wakeInstant(id) !== undefined);

const Disclose = z.strictObject({
  selector: z.unknown(),
  purpose: z.literal('copy'),
  expectedVersion: z.number().int().optional(),
});
const Code = z.strictObject({ purpose: z.literal('copy') });
const Create = z.strictObject({
  operationId: UuidV7,
  name: z.string().min(1).max(200),
  url: z.string().nullable().optional(),
  secret: z.looseObject({ kind: z.string() }),
  use: CredentialUse.optional(),
});
const Patch = z.strictObject({
  operationId: UuidV7,
  expectedVersion: z.number().int(),
  secretPatch: z.looseObject({ kind: z.string() }).optional(),
  metadataPatch: AgentEditableMetadata.optional(),
  use: CredentialUse.optional(),
});
const SetTotp = z.strictObject({
  operationId: UuidV7,
  expectedVersion: z.number().int(),
  seed: z.string().min(1),
});
const Ask = z.strictObject({ permission: Permission });

const mutations = new Set(['POST', 'PATCH', 'PUT']);
const route = /\/passwords\/agent\/teams\/([^/]+)(\/.*)?$/;

/** How long after a denial the agent may ask for the same item again. */
const deniedCooldownMs = 60 * 60 * 1000;
/** The vault's assumed skew from the provider's clock, taken off a code's window. */
const totpMarginMs = 2_000;

/** The slots a typed secret is stored in. */
const slotsOf = (secret: ItemSecret): Slots =>
  secret.kind === 'login'
    ? {
        username: secret.username ?? '',
        password: secret.password,
        notes: '',
        fields: [],
      }
    : {
        username: secret.key ?? '',
        password: secret.secret,
        notes: '',
        fields: [],
      };

/** What the agent sends to post a request card. */
const CredentialAsk = z.object({
  channelId: z.string().min(1),
  need: z.enum(['login', 'card', 'code', 'api_key']),
  host: z.string().nullable(),
  purpose: z.string().min(1).max(500),
});

/** A request card the agent posted, and what came of it. */
type Card = z.infer<typeof CredentialAsk> & {
  readonly requestId: string;
  status: 'open' | 'answered' | 'pending_review' | 'declined' | 'expired';
  item: {
    readonly teamId: string;
    readonly itemId: string;
    readonly kind: ItemKind;
    readonly version: number;
  } | null;
  readonly expiresAt: string;
};

export const stubVault = ({
  clock,
  teamId,
  agentKey,
  agentAccountId = 'macro|agent@example.com',
}: {
  readonly clock: Pick<Clock, 'now' | 'sleep'>;
  readonly teamId: string;
  /** The key the vault takes as the agent's. */
  readonly agentKey: string;
  readonly agentAccountId?: string;
}) => {
  const items = new Map<string, Item>();
  const grants = new Map<string, Grant>();
  const cards = new Map<string, Card>();
  /** Conversations the agent isn't in: a card there is refused as not found. */
  const outside = new Set<string>();
  /** How many more new cards the vault takes before it rate-limits. */
  const cardBudget = { left: Number.POSITIVE_INFINITY };
  const cardState = ({ requestId, status, item, expiresAt }: Card) => ({
    requestId,
    status,
    item,
    expiresAt,
  });
  const requests = new Map<string, Request>();
  const revisions = new Map<string, number>();
  const operations = new Map<string, Written>();
  const calls: Call[] = [];
  const flags: {
    enabled: boolean;
    busy: number;
    /** How long each answer takes to come back. */
    latencyMs: number;
    /** What the next TOTP answers give as validForMs, in order, instead of the window's. */
    validForMs: number[];
  } = { enabled: true, busy: 0, latencyMs: 0, validForMs: [] };
  let counter = 0;
  const newId = () => {
    counter += 1;
    return `00000000-0000-4000-8000-${counter.toString().padStart(12, '0')}`;
  };

  const bump = (itemId: string) =>
    revisions.set(itemId, (revisions.get(itemId) ?? 0) + 1);

  const live = (itemId: string): Request | undefined => {
    const request = requests.get(itemId);
    return request?.status === 'pending' ? request : undefined;
  };

  // The contract's shared policy: G and (C or A).
  const access = (item: Item): AgentItemAccess => {
    const grant = grants.get(item.id);
    const usable =
      grant !== undefined && (item.creator || grant.approved === true);
    // A request on an item the agent created is only the request's own status, never the item's.
    const pending = item.creator ? undefined : live(item.id);
    return {
      status: usable
        ? 'usable'
        : pending === undefined
          ? 'request_access'
          : 'pending',
      useBasis: !usable
        ? null
        : item.creator
          ? 'creator_grant'
          : 'approved_grant',
      canUpdate: usable && grant?.permission === 'edit',
      canSetTotp: item.creator && grant?.permission === 'edit',
      permissionRevision: revisions.get(item.id) ?? 0,
      pendingRequestId: pending?.requestId ?? null,
    };
  };

  /** Why `item` can't be used, or undefined if it can. */
  const unusable = (item: Item): ErrorCode | undefined => {
    if (access(item).status === 'usable') return undefined;
    if (item.creator) return 'not_granted';
    const grant = grants.get(item.id);
    const awaitingApproval = grant !== undefined && !grant.approved;
    return live(item.id) !== undefined || awaitingApproval
      ? 'pending'
      : 'not_granted';
  };

  const hit = (item: Item): AgentSearchHit => ({
    id: item.id,
    name: item.name,
    kind: item.kind,
    url: item.url,
    version: item.version,
    access: access(item),
    credentialUse: item.use ?? null,
  });

  const requestState = (item: Item): AccessRequestState => {
    const request = requests.get(item.id);
    return request === undefined
      ? {
          requestId: null,
          itemId: item.id,
          agentAccountId,
          permission: null,
          status: 'none',
          revision: 0,
          access: access(item),
          updatedAt: null,
        }
      : {
          requestId: request.requestId,
          itemId: item.id,
          agentAccountId,
          permission: request.permission,
          status: request.status,
          revision: request.revision,
          access: access(item),
          updatedAt: isoText(request.updatedAt),
        };
  };

  const body = async (request: globalThis.Request): Promise<unknown> => {
    try {
      return await request.json();
    } catch {
      return undefined;
    }
  };

  const once = (operationId: string, write: () => Written): Response => {
    const done = operations.get(operationId);
    if (done !== undefined)
      return json(done.status === 201 ? 200 : done.status, done.body);
    const result = write();
    if (result.status < 300) operations.set(operationId, result);
    return json(result.status, result.body);
  };

  /** Whether the agent's team can see an item at all: a person's private item is theirs alone. */
  const visible = (item: Item): boolean =>
    item.teamId === teamId && (item.share === 'team' || item.creator);

  const totpCode = async (item: Item): Promise<Response> => {
    if (item.totpSeed === undefined) return refuse('invalid_request');
    const now = clock.now();
    const periodMs = 30_000;
    const end =
      (Math.floor(now.epochMilliseconds / periodMs) + 1) * periodMs -
      totpMarginMs;
    const validForMs =
      flags.validForMs.shift() ?? Math.floor(end - now.epochMilliseconds);
    if (validForMs <= 0) return refuse('vault_unavailable');
    return json(200, {
      code: await totp(item.totpSeed, now),
      expiresAt: isoText(Temporal.Instant.fromEpochMilliseconds(end)),
      periodSeconds: periodMs / 1000,
      validForMs,
    });
  };

  const answer = async (request: globalThis.Request): Promise<Response> => {
    const url = new URL(request.url);
    if (request.headers.get(headers.key) !== agentKey)
      return refuse('unauthorized');
    if (
      attributionProblem(request.headers.get(headers.wake), clock.now()) !==
      undefined
    )
      return refuse('invalid_session_attribution');
    if (!flags.enabled) return refuse('not_found');
    const matched = route.exec(url.pathname);
    if (matched === null) return refuse('not_found');
    const [, team = '', rest = ''] = matched;
    if (decodeURIComponent(team) !== teamId) return refuse('invalid_agent');
    if (
      mutations.has(request.method) &&
      request.headers.get(headers.mutation) !== '1'
    )
      return refuse('invalid_request');
    if (flags.busy > 0) {
      flags.busy -= 1;
      return refuse('vault_busy', 10);
    }
    const parts = rest.split('/').filter((part) => part !== '');
    const method = request.method;

    if (parts.length === 1 && parts[0] === 'items' && method === 'GET') {
      const limit = Number(url.searchParams.get('limit') ?? '50');
      if (!Number.isInteger(limit) || limit < 1 || limit > 100)
        return refuse('invalid_request');
      const q = (url.searchParams.get('q') ?? '').toLowerCase();
      const start = Number(url.searchParams.get('cursor') ?? '0');
      const found = [...items.values()].filter(
        (item) => visible(item) && item.name.toLowerCase().includes(q)
      );
      const page = found.slice(start, start + limit);
      return json(200, {
        items: page.map(hit),
        nextCursor: start + limit < found.length ? String(start + limit) : null,
      });
    }

    if (parts.length === 1 && parts[0] === 'items' && method === 'POST') {
      const parsed = Create.safeParse(await body(request));
      if (!parsed.success) return refuse('invalid_request');
      const input = parsed.data;
      if (input.secret.kind !== 'login' && input.secret.kind !== 'api')
        return refuse('unsupported_kind');
      const secret = ItemSecret.safeParse(input.secret);
      if (!secret.success) return refuse('invalid_request');
      const slots = slotsOf(secret.data);
      if (slots.password === '') return refuse('invalid_request');
      return once(input.operationId, () => {
        const item: Item = {
          id: newId(),
          teamId,
          name: input.name,
          kind: secret.data.kind,
          url: input.url ?? null,
          slots,
          version: 1,
          creator: true,
          share: 'team',
          ...(input.use === undefined ? {} : { use: input.use }),
        };
        items.set(item.id, item);
        // Creation grants the creator Edit, needing no approval.
        grants.set(item.id, { permission: 'edit', approved: false });
        bump(item.id);
        return {
          status: 201,
          body: { item: hit(item), version: item.version },
        };
      });
    }

    if (parts[0] === 'credential-requests') {
      if (parts.length === 1 && method === 'POST') {
        const parsed = CredentialAsk.safeParse(await body(request));
        if (!parsed.success) return refuse('invalid_request');
        const ask = parsed.data;
        if (outside.has(ask.channelId)) return refuse('not_found');
        // One open card per need and host in a channel: asking again answers with it.
        const open = [...cards.values()].find(
          (card) =>
            card.status === 'open' &&
            card.channelId === ask.channelId &&
            card.need === ask.need &&
            card.host === ask.host
        );
        if (open !== undefined) return json(200, cardState(open));
        if (cardBudget.left <= 0) return refuse('rate_limited', 90_000);
        cardBudget.left -= 1;
        const card: Card = {
          requestId: newId(),
          ...ask,
          status: 'open',
          item: null,
          expiresAt: isoText(clock.now().add({ hours: 24 })),
        };
        cards.set(card.requestId, card);
        return json(201, cardState(card));
      }
      if (parts.length === 2 && method === 'GET') {
        const card = cards.get(decodeURIComponent(parts[1] ?? ''));
        return card === undefined
          ? refuse('not_found')
          : json(200, cardState(card));
      }
      return refuse('not_found');
    }

    if (parts[0] !== 'items' || parts[1] === undefined)
      return refuse('not_found');
    const itemId = decodeURIComponent(parts[1]);
    const action = parts.slice(2).join('/');
    const known = new Set([
      'GET:access-requests/mine',
      'POST:access-requests',
      'POST:disclose',
      'POST:totp/code',
      'PUT:totp',
      'PATCH:',
    ]);
    if (!known.has(`${method}:${action}`)) return refuse('not_found');
    const input = method === 'GET' ? undefined : await body(request);
    const schema =
      action === 'disclose'
        ? Disclose
        : action === 'totp/code'
          ? Code
          : action === 'totp'
            ? SetTotp
            : action === 'access-requests'
              ? Ask
              : action === ''
                ? Patch
                : undefined;
    if (schema !== undefined && !schema.safeParse(input).success)
      return refuse('invalid_request');
    const item = items.get(itemId);
    if (item === undefined || !visible(item)) return refuse('not_found');

    if (action === 'access-requests/mine') return json(200, requestState(item));

    if (action === 'access-requests') {
      const permission = Ask.parse(input).permission;
      if (access(item).status === 'usable')
        return json(200, requestState(item));
      const previous = requests.get(item.id);
      if (previous?.status === 'denied') {
        const since =
          clock.now().epochMilliseconds - previous.updatedAt.epochMilliseconds;
        if (since < deniedCooldownMs)
          return refuse('rate_limited', deniedCooldownMs - since);
      }
      if (live(item.id) === undefined)
        requests.set(item.id, {
          requestId: newId(),
          permission,
          status: 'pending',
          revision: (previous?.revision ?? 0) + 1,
          updatedAt: clock.now(),
        });
      return json(202, requestState(item));
    }

    const why = unusable(item);
    if (why !== undefined) return refuse(why);

    if (action === 'disclose') {
      const { selector: given, expectedVersion } = Disclose.parse(input);
      const selector = SecretSelector.safeParse(given);
      if (!selector.success) return refuse('invalid_request');
      if (!isAgentKind(item.kind)) return refuse('unsupported_kind');
      if (selector.data.kind !== item.kind) return refuse('invalid_request');
      if (expectedVersion !== undefined && expectedVersion !== item.version)
        return refuse('version_conflict');
      const value =
        selector.data.kind === 'login'
          ? item.slots[slotOf.login[selector.data.field]]
          : item.slots[slotOf.api[selector.data.field]];
      if (value === '') return refuse('field_not_set');
      return json(200, {
        value,
        version: item.version,
        selector: selector.data,
      });
    }

    if (action === 'totp/code') return totpCode(item);

    if (action === 'totp') {
      const { operationId, expectedVersion, seed } = SetTotp.parse(input);
      if (!access(item).canSetTotp) return refuse('forbidden');
      if (expectedVersion !== item.version) return refuse('version_conflict');
      return once(operationId, () => {
        item.totpSeed = seed;
        item.version += 1;
        return { status: 204, body: undefined };
      });
    }

    const { operationId, expectedVersion, secretPatch, metadataPatch, use } =
      Patch.parse(input);
    if (!access(item).canUpdate) return refuse('forbidden');
    // An agent can't change a pin: a different use is refused, the same one is a no-op.
    if (
      use !== undefined &&
      item.use !== undefined &&
      JSON.stringify(use) !== JSON.stringify(item.use)
    )
      return refuse('forbidden');
    if (!isAgentKind(item.kind)) return refuse('unsupported_kind');
    const typedPatch =
      secretPatch === undefined
        ? undefined
        : ItemSecretPatch.safeParse(secretPatch);
    if (typedPatch !== undefined && !typedPatch.success)
      return refuse('invalid_request');
    const patch = typedPatch?.data;
    if (patch !== undefined) {
      if (patch.kind !== item.kind) return refuse('invalid_request');
      // No clearing in v1.
      if (Object.values(patch).some((value) => value === ''))
        return refuse('invalid_request');
    }
    return once(operationId, () => {
      if (expectedVersion !== item.version)
        return { status: 409, body: { code: 'version_conflict' } };
      if (patch !== undefined) {
        const slots = { ...item.slots };
        if (patch.kind === 'login') {
          if (patch.username !== undefined) slots.username = patch.username;
          if (patch.password !== undefined) slots.password = patch.password;
        } else {
          if (patch.key !== undefined) slots.username = patch.key;
          if (patch.secret !== undefined) slots.password = patch.secret;
        }
        item.slots = slots;
      }
      if (metadataPatch?.name !== undefined) item.name = metadataPatch.name;
      if (metadataPatch?.url !== undefined) item.url = metadataPatch.url;
      if (use !== undefined) item.use = use;
      item.version += 1;
      return { status: 200, body: { item: hit(item), version: item.version } };
    });
  };

  const handle = async (request: globalThis.Request): Promise<Response> => {
    const url = new URL(request.url);
    const text = request.method === 'GET' ? '' : await request.clone().text();
    calls.push({
      method: request.method,
      path: url.pathname + url.search,
      headers: Object.fromEntries(request.headers),
      body: text,
    });
    const response = await answer(request);
    if (flags.latencyMs > 0) await clock.sleep(flags.latencyMs);
    return response;
  };

  const resolve = (
    itemId: string,
    status: 'approved' | 'denied' | 'revoked'
  ) => {
    const request = requests.get(itemId);
    if (request === undefined) return;
    request.status = status;
    request.revision += 1;
    request.updatedAt = clock.now();
  };

  return {
    fetch: handle,
    calls,
    flags,
    /** The request cards the agent posted, by id. */
    cards,
    outside,
    cardBudget,
    /** A person answers card `requestId` with the item `itemId`: the agent gets its handle only. */
    answerCard: (requestId: string, itemId: string) => {
      const card = cards.get(requestId);
      const item = items.get(itemId);
      if (card === undefined || item === undefined) return;
      card.status = 'answered';
      card.item = {
        teamId: item.teamId,
        itemId: item.id,
        kind: item.kind,
        version: item.version,
      };
    },
    /** Card `requestId` ends unanswered. */
    endCard: (requestId: string, status: 'declined' | 'expired') => {
      const card = cards.get(requestId);
      if (card !== undefined) card.status = status;
    },
    /** An item someone else made: shared with the agent only if the owner does so. */
    add: (item: {
      readonly name: string;
      readonly kind: ItemKind;
      readonly url?: string;
      readonly slots: Partial<Slots>;
      readonly totpSeed?: string;
      readonly teamId?: string;
      readonly share?: 'team' | 'private';
    }): string => {
      const id = newId();
      items.set(id, {
        id,
        teamId: item.teamId ?? teamId,
        name: item.name,
        kind: item.kind,
        url: item.url ?? null,
        slots: {
          username: '',
          password: '',
          notes: '',
          fields: [],
          ...item.slots,
        },
        version: 1,
        creator: false,
        share: item.share ?? 'team',
        totpSeed: item.totpSeed,
      });
      return id;
    },
    slotsOf: (itemId: string): Slots | undefined => items.get(itemId)?.slots,
    owner: {
      /** Grants the agent an item without the standing approval its first use needs. */
      share: (itemId: string, permission: Permission) => {
        grants.set(itemId, { permission, approved: false });
        bump(itemId);
      },
      /** Approves the agent's request: the permission and the standing approval, together. */
      approve: (itemId: string, permission: Permission) => {
        grants.set(itemId, { permission, approved: true });
        bump(itemId);
        resolve(itemId, 'approved');
      },
      deny: (itemId: string) => resolve(itemId, 'denied'),
      revoke: (itemId: string, scope: 'approval' | 'grant_and_approval') => {
        const grant = grants.get(itemId);
        if (scope === 'grant_and_approval') grants.delete(itemId);
        else if (grant !== undefined) grant.approved = false;
        bump(itemId);
        if (requests.get(itemId)?.status === 'approved')
          resolve(itemId, 'revoked');
      },
    },
  };
};

export type StubVault = ReturnType<typeof stubVault>;
