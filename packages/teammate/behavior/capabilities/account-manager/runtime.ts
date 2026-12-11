/**
 * Agent-side account manager runtime: requests, inspects, approves, accepts,
 * revokes, and proxies Macro SDK calls for managed accounts.
 *
 * The process holds no managed-account token. Macro lets this agent's own
 * account act for a person through an active grant: the proxy sends the
 * agent's own user API key plus `x-macro-account-manager-grant: <grant id>`.
 * Readiness is what Macro says (the grant is active and this agent is its
 * manager), remembered in memory only as a `person → grantId` cache that
 * `status`, `request`, `approve` and `claim` fill and a confirmed end clears.
 *
 * The agent's key never reaches a script: the proxy drops any key or grant
 * header a script sends, and scrubs the key from response headers, non-binary
 * bodies, and errors.
 *
 * All per-person grant operations (`request`, `status`, `approve`, `claim`,
 * `decline`, `revoke`, and 401 verification) are serialized per person so
 * concurrent operations cannot clobber a newer cache entry.
 */
import { match } from 'ts-pattern';
import type { Trace, TraceSpan } from '../../agent/trace.ts';
import type { Hosts } from '../../context/addresses.ts';
import { errorClass } from '../../context/log.ts';
import {
  accountManagerGrantHeader,
  credentialDeliveryHeader,
  isAccountManagerTokenClaim,
  keyHeader,
  relayRefusalHeader,
} from '../../context/relay.ts';
import { maskSecrets } from '../../redaction/index.ts';
import {
  expiredHeader,
  missingGrantHeader,
  revokedHeader,
  scopeRefusalHeader,
} from './config.ts';
import {
  type AccountManagerScope,
  AccountManagerScopeSchema,
  checkPerson,
  checkTarget,
  type GrantRole,
  type GrantStatus,
  type GrantTarget,
  type ManagedAccountGrant,
  type ManagedAccountSummary,
  type RevokedGrant,
} from './wire.ts';

/** Snapshot of a grant read from Macro's account-managers API. */
export type GrantSnapshot = {
  readonly id: string;
  readonly managedUserId: string;
  readonly managerUserId: string;
  readonly status: GrantStatus;
  readonly requestedBy: GrantRole;
  readonly createdAt: string;
  readonly expiresAt: string | null;
  /** When the grant became active ("active since"). */
  readonly claimedAt: string | null;
  readonly lastUsedAt: string | null;
  readonly scopes: readonly AccountManagerScope[];
};

/** Thin backend port over `@macro-inc/sdk`'s `macro.accountManagers`. */
export type AccountManagerBackend = {
  /** This agent's own Macro user id. */
  readonly me: () => Promise<string>;
  /** Asks to manage `person`; without `scopes`, Macro's default (everything but `mail_send`). */
  readonly askToManage: (
    person: string,
    scopes?: readonly AccountManagerScope[]
  ) => Promise<GrantSnapshot>;
  readonly between: (person: string) => Promise<GrantSnapshot | undefined>;
  readonly byId: (grantId: string) => Promise<GrantSnapshot | undefined>;
  /** Approves a person's request: the grant is active at once. */
  readonly approve: (grantId: string) => Promise<void>;
  readonly decline: (grantId: string) => Promise<void>;
  /** Activates a legacy grant approved before approval activated grants (`approved`). */
  readonly accept: (grantId: string) => Promise<void>;
  readonly revoke: (grantId: string) => Promise<'revoked' | 'already_ended'>;
};

/** One line in the account-manager log: opaque ids and outcomes only, never a key. */
export type AccountManagerLogEntry = {
  readonly op:
    | 'cleanup'
    | 'request'
    | 'status'
    | 'approve'
    | 'claim'
    | 'decline'
    | 'revoke'
    | 'proxy';
  readonly person?: string;
  readonly grantId?: string;
  readonly service?: string;
  readonly status?: GrantStatus;
  readonly outcome: string;
  readonly error?: string;
};

/**
 * Headers dropped before forwarding a managed-account request upstream
 * (mirrors `relay.ts`): a script's key or grant header never goes on, only
 * the agent's own key and the grant this process resolved.
 */
const droppedHeaders = new Set([
  keyHeader,
  accountManagerGrantHeader,
  'authorization',
  'cookie',
  'host',
  'connection',
  'upgrade',
  'keep-alive',
  'proxy-authorization',
  'transfer-encoding',
  'content-length',
  credentialDeliveryHeader,
]);
const botHeaderPrefix = 'x-macro-bot-';
/**
 * Transport headers stripped when re-wrapping upstream responses: `fetch()`
 * decompresses bodies transparently, so keeping `content-encoding` would cause
 * double-decompression (`ZlibError`) in clients, and body scrubbing changes length.
 */
const strippedResponseHeaders = new Set([
  'content-encoding',
  'content-length',
  'transfer-encoding',
]);
const keyReplacement = '…[redacted MACRO_API_KEY]';
/** ASCII-only mask for HTTP header values, which Fetch `Headers` restricts to ByteString (<= 0xFF). */
const headerKeyReplacement = '[redacted MACRO_API_KEY]';
/** Matches Macro user API keys (`mak_` + 16+ hex/token chars), even without a secret label. */
const macroApiKeyPattern = /\bmak_[A-Za-z0-9_-]{16,}\b/g;

/** Replaces literal `key` (if given) and any `mak_...` key shape in `text`. */
export const scrubToken = (
  text: string,
  key?: string,
  replacement: string = keyReplacement
): string => {
  const withoutKnown =
    key === undefined || key === '' ? text : text.split(key).join(replacement);
  return withoutKnown.replace(macroApiKeyPattern, replacement);
};

/** Scrubs a known key, unlabelled `mak_` keys, and general secret shapes from error text. */
export const scrubErrorText = (text: string, key?: string): string =>
  maskSecrets(scrubToken(text, key)).value;

/** Whether a content-type is opaque binary that should stream untouched (headers are still scrubbed). */
const isBinaryContentType = (contentType: string): boolean => {
  const media = contentType.split(';', 1)[0]?.trim().toLowerCase() ?? '';
  if (media === '') return false;
  if (
    media === 'image/svg+xml' ||
    media.endsWith('+xml') ||
    media.endsWith('+json')
  )
    return false;
  return (
    media.startsWith('image/') ||
    media.startsWith('audio/') ||
    media.startsWith('video/') ||
    media.startsWith('font/') ||
    media === 'application/octet-stream' ||
    media === 'application/pdf' ||
    media === 'application/zip' ||
    media === 'application/gzip' ||
    media === 'application/wasm'
  );
};

/** Copies upstream response headers without transport framing headers and scrubs any key echoes. */
const scrubbedResponseHeaders = (upstream: Headers, key: string): Headers => {
  const out = new Headers();
  for (const [name, value] of upstream) {
    if (strippedResponseHeaders.has(name.toLowerCase())) continue;
    out.append(name, scrubToken(value, key, headerKeyReplacement));
  }
  return out;
};

/** Whether a grant status is terminal: the grant no longer lets this agent act. */
const isTerminal = (status: GrantStatus): boolean =>
  status === 'declined' || status === 'revoked' || status === 'expired';

/**
 * Active access that expired (30 days from approval, or a week unused). Unlike
 * a revocation it isn't over: once the person renews it, the same grant works
 * again.
 */
const isLapsedAccess = (grant: GrantSnapshot): boolean =>
  grant.status === 'expired' && grant.claimedAt !== null;

/** What the person does to bring lapsed access back. */
const renewHint = (person: string): string =>
  `Ask ${person} to renew it in Macro (Settings → Account Managers, or Renew on the account manager card in your DM); your access works again once they do. Access lasts 30 days from approval and stops after a week unused.`;

/** Whether any path segment could climb out of the target service's own base URL. */
const hasPathTraversal = (segments: readonly string[]): boolean =>
  segments.some(
    (segment) => /^(\.|%2e)+$/i.test(segment) || /%2f|%5c/i.test(segment)
  );

const toView = (grant: GrantSnapshot, ready: boolean): ManagedAccountGrant => ({
  grantId: grant.id,
  person: checkPerson(grant.managedUserId),
  manager: checkPerson(grant.managerUserId),
  status: grant.status,
  requestedBy: grant.requestedBy,
  createdAt: grant.createdAt,
  expiresAt: grant.expiresAt,
  claimedAt: grant.claimedAt,
  lastUsedAt: grant.lastUsedAt,
  scopes: [...grant.scopes],
  ready,
  accessExpired: isLapsedAccess(grant),
});

/** The scopes a refused request needed, from Macro's scope-refusal header; empty when the header is absent or names none we know. */
const refusedScopes = (upstream: Response): readonly AccountManagerScope[] => {
  if (upstream.status !== 403) return [];
  const header = upstream.headers.get(scopeRefusalHeader);
  if (header === null) return [];
  return header.split(',').flatMap((name) => {
    const parsed = AccountManagerScopeSchema.safeParse(name.trim());
    return parsed.success ? [parsed.data] : [];
  });
};

/** What the agent reads when a managed call needs a scope the person hasn't granted. */
const scopeRefusalMessage = (
  person: string,
  needed: readonly AccountManagerScope[]
): string => {
  const names = needed.map((scope) => `\`${scope}\``).join(' or ');
  return `This needs the ${names} scope, which ${person} hasn't granted you. Ask them to add it in Settings → Account Managers, or request it with requestAccountAccess({ person: '${person}', scopes: [...] }), listing every scope you need: the new grant replaces the current one once they approve.`;
};

const safeError = (error: unknown, key?: string): Error => {
  const raw = error instanceof Error ? error.message : String(error);
  return new Error(scrubErrorText(raw, key));
};

/** One managed account this process knows is active: ids only. */
type Active = {
  readonly grantId: string;
  readonly claimedAt: string | null;
};

export type AccountManagerRuntime = {
  readonly request: (
    person: string,
    scopes?: readonly AccountManagerScope[],
    parent?: string
  ) => Promise<ManagedAccountGrant>;
  readonly status: (
    target: GrantTarget,
    parent?: string
  ) => Promise<ManagedAccountGrant | null>;
  readonly list: () => Promise<readonly ManagedAccountSummary[]>;
  /** Whether Macro lets this agent act for `person` now (an active grant it manages). */
  readonly ready: (person: string) => Promise<boolean>;
  readonly approve: (
    target: GrantTarget,
    parent?: string
  ) => Promise<ManagedAccountGrant>;
  readonly claim: (
    target: GrantTarget,
    parent?: string
  ) => Promise<ManagedAccountGrant>;
  readonly decline: (
    target: GrantTarget,
    parent?: string
  ) => Promise<ManagedAccountGrant>;
  readonly revoke: (
    target: GrantTarget,
    parent?: string
  ) => Promise<RevokedGrant>;
  /** Proxies a Macro SDK HTTP request for `person` with the agent's own key and the grant id. */
  readonly proxy: (input: {
    readonly person: string;
    readonly service: string;
    readonly rest: readonly string[];
    readonly search: string;
    readonly request: Request;
  }) => Promise<Response>;
};

export const accountManagerRuntime = ({
  backend,
  apiKey,
  hosts,
  send,
  trace,
  log,
}: {
  readonly backend: AccountManagerBackend;
  /** The agent's own Macro user API key, read in the agent's process only. */
  readonly apiKey: () => Promise<string>;
  readonly hosts: () => Promise<Hosts>;
  readonly send: (request: Request) => Promise<Response>;
  readonly trace: Trace;
  readonly log: (entry: AccountManagerLogEntry) => void;
}): AccountManagerRuntime => {
  // Per-person async queue so grant reads, writes, and 401 verification never
  // race to overwrite or clear a newer cache entry.
  const personLocks = new Map<string, Promise<unknown>>();
  const withPersonLock = <Value>(
    person: string,
    work: () => Promise<Value>
  ): Promise<Value> => {
    const previous = personLocks.get(person) ?? Promise.resolve();
    const next = previous.catch(() => undefined).then(work);
    const tail = next.then(
      () => undefined,
      () => undefined
    );
    personLocks.set(person, tail);
    void tail.then(() => {
      if (personLocks.get(person) === tail) personLocks.delete(person);
    });
    return next;
  };

  let self: Promise<string> | undefined;
  const me = (): Promise<string> => {
    self ??= backend.me().catch((error: unknown) => {
      self = undefined;
      throw error;
    });
    return self;
  };

  /** Person → the active grant this agent manages them by, as Macro last said. */
  const active = new Map<string, Active>();

  const forget = (person: string, onlyGrantId?: string): boolean => {
    const current = active.get(person);
    if (current === undefined) return false;
    if (onlyGrantId !== undefined && current.grantId !== onlyGrantId)
      return false;
    active.delete(person);
    return true;
  };

  const personOfCached = (grantId: string): string | undefined => {
    for (const [person, entry] of active)
      if (entry.grantId === grantId) return person;
    return undefined;
  };

  /** Syncs the cache with a grant snapshot; true when the grant lets this agent act now. */
  const readyFor = async (grant: GrantSnapshot): Promise<boolean> => {
    if (isTerminal(grant.status)) {
      forget(grant.managedUserId, grant.id);
      return false;
    }
    if (grant.status !== 'active') return false;
    if (grant.managerUserId !== (await me())) return false;
    active.set(grant.managedUserId, {
      grantId: grant.id,
      claimedAt: grant.claimedAt,
    });
    return true;
  };

  /** The active grant for `person`: from the cache, else from Macro. */
  const grantFor = async (person: string): Promise<Active | undefined> => {
    const cached = active.get(person);
    if (cached !== undefined) return cached;
    return withPersonLock(person, async () => {
      const grant = await backend.between(person);
      if (grant === undefined) return undefined;
      return (await readyFor(grant)) ? active.get(person) : undefined;
    });
  };

  /** Runs `work` under the lock of the person addressed by `target`, re-reading the grant inside the lock. */
  const withTargetLocked = async <Value>(
    target: GrantTarget,
    work: (
      checked:
        | { readonly person: ReturnType<typeof checkPerson> }
        | { readonly grantId: string },
      grant: GrantSnapshot | undefined
    ) => Promise<Value>
  ): Promise<Value> => {
    const checked = checkTarget(target);
    if ('person' in checked)
      return withPersonLock(checked.person, async () => {
        const grant = await backend.between(checked.person);
        return work(checked, grant);
      });
    const initial = await backend.byId(checked.grantId);
    const person = initial?.managedUserId ?? personOfCached(checked.grantId);
    if (person === undefined) return work(checked, undefined);
    return withPersonLock(person, async () => {
      // Re-read inside the person lock so decisions use post-lock state.
      const fresh = await backend.byId(checked.grantId);
      return work(checked, fresh);
    });
  };

  /** Re-reads a grant after a change, falling back to what the change implies. */
  const refreshed = async (
    grant: GrantSnapshot,
    implied: GrantStatus
  ): Promise<GrantSnapshot> =>
    (await backend.byId(grant.id).catch(() => undefined)) ?? {
      ...grant,
      status: implied,
    };

  /** Turns an active grant into a ready view, refusing one this agent doesn't manage. */
  const readyView = async (
    grant: GrantSnapshot,
    op: 'approve' | 'claim',
    outcome: string
  ): Promise<ManagedAccountGrant> => {
    if (!(await readyFor(grant)))
      throw new Error(
        `grant ${grant.id} is ${grant.status}, but it doesn't let you act for ${grant.managedUserId}`
      );
    log({
      op,
      person: grant.managedUserId,
      grantId: grant.id,
      status: grant.status,
      outcome,
    });
    return toView(grant, true);
  };

  /** Activates a legacy `approved` grant (`accept`) and returns it ready. */
  const acceptLocked = async (
    grant: GrantSnapshot,
    op: 'approve' | 'claim'
  ): Promise<ManagedAccountGrant> => {
    try {
      await backend.accept(grant.id);
    } catch (error) {
      log({
        op,
        person: grant.managedUserId,
        grantId: grant.id,
        outcome: 'accept_failed',
        error: errorClass(error),
      });
      throw safeError(error);
    }
    return readyView(await refreshed(grant, 'active'), op, 'accepted');
  };

  const request = (
    person: string,
    scopes?: readonly AccountManagerScope[],
    parent?: string
  ): Promise<ManagedAccountGrant> =>
    trace(
      'account_manager.request',
      async (span) => {
        const checked = checkPerson(person);
        return withPersonLock(checked, async () => {
          try {
            const grant = await backend.askToManage(checked, scopes);
            const ready = await readyFor(grant);
            span.set('account_manager.grant_id', grant.id);
            span.set('account_manager.status', grant.status);
            span.set('account_manager.ready', ready);
            log({
              op: 'request',
              person: grant.managedUserId,
              grantId: grant.id,
              status: grant.status,
              outcome: ready ? 'already_active' : grant.status,
            });
            return toView(grant, ready);
          } catch (error) {
            log({
              op: 'request',
              person: checked,
              outcome: 'failed',
              error: errorClass(error),
            });
            throw safeError(error);
          }
        });
      },
      parent
    );

  const status = (
    target: GrantTarget,
    parent?: string
  ): Promise<ManagedAccountGrant | null> =>
    trace(
      'account_manager.status',
      async (span) => {
        try {
          return await withTargetLocked(target, async (checked, grant) => {
            if (grant === undefined) {
              if ('person' in checked) forget(checked.person);
              else {
                const person = personOfCached(checked.grantId);
                if (person !== undefined) forget(person, checked.grantId);
              }
              span.set('account_manager.status', 'none');
              return null;
            }
            const ready = await readyFor(grant);
            span.set('account_manager.grant_id', grant.id);
            span.set('account_manager.status', grant.status);
            span.set('account_manager.ready', ready);
            return toView(grant, ready);
          });
        } catch (error) {
          const checked = checkTarget(target);
          log({
            op: 'status',
            ...('person' in checked
              ? { person: checked.person }
              : { grantId: checked.grantId }),
            outcome: 'failed',
            error: errorClass(error),
          });
          throw safeError(error);
        }
      },
      parent
    );

  const approve = (
    target: GrantTarget,
    parent?: string
  ): Promise<ManagedAccountGrant> =>
    trace(
      'account_manager.approve',
      async (span) =>
        withTargetLocked(target, async (_checked, grant) => {
          if (grant === undefined)
            throw new Error('no account-manager request found');
          span.set('account_manager.grant_id', grant.id);
          return match(grant.status)
            .with('pending', async () => {
              if (grant.requestedBy !== 'managed')
                throw new Error(
                  `waiting for ${grant.managedUserId} to approve your request (grant ${grant.id}); you cannot approve your own request`
                );
              try {
                await backend.approve(grant.id);
              } catch (error) {
                log({
                  op: 'approve',
                  person: grant.managedUserId,
                  grantId: grant.id,
                  outcome: 'approve_failed',
                  error: errorClass(error),
                });
                throw safeError(error);
              }
              const approved = await refreshed(grant, 'active');
              // A server from before approval activated grants leaves it `approved`.
              if (approved.status === 'approved')
                return acceptLocked(approved, 'approve');
              return readyView(approved, 'approve', 'approved');
            })
            .with('approved', () => acceptLocked(grant, 'approve'))
            .with('active', () => readyView(grant, 'approve', 'already_active'))
            .with('declined', 'revoked', 'expired', async (ended) => {
              await readyFor(grant);
              throw new Error(
                `this account-manager request for ${grant.managedUserId} is ${ended} and cannot be approved`
              );
            })
            .exhaustive();
        }),
      parent
    );

  const claim = (
    target: GrantTarget,
    parent?: string
  ): Promise<ManagedAccountGrant> =>
    trace(
      'account_manager.claim',
      async (span) =>
        withTargetLocked(target, async (_checked, grant) => {
          if (grant === undefined)
            throw new Error('no account-manager grant found');
          span.set('account_manager.grant_id', grant.id);
          return match(grant.status)
            .with('approved', () => acceptLocked(grant, 'claim'))
            .with('active', () => readyView(grant, 'claim', 'already_active'))
            .with('pending', async () => {
              if (grant.requestedBy === 'managed')
                throw new Error(
                  `${grant.managedUserId} asked you to manage their account (grant ${grant.id}); call approveAccountAccess to approve it`
                );
              throw new Error(
                `waiting for ${grant.managedUserId} to approve your request (grant ${grant.id})`
              );
            })
            .with('declined', 'revoked', 'expired', async (ended) => {
              await readyFor(grant);
              if (isLapsedAccess(grant))
                throw new Error(
                  `your access to ${grant.managedUserId}'s account (grant ${grant.id}) expired. ${renewHint(grant.managedUserId)}`
                );
              throw new Error(
                `this account-manager grant for ${grant.managedUserId} is ${ended} and cannot be used`
              );
            })
            .exhaustive();
        }),
      parent
    );

  const decline = (
    target: GrantTarget,
    parent?: string
  ): Promise<ManagedAccountGrant> =>
    trace(
      'account_manager.decline',
      async (span) =>
        withTargetLocked(target, async (_checked, grant) => {
          if (grant === undefined)
            throw new Error('no account-manager request found');
          span.set('account_manager.grant_id', grant.id);
          if (grant.status !== 'pending')
            throw new Error(
              `this account-manager request for ${grant.managedUserId} is ${grant.status}, not pending`
            );
          if (grant.requestedBy !== 'managed')
            throw new Error(
              `you sent this request (grant ${grant.id}); use revokeAccountAccess to withdraw it`
            );
          try {
            await backend.decline(grant.id);
            forget(grant.managedUserId, grant.id);
            const declined = await refreshed(grant, 'declined');
            log({
              op: 'decline',
              person: declined.managedUserId,
              grantId: declined.id,
              status: declined.status,
              outcome: 'declined',
            });
            return toView(declined, false);
          } catch (error) {
            log({
              op: 'decline',
              person: grant.managedUserId,
              grantId: grant.id,
              outcome: 'failed',
              error: errorClass(error),
            });
            throw safeError(error);
          }
        }),
      parent
    );

  const revoke = (
    target: GrantTarget,
    parent?: string
  ): Promise<RevokedGrant> =>
    trace(
      'account_manager.revoke',
      async (span) =>
        withTargetLocked(target, async (checked, grant) => {
          const cachedPerson =
            'person' in checked
              ? checked.person
              : personOfCached(checked.grantId);
          const cached =
            cachedPerson === undefined ? undefined : active.get(cachedPerson);
          const local =
            cached !== undefined &&
            ('person' in checked || cached.grantId === checked.grantId)
              ? cached
              : undefined;

          if (grant === undefined && local === undefined)
            throw new Error('no account-manager grant found');

          const person = checkPerson(
            grant?.managedUserId ?? cachedPerson ?? ''
          );
          // When revoking by person, a newer pending grant returned by `between`
          // can shadow an older active grant this process uses: revoke both so
          // active access is never left behind.
          const grantIds: string[] = [];
          if (grant !== undefined) grantIds.push(grant.id);
          if (local !== undefined && !grantIds.includes(local.grantId))
            grantIds.push(local.grantId);

          const primaryGrantId =
            local !== undefined && 'person' in checked
              ? local.grantId
              : (grantIds[0] ?? '');
          span.set('account_manager.grant_id', primaryGrantId);

          try {
            let lastOutcome: 'revoked' | 'already_ended' | 'forgot_local' =
              grant === undefined ? 'forgot_local' : 'revoked';
            for (const id of grantIds) {
              // Macro no longer knows the grant: forget it here only.
              if (grant !== undefined) lastOutcome = await backend.revoke(id);
              forget(person, id);
            }
            log({
              op: 'revoke',
              person,
              grantId: primaryGrantId,
              status: 'revoked',
              outcome: lastOutcome,
            });
            return { person, grantId: primaryGrantId, status: 'revoked' };
          } catch (error) {
            log({
              op: 'revoke',
              person,
              grantId: primaryGrantId,
              outcome: 'failed',
              error: errorClass(error),
            });
            throw safeError(error);
          }
        }),
      parent
    );

  const forwardScrubbed = async (
    incoming: Request,
    upstream: Response,
    key: string
  ): Promise<Response> => {
    const responseHeaders = scrubbedResponseHeaders(upstream.headers, key);
    const isNullBody =
      incoming.method === 'HEAD' ||
      upstream.status === 204 ||
      upstream.status === 205 ||
      upstream.status === 304;
    if (isNullBody)
      return new Response(null, {
        status: upstream.status,
        statusText: upstream.statusText,
        headers: responseHeaders,
      });
    const contentType = upstream.headers.get('content-type') ?? '';
    if (isBinaryContentType(contentType))
      return new Response(upstream.body, {
        status: upstream.status,
        statusText: upstream.statusText,
        headers: responseHeaders,
      });
    const body = scrubToken(await upstream.text(), key);
    return new Response(body, {
      status: upstream.status,
      statusText: upstream.statusText,
      headers: responseHeaders,
    });
  };

  /**
   * Forwards an upstream answer that isn't a 401. A scope refusal leaves the
   * grant and its token alone: the agent reads which scope it lacks and how
   * to get it.
   */
  const answerUpstream = ({
    incoming,
    upstream,
    person,
    grantId,
    key,
    service,
    span,
  }: {
    readonly incoming: Request;
    readonly upstream: Response;
    readonly person: string;
    readonly grantId: string;
    readonly key: string;
    readonly service: string;
    readonly span: TraceSpan;
  }): Promise<Response> | Response => {
    const needed = refusedScopes(upstream);
    if (needed.length === 0) {
      span.set('account_manager.outcome', 'ok');
      return forwardScrubbed(incoming, upstream, key);
    }

    span.set('account_manager.outcome', 'scope_refused');
    span.set('account_manager.scope_refused', needed.join(','));
    log({
      op: 'proxy',
      person,
      grantId,
      service,
      outcome: 'scope_refused',
    });
    return Response.json(
      { message: scopeRefusalMessage(person, needed) },
      { status: 403, headers: { [scopeRefusalHeader]: needed.join(',') } }
    );
  };

  /**
   * Why Macro refused a managed call with 401, checked against the grant under
   * the person's lock: still `active` (an operation-level 401, or a status
   * lookup that failed), `expired` (renewal revives it), or `ended`. Expired
   * and ended grants leave the cache.
   */
  const settleUnauthorized = (
    person: string,
    grantId: string
  ): Promise<'active' | 'expired' | 'ended'> =>
    withPersonLock(person, async () => {
      try {
        const grant = await backend.byId(grantId);
        if (grant !== undefined && grant.status === 'active') return 'active';
        forget(person, grantId);
        if (grant !== undefined && isLapsedAccess(grant)) return 'expired';
        return 'ended';
      } catch {
        // Transient lookup failure: keep the cache; the next call re-checks.
        return 'active';
      }
    });

  const proxy = async ({
    person,
    service,
    rest,
    search,
    request: incoming,
  }: {
    readonly person: string;
    readonly service: string;
    readonly rest: readonly string[];
    readonly search: string;
    readonly request: Request;
  }): Promise<Response> =>
    trace(
      'account_manager.proxy',
      async (span) => {
        const checked = (() => {
          try {
            return checkPerson(person);
          } catch {
            return undefined;
          }
        })();
        if (checked === undefined)
          return Response.json(
            { message: 'invalid managed account user id' },
            { status: 400 }
          );
        if (hasPathTraversal(rest))
          return Response.json(
            { message: 'the relay has no address for that path' },
            { status: 404 }
          );
        if (isAccountManagerTokenClaim(incoming.method, rest))
          return Response.json(
            {
              message:
                'scripts cannot claim an account manager token directly; use the account-manager capability',
            },
            { status: 403, headers: { [relayRefusalHeader]: '1' } }
          );
        const targets = await hosts();
        const found = Object.entries(targets).find(
          ([name]) => name === service
        );
        if (found === undefined || found[1] === undefined)
          return Response.json(
            { message: `no Macro service named ${service}` },
            { status: 404 }
          );
        span.set('account_manager.service', service);
        const resolved = await grantFor(checked).catch(() => undefined);
        if (resolved === undefined) {
          const latest = await backend.between(checked).catch(() => undefined);
          if (latest !== undefined && isLapsedAccess(latest)) {
            span.set('account_manager.outcome', 'expired');
            return Response.json(
              {
                message: `Your access to ${checked}'s Macro account expired. ${renewHint(checked)}`,
              },
              { status: 401, headers: { [expiredHeader]: '1' } }
            );
          }
          span.set('account_manager.outcome', 'no_active_grant');
          return Response.json(
            {
              message: `You have no active account-manager access to ${checked}. Check accountAccessStatus or ask them with requestAccountAccess.`,
            },
            { status: 401, headers: { [missingGrantHeader]: '1' } }
          );
        }
        span.set('account_manager.grant_id', resolved.grantId);
        const key = await apiKey();
        const headers = new Headers();
        for (const [name, value] of incoming.headers)
          if (!droppedHeaders.has(name) && !name.startsWith(botHeaderPrefix))
            headers.set(name, value);
        headers.set(keyHeader, key);
        headers.set(accountManagerGrantHeader, resolved.grantId);
        const hasBody = incoming.method !== 'GET' && incoming.method !== 'HEAD';
        const upstreamUrl = `${found[1].replace(/\/+$/, '')}/${rest.join('/')}${search}`;
        let upstream: Response;
        try {
          upstream = await send(
            new Request(upstreamUrl, {
              method: incoming.method,
              headers,
              body: hasBody ? await incoming.arrayBuffer() : undefined,
              redirect: 'manual',
            })
          );
        } catch (error) {
          span.set('account_manager.outcome', 'unreachable');
          log({
            op: 'proxy',
            person: checked,
            grantId: resolved.grantId,
            service,
            outcome: 'unreachable',
            error: errorClass(error),
          });
          return Response.json(
            {
              message: `Could not reach Macro (${service}) for managed account ${checked}`,
            },
            { status: 502 }
          );
        }
        span.set('http.response.status_code', upstream.status);
        // Re-check the grant before forgetting it on 401: some downstream
        // endpoints return 401 for operation-level authorization even while
        // the grant is still active.
        if (upstream.status === 401) {
          const ended = await settleUnauthorized(checked, resolved.grantId);
          if (ended === 'expired') {
            span.set('account_manager.outcome', 'expired_401');
            log({
              op: 'proxy',
              person: checked,
              grantId: resolved.grantId,
              service,
              outcome: 'expired_401',
            });
            return Response.json(
              {
                message: `Your access to ${checked}'s Macro account expired. ${renewHint(checked)}`,
              },
              { status: 401, headers: { [expiredHeader]: '1' } }
            );
          }
          if (ended === 'ended') {
            span.set('account_manager.outcome', 'ended_401');
            log({
              op: 'proxy',
              person: checked,
              grantId: resolved.grantId,
              service,
              outcome: 'ended_401',
            });
            return Response.json(
              {
                message: `Access to ${checked}'s Macro account was revoked or has ended. Ask them with requestAccountAccess if you still need access.`,
              },
              { status: 401, headers: { [revokedHeader]: '1' } }
            );
          }
          span.set('account_manager.outcome', 'upstream_401');
          log({
            op: 'proxy',
            person: checked,
            grantId: resolved.grantId,
            service,
            outcome: 'upstream_401',
          });
          return forwardScrubbed(incoming, upstream, key);
        }
        return answerUpstream({
          incoming,
          upstream,
          person: checked,
          grantId: resolved.grantId,
          key,
          service,
          span,
        });
      },
      incoming.headers.get('traceparent') ?? undefined
    );

  return {
    request,
    status,
    list: async () =>
      [...active.entries()]
        .map(([person, { grantId, claimedAt }]) => ({
          person: checkPerson(person),
          grantId,
          claimedAt,
        }))
        .sort((left, right) => left.person.localeCompare(right.person)),
    ready: async (person) =>
      (await grantFor(checkPerson(person))) !== undefined,
    approve,
    claim,
    decline,
    revoke,
    proxy,
  };
};
