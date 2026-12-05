/**
 * The agent's own process using a vault item as a credential. It fetches the
 * value with the agent's key, keeps it in memory for at most a minute (less
 * when the vault says the item changed), checks every URL against the item's pinned hosts, sends
 * the value only there, and gives back what the host answered with the value
 * scrubbed out and other secrets masked. Nothing here returns, logs or spans
 * a value: a span gets ids, the host and outcomes.
 */
import type { Clock } from '@macro-inc/muppet/utilities/time';
import type { SecretSelector, VaultRefusalCode } from '@macro-inc/sdk';
import { match } from 'ts-pattern';
import type { Trace } from '../../agent/trace.ts';
import { errorClass } from '../../context/log.ts';
import type { ItemKind, SecretFieldName } from '../../contracts.ts';
import { maskSecrets, maskSecretsIn } from '../../redaction/index.ts';
import { cacheMs, request as limits } from './config.ts';
import {
  type CredentialScheme,
  type CredentialUse,
  maskedBody,
  maskedHeaders,
  offPin,
  scrubbed,
  target,
  withCredential,
} from './pin.ts';

/** A field of a login or an API credential. */
export type CredentialField = SecretFieldName;

/** The vault's selector for one field (the SDK's). */
export type Selector = SecretSelector;

/** An item as searchSecrets or createSecret returns it: what is needed to use it, never its value. */
export type CredentialItem = {
  readonly teamId: string;
  readonly itemId: string;
  readonly name: string;
  readonly kind: ItemKind;
  /** Its pinned use when it was found: null while unpinned. */
  readonly credentialUse?: CredentialUse | null;
};

/** One field of an item to send, and how to send it if this first use pins it. */
export type Credential = {
  readonly item: CredentialItem;
  readonly field: CredentialField;
  /** How to send it, when this use is the item's first and pins it: bearer unless given. */
  readonly scheme?: CredentialScheme;
};

/** Why the vault (or this side) refused: the vault's code (the SDK's), or `unexpected` or `unreachable`. */
export type Refusal = VaultRefusalCode | 'unexpected' | 'unreachable';

/** Where a call came from: the wake a script runs in, and its span, which this process's span is a child of. */
export type Origin = { readonly wake?: string; readonly parent?: string };

/** What the vault answered a credential fetch. */
export type FetchAnswer =
  | {
      readonly kind: 'ok';
      readonly value: string;
      readonly version: number;
      readonly use: CredentialUse;
    }
  | {
      readonly kind: 'refused';
      readonly code: Refusal;
      readonly retryAfterMs?: number;
    };

/** Fetches one field through the SDK with the agent's own key, attributed to `wake` or else the process's run id. */
export type FetchCredential = (input: {
  readonly teamId: string;
  readonly itemId: string;
  readonly selector: Selector;
  readonly use?: CredentialUse;
  readonly wake?: string;
}) => Promise<FetchAnswer>;

/** What happens on a socket. */
export type SocketEvent =
  | { readonly kind: 'open' }
  | { readonly kind: 'message'; readonly text: string }
  | { readonly kind: 'closed'; readonly code: number; readonly reason: string };

/** A websocket as the runtime drives it: its events end with `closed`. */
export type RawSocket = {
  readonly send: (text: string) => void;
  readonly close: () => void;
  readonly events: AsyncIterable<SocketEvent>;
};

/** Opens a websocket to `url` with these headers on its upgrade. */
export type OpenSocket = (url: string, headers: Headers) => RawSocket;

export type RuntimePorts = {
  readonly fetchCredential: FetchCredential;
  /** Calls `changed` with an item's id whenever the vault says it changed: asked before every fetch, and idempotent. */
  readonly follow: (changed: (itemId: string) => void) => void;
  /** Sends a request to the outside world. */
  readonly send: (request: Request) => Promise<Response>;
  readonly openSocket: OpenSocket;
  readonly clock: Pick<Clock, 'now'>;
  readonly trace: Trace;
  /** One line in the credentials log: ids and outcomes only. */
  readonly log: (entry: CredentialsLogEntry) => void;
};

/** What can happen to a listener, as its log lines and spans say. */
export type ListenerOutcome =
  | 'declared'
  | 'removed'
  | 'open'
  | 'closed'
  | 'retry'
  | 'stopped'
  | 'failed'
  | 'capped'
  | 'uncounted'
  | 'restart_failed';

/** One line in the credentials log: what was done, the opaque ids it concerns, how it ended, and an error's class. Never a value, URL or name. */
export type CredentialsLogEntry =
  | {
      readonly op: 'request';
      readonly item: string;
      readonly outcome: RequestOutcome;
    }
  | {
      readonly op: 'socket';
      readonly item: string;
      readonly outcome: SocketOutcome;
    }
  | {
      readonly op: 'listener';
      /** The listener's name, or for a failed restart the item whose listeners it was. */
      readonly listener?: string;
      readonly item?: string;
      readonly outcome: ListenerOutcome;
      readonly error?: string;
    }
  | {
      readonly op: 'fetch';
      readonly outcome: 'unexpected';
      readonly error: string;
    }
  | {
      readonly op: 'changes';
      readonly outcome: 'unavailable';
      readonly error: string;
    };

/** The methods a request with a credential can use. */
export type HttpMethod = 'GET' | 'HEAD' | 'POST' | 'PUT' | 'PATCH' | 'DELETE';

/** A request a script makes with a credential. */
export type HttpRequest = {
  readonly credential: Credential;
  /** An https URL on one of the item's pinned hosts (or, on first use, the host it pins). */
  readonly url: string;
  /** GET unless given; POST when `json` or `body` is given and this isn't. */
  readonly method?: HttpMethod;
  readonly headers?: Readonly<Record<string, string>>;
  /** Sent as JSON, with `content-type: application/json`. */
  readonly json?: unknown;
  /** Sent as is. */
  readonly body?: string;
};

/** What a host answered: the status, its headers and its body (parsed when JSON), with secrets masked. */
export type HttpAnswer = {
  readonly status: number;
  readonly headers: Readonly<Record<string, string>>;
  readonly body: unknown;
};

/** A socket a script opens with a credential, for the length of its run. */
export type SocketRequest = {
  readonly credential: Credential;
  /** A wss URL on one of the item's pinned hosts. */
  readonly url: string;
  readonly headers?: Readonly<Record<string, string>>;
};

/** What a script's socket gives: each message (parsed when JSON, secrets masked), then how it closed. */
export type Frame =
  | { readonly kind: 'message'; readonly data: unknown }
  | { readonly kind: 'closed'; readonly code: number; readonly reason: string };

/** A script's open socket. */
export type Connection = {
  /** Sends text on the socket; throws when it couldn't be sent. */
  readonly send: (text: string) => Promise<void>;
  readonly close: () => Promise<void>;
  readonly frames: AsyncIterable<Frame>;
};

/** A refusal this side can tell the agent about, and whether trying again could help. */
export type Refused = {
  readonly kind: 'refused';
  readonly why: string;
  /** True when it will refuse again however often it is asked (no access, wrong host). */
  readonly lasting: boolean;
  readonly retryAfterMs?: number;
};

/** Refusals that waiting can fix. */
const passing: readonly Refusal[] = [
  'rate_limited',
  'version_conflict',
  'vault_busy',
  'vault_unavailable',
  'unreachable',
];

/** What the agent is told when the vault refuses a credential: never anything the vault sent but its code. */
export const refusalText = (
  code: Refusal,
  name: string,
  retryAfterMs?: number
): string =>
  match(code)
    .with('unauthorized', () => 'the vault refused your Macro key')
    .with(
      'invalid_agent',
      () => "the vault doesn't admit you as an agent of your team"
    )
    .with(
      'invalid_session_attribution',
      () => "the vault refused this run's id: a bug in the agent"
    )
    .with(
      'not_found',
      () =>
        `no secret "${name}" in your team's vault, or secrets aren't turned on for this team`
    )
    .with(
      'not_granted',
      () =>
        `you have no access to "${name}": ask your owner for it with requestSecretAccess`
    )
    .with(
      'pending',
      () => `access to "${name}" is waiting on your owner's approval`
    )
    .with(
      'forbidden',
      () =>
        `"${name}" is pinned to other hosts or another scheme, and only a person can change that`
    )
    .with(
      'invalid_request',
      () =>
        `the vault refused to use "${name}" this way (a bad host or header name?)`
    )
    .with(
      'unsupported_kind',
      () => `"${name}" can't be used: only logins and API credentials can`
    )
    .with(
      'credential_use_required',
      () => `"${name}" isn't pinned to any host yet`
    )
    .with('field_not_set', () => `"${name}" has no value in that field`)
    .with(
      'rate_limited',
      () =>
        `"${name}" was fetched too often: try again ${retryAfterMs === undefined ? 'later' : `in about ${Math.max(1, Math.ceil(retryAfterMs / 60_000))} min`}`
    )
    .with(
      'version_conflict',
      () => `"${name}" changed while it was fetched: try again`
    )
    .with('vault_busy', () => 'the vault is busy: try again in a minute')
    .with(
      'vault_unavailable',
      () => 'the vault is unavailable right now: try again later'
    )
    .with(
      'vault_not_provisioned',
      () =>
        "your team's vault isn't set up yet: ask your owner to set it up, retrying won't help"
    )
    .with(
      'vault_setting_up',
      () => "your team's vault is being set up: try again in a minute"
    )
    .with(
      'vault_setup_failed',
      () =>
        "your team's vault couldn't be set up: tell your owner, retrying won't help"
    )
    .with(
      'vault_needs_recovery',
      () =>
        "your team's vault needs repair: tell your owner, retrying won't help"
    )
    .with(
      'unexpected',
      () => "the vault answered in a way this agent doesn't understand"
    )
    .with('unreachable', () => "the vault couldn't be reached")
    .exhaustive();

/** The vault's selector for a field of an item of `kind`, or undefined if it has none. */
export const selectorOf = (
  kind: ItemKind,
  field: CredentialField
): Selector | undefined =>
  match({ kind, field })
    .with({ kind: 'login', field: 'username' }, () => ({
      kind: 'login' as const,
      field: 'username' as const,
    }))
    .with({ kind: 'login', field: 'password' }, () => ({
      kind: 'login' as const,
      field: 'password' as const,
    }))
    .with({ kind: 'api', field: 'key' }, () => ({
      kind: 'api' as const,
      field: 'key' as const,
    }))
    .with({ kind: 'api', field: 'secret' }, () => ({
      kind: 'api' as const,
      field: 'secret' as const,
    }))
    .otherwise(() => undefined);

/** A value at a dotted path in parsed JSON (`payload.event.type`), or undefined. */
export const valueAt = (value: unknown, path: string): unknown =>
  path
    .split('.')
    .reduce<unknown>(
      (at, key) =>
        typeof at === 'object' && at !== null && key in at
          ? Object.entries(at).find(([name]) => name === key)?.[1]
          : undefined,
      value
    );

/** Text parsed as JSON, or undefined if it isn't. */
export const parsedJson = (text: string): unknown => {
  try {
    return JSON.parse(text);
  } catch {
    return undefined;
  }
};

/** An endless queue read as an async iterable, which ends once `end` is called and what was pushed is read. */
export const queue = <Item>() => {
  const items: Item[] = [];
  let ended = false;
  let wake: (() => void) | undefined;
  const iterable: AsyncIterable<Item> = {
    [Symbol.asyncIterator]: () => ({
      next: async (): Promise<IteratorResult<Item>> => {
        while (items.length === 0 && !ended)
          await new Promise<void>((resolve) => {
            wake = resolve;
          });
        const [item] = items.splice(0, 1);
        return item === undefined
          ? { done: true, value: undefined }
          : { done: false, value: item };
      },
    }),
  };
  return {
    push: (item: Item): void => {
      items.push(item);
      wake?.();
    },
    end: (): void => {
      ended = true;
      wake?.();
    },
    iterable,
  };
};

type Cached = {
  readonly itemId: string;
  readonly value: string;
  readonly use: CredentialUse;
  readonly at: Temporal.Instant;
};

/** A value ready to send, with its pinned use. */
type Held = {
  readonly kind: 'held';
  readonly value: string;
  readonly use: CredentialUse;
  readonly cache: 'hit' | 'miss';
  readonly firstBind: boolean;
};

/** How a request with a credential ended, as its span and log line say. */
type RequestOutcome =
  | 'bad_url'
  | 'refused'
  | 'unreachable'
  | 'redirected'
  | 'sent';

/** How opening a script's or a listener's socket ended. */
type SocketOutcome = 'refused' | 'open' | 'closed';

export const runtime = (ports: RuntimePorts) => {
  const cache = new Map<string, Cached>();

  const keyOf = (item: CredentialItem, selector: Selector): string =>
    `${item.teamId}/${item.itemId}/${selector.kind}.${selector.field}`;

  /** Forgets every field of an item: its value changed, or using it was refused. */
  const drop = (itemId: string): void => {
    for (const [key, cached] of cache)
      if (cached.itemId === itemId) cache.delete(key);
  };

  const fresh = (cached: Cached): boolean =>
    ports.clock.now().since(cached.at).total('milliseconds') < cacheMs;

  const refused = (
    item: CredentialItem,
    why: string,
    lasting: boolean,
    retryAfterMs?: number
  ): Refused => {
    drop(item.itemId);
    return {
      kind: 'refused',
      why,
      lasting,
      ...(retryAfterMs === undefined ? {} : { retryAfterMs }),
    };
  };

  /**
   * The value of a credential for a request to `host`: from the cache while
   * fresh, else fetched. An item not yet pinned is pinned to `host` on this
   * first use. The host is checked against the pin before anything is sent.
   */
  const hold = async (
    credential: Credential,
    host: string,
    wake: string | undefined
  ): Promise<Held | Refused> => {
    // A value cached from here on is dropped as soon as the vault says its
    // item changed; asked on every use, so a feed that failed to open is
    // tried again.
    ports.follow(drop);
    const { item, field } = credential;
    const selector = selectorOf(item.kind, field);
    if (selector === undefined)
      return refused(
        item,
        `"${item.name}" has no ${field}: only a login's username or password, or an API credential's key or secret, can be used`,
        true
      );
    const known = item.credentialUse;
    if (known !== undefined && known !== null) {
      const off = offPin(host, known);
      if (off !== undefined) return refused(item, off, true);
    }

    const key = keyOf(item, selector);
    const cached = cache.get(key);
    if (cached !== undefined && fresh(cached)) {
      const off = offPin(host, cached.use);
      if (off !== undefined) return refused(item, off, true);
      return {
        kind: 'held',
        value: cached.value,
        use: cached.use,
        cache: 'hit',
        firstBind: false,
      };
    }
    cache.delete(key);

    const firstUse: CredentialUse = {
      hosts: [host],
      scheme: credential.scheme ?? 'bearer',
    };
    const ask = (use?: CredentialUse) =>
      ports.fetchCredential({
        teamId: item.teamId,
        itemId: item.itemId,
        selector,
        ...(use === undefined ? {} : { use }),
        ...(wake === undefined ? {} : { wake }),
      });
    // A hit that says the item is unpinned pins it now; otherwise ask without
    // a use, and pin only when the vault says it has none.
    let firstBind = known === null;
    let answer = await ask(firstBind ? firstUse : undefined);
    if (
      answer.kind === 'refused' &&
      answer.code === 'credential_use_required'
    ) {
      firstBind = true;
      answer = await ask(firstUse);
    }
    if (answer.kind === 'refused')
      return refused(
        item,
        refusalText(answer.code, item.name, answer.retryAfterMs),
        !passing.includes(answer.code),
        answer.retryAfterMs
      );

    const off = offPin(host, answer.use);
    if (off !== undefined) return refused(item, off, true);
    cache.set(key, {
      itemId: item.itemId,
      value: answer.value,
      use: answer.use,
      at: ports.clock.now(),
    });
    return {
      kind: 'held',
      value: answer.value,
      use: answer.use,
      cache: 'miss',
      firstBind,
    };
  };

  /**
   * A request with the credential, as the host answered it, unmasked: only
   * for this process's own use (a listener reads its socket's URL from it).
   * What a script gets is `request`, masked.
   */
  const requestRaw = (
    input: HttpRequest,
    { wake, parent }: Origin = {}
  ): Promise<
    | {
        readonly kind: 'answered';
        readonly response: Response;
        readonly text: string;
        readonly value: string;
      }
    | Refused
  > =>
    ports.trace(
      'credentials.request',
      async (span) => {
        const { item } = input.credential;
        span.set('credentials.team_id', item.teamId);
        span.set('credentials.item_id', item.itemId);
        const outcome = (name: RequestOutcome) => {
          span.set('credentials.outcome', name);
          ports.log({ op: 'request', item: item.itemId, outcome: name });
        };

        const aimed = target(input.url, 'https:');
        if (aimed.kind === 'refused') {
          outcome('bad_url');
          return refused(item, aimed.why, true);
        }
        span.set('credentials.host', aimed.host);
        const held = await hold(input.credential, aimed.host, wake);
        if (held.kind === 'refused') {
          outcome('refused');
          span.fail?.('credential_refused');
          return held;
        }
        span.set('credentials.cache', held.cache);
        span.set('credentials.first_bind', held.firstBind);

        const hasBody = input.json !== undefined || input.body !== undefined;
        const method: HttpMethod = input.method ?? (hasBody ? 'POST' : 'GET');
        span.set('credentials.method', method);
        const headers = withCredential(
          input.headers ?? {},
          held.use.scheme,
          held.value
        );
        if (input.json !== undefined)
          headers.set('content-type', 'application/json');
        const body =
          input.json !== undefined ? JSON.stringify(input.json) : input.body;

        const response = await ports
          .send(
            new Request(aimed.url.href, {
              method,
              headers,
              ...(body === undefined ? {} : { body }),
              // A redirect could take the value to another host.
              redirect: 'manual',
              signal: AbortSignal.timeout(limits.timeoutMs),
            })
          )
          // Its error class goes on the span: the message could quote the URL.
          .catch((error: unknown) => {
            span.set('credentials.error', errorClass(error));
            return undefined;
          });
        if (response === undefined) {
          outcome('unreachable');
          span.fail?.('credential_host_unreachable');
          return refused(item, `${aimed.host} couldn't be reached`, false);
        }
        span.set('credentials.status', response.status);
        if (response.status >= 300 && response.status < 400) {
          await response.body?.cancel();
          outcome('redirected');
          span.fail?.('credential_redirect_refused');
          return refused(
            item,
            `${aimed.host} answered with a redirect (${response.status}); a credential never follows one: call the final URL itself`,
            true
          );
        }
        // The host no longer takes the value: fetch it again next time.
        if (response.status === 401) drop(item.itemId);
        const bytes = new Uint8Array(await response.arrayBuffer());
        const text = new TextDecoder().decode(
          bytes.subarray(0, limits.mostBodyBytes)
        );
        outcome('sent');
        return { kind: 'answered', response, text, value: held.value };
      },
      parent
    );

  /** A request with the credential, as a script gets it: no value, secrets masked. */
  const request = async (
    input: HttpRequest,
    origin: Origin = {}
  ): Promise<HttpAnswer> => {
    const answered = await requestRaw(input, origin);
    if (answered.kind === 'refused') throw new Error(answered.why);
    const { response, text, value } = answered;
    const body = maskedBody(
      text,
      response.headers.get('content-type') ?? '',
      value
    );
    const headers = maskedHeaders(response.headers, value);
    return {
      status: response.status,
      headers: headers.headers,
      body: body.body,
    };
  };

  /** A socket's message as a script or a wake gets it: the value scrubbed, secrets masked, parsed when JSON. */
  const maskedMessage = (text: string, value: string | undefined): unknown => {
    const clean = value === undefined ? text : scrubbed(text, value);
    const parsed = parsedJson(clean);
    return parsed === undefined
      ? maskSecrets(clean).value
      : maskSecretsIn(parsed).value;
  };

  /**
   * Opens a socket with the credential on its upgrade, to a pinned wss host,
   * and waits until it is open. Its messages come back masked.
   */
  const openWith = async (
    input: SocketRequest,
    { wake, parent }: Origin = {}
  ): Promise<
    | {
        readonly kind: 'open';
        readonly socket: RawSocket;
        readonly value: string;
      }
    | Refused
  > =>
    ports.trace(
      'credentials.socket',
      async (span) => {
        const { item } = input.credential;
        span.set('credentials.team_id', item.teamId);
        span.set('credentials.item_id', item.itemId);
        const aimed = target(input.url, 'wss:');
        if (aimed.kind === 'refused') return refused(item, aimed.why, true);
        span.set('credentials.host', aimed.host);
        const held = await hold(input.credential, aimed.host, wake);
        if (held.kind === 'refused') {
          span.fail?.('credential_refused');
          ports.log({ op: 'socket', item: item.itemId, outcome: 'refused' });
          return held;
        }
        span.set('credentials.cache', held.cache);
        const socket = ports.openSocket(
          aimed.url.href,
          withCredential(input.headers ?? {}, held.use.scheme, held.value)
        );
        const opened = await opening(socket);
        const ended: SocketOutcome = opened ? 'open' : 'closed';
        span.set('credentials.outcome', ended);
        ports.log({ op: 'socket', item: item.itemId, outcome: ended });
        if (!opened)
          return refused(
            item,
            `${aimed.host} closed the socket as it opened`,
            false
          );
        return { kind: 'open', socket, value: held.value };
      },
      parent
    );

  /** A script's socket: open, then its frames masked. */
  const connect = async (
    input: SocketRequest,
    origin: Origin = {}
  ): Promise<Connection> => {
    const opened = await openWith(input, origin);
    if (opened.kind === 'refused') throw new Error(opened.why);
    const { socket, value } = opened;
    const frames = async function* (): AsyncIterable<Frame> {
      for await (const event of socket.events) {
        if (event.kind === 'message')
          yield { kind: 'message', data: maskedMessage(event.text, value) };
        if (event.kind === 'closed') {
          yield { kind: 'closed', code: event.code, reason: event.reason };
          return;
        }
      }
    };
    return {
      send: async (text) => socket.send(text),
      close: async () => socket.close(),
      frames: frames(),
    };
  };

  return { request, requestRaw, connect, openWith, maskedMessage, drop };
};

export type Runtime = ReturnType<typeof runtime>;

/** Waits for a socket's first event: true once it is open, false if it closed first. */
const opening = async (socket: RawSocket): Promise<boolean> => {
  const iterator = socket.events[Symbol.asyncIterator]();
  const first = await iterator.next();
  return !first.done && first.value.kind === 'open';
};
