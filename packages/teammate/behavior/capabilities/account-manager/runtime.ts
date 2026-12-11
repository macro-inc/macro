/**
 * Agent-side account manager runtime: requests, inspects, approves, claims,
 * revokes, and proxies Macro SDK calls for managed accounts.
 *
 * Claimed tokens never leave the agent's own process: they are persisted only
 * in `TokenStore` (`state/run/account-manager/tokens`, hidden from sandboxed
 * children and gitignored), never returned to scripts or the LLM, never logged,
 * and scrubbed from response headers, non-binary proxy responses, and errors.
 *
 * All per-person grant mutations (`request`, `status`, `approve`, `claim`,
 * `decline`, `revoke`, and 401 verification) are serialized per person so
 * concurrent operations cannot clobber or delete a newer token.
 */
import type { Clock } from '@macro-inc/muppet/utilities/time';
import { isoText } from '@macro-inc/muppet/utilities/time';
import { match } from 'ts-pattern';
import type { Trace, TraceSpan } from '../../agent/trace.ts';
import type { Hosts } from '../../context/addresses.ts';
import { errorClass } from '../../context/log.ts';
import {
  credentialDeliveryHeader,
  isAccountManagerTokenClaim,
  keyHeader,
  relayRefusalHeader,
} from '../../context/relay.ts';
import { maskSecrets } from '../../redaction/index.ts';
import {
  expiredHeader,
  missingTokenHeader,
  revokedHeader,
  scopeRefusalHeader,
} from './config.ts';
import type { TokenStore } from './store.ts';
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
  type StoredToken,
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
  readonly claimedAt: string | null;
  readonly lastUsedAt: string | null;
  readonly scopes: readonly AccountManagerScope[];
};

/** Thin backend port over `@macro-inc/sdk`'s `macro.accountManagers`. */
export type AccountManagerBackend = {
  /** Asks to manage `person`; without `scopes`, Macro's default (everything but `mail_send`). */
  readonly askToManage: (
    person: string,
    scopes?: readonly AccountManagerScope[]
  ) => Promise<GrantSnapshot>;
  readonly between: (person: string) => Promise<GrantSnapshot | undefined>;
  readonly byId: (grantId: string) => Promise<GrantSnapshot | undefined>;
  readonly approve: (grantId: string) => Promise<void>;
  readonly decline: (grantId: string) => Promise<void>;
  /** Claims and returns the one-time token directly without a second round-trip. */
  readonly claimToken: (grantId: string) => Promise<string>;
  readonly revoke: (grantId: string) => Promise<'revoked' | 'already_ended'>;
};

/** One line in the account-manager log: opaque ids and outcomes only, never a token. */
export type AccountManagerLogEntry = {
  readonly op:
    | 'request'
    | 'status'
    | 'approve_and_claim'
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

/** Headers dropped before forwarding a managed-account request upstream (mirrors `relay.ts`). */
const droppedHeaders = new Set([
  keyHeader,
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
const tokenReplacement = '…[redacted ACCOUNT_MANAGER_TOKEN]';
/** ASCII-only mask for HTTP header values, which Fetch `Headers` restricts to ByteString (<= 0xFF). */
const headerTokenReplacement = '[redacted ACCOUNT_MANAGER_TOKEN]';
/** Matches Macro user API keys (`mak_` + 16+ hex/token chars), even without a secret label. */
const macroApiKeyPattern = /\bmak_[A-Za-z0-9_-]{16,}\b/g;

/** Replaces literal `token` (if given) and any `mak_...` key shape in `text`. */
export const scrubToken = (
  text: string,
  token?: string,
  replacement: string = tokenReplacement
): string => {
  const withoutKnown =
    token === undefined || token === ''
      ? text
      : text.split(token).join(replacement);
  return withoutKnown.replace(macroApiKeyPattern, replacement);
};

/** Scrubs known tokens, unlabelled `mak_` keys, and general secret shapes from error text. */
export const scrubErrorText = (text: string, token?: string): string =>
  maskSecrets(scrubToken(text, token)).value;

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

/** Copies upstream response headers without transport framing headers and scrubs any token echoes. */
const scrubbedResponseHeaders = (upstream: Headers, token: string): Headers => {
  const out = new Headers();
  for (const [name, value] of upstream) {
    if (strippedResponseHeaders.has(name.toLowerCase())) continue;
    out.append(name, scrubToken(value, token, headerTokenReplacement));
  }
  return out;
};

/** Whether a grant status is terminal and any locally stored token for it is stale. */
const isTerminal = (status: GrantStatus): boolean =>
  status === 'declined' || status === 'revoked' || status === 'expired';

/**
 * Claimed access that expired (30 days from approval, or a week unused). Unlike
 * a revocation it isn't over: once the person renews it, the same token works
 * again, so its stored token is kept.
 */
const isLapsedAccess = (grant: GrantSnapshot): boolean =>
  grant.status === 'expired' && grant.claimedAt !== null;

/** What the person does to bring lapsed access back. */
const renewHint = (person: string): string =>
  `Ask ${person} to renew it in Macro (Settings → Account Managers, or Renew on the account manager card in your DM); the stored token works again once they do. Access lasts 30 days from approval and stops after a week unused.`;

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

const safeError = (error: unknown, token?: string): Error => {
  const raw = error instanceof Error ? error.message : String(error);
  return new Error(scrubErrorText(raw, token));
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
  readonly hasToken: (person: string) => Promise<boolean>;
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
  /** Proxies a Macro SDK HTTP request for `person` using the stored token in this process. */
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
  store,
  hosts,
  send,
  clock,
  trace,
  log,
}: {
  readonly backend: AccountManagerBackend;
  readonly store: TokenStore;
  readonly hosts: () => Promise<Hosts>;
  readonly send: (request: Request) => Promise<Response>;
  readonly clock: Pick<Clock, 'now'>;
  readonly trace: Trace;
  readonly log: (entry: AccountManagerLogEntry) => void;
}): AccountManagerRuntime => {
  // Per-person async queue so claim, revoke, status, and 401 verification
  // never race to overwrite or delete a newer token.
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

  // Agent-only memory buffer for a one-time token whose `store.put` failed
  // transiently, so a retry persists it without calling `claimToken` again.
  const pendingPersist = new Map<string, StoredToken>();

  const clearPending = (person: string, onlyGrantId?: string): boolean => {
    const current = pendingPersist.get(person);
    if (current === undefined) return false;
    if (onlyGrantId !== undefined && current.grantId !== onlyGrantId)
      return false;
    pendingPersist.delete(person);
    return true;
  };

  const pendingByGrantId = (grantId: string): StoredToken | undefined => {
    for (const record of pendingPersist.values())
      if (record.grantId === grantId) return record;
    return undefined;
  };

  /** Reads the stored token from disk, or from the pending-persist buffer if disk write failed earlier. */
  const heldToken = async (person: string): Promise<StoredToken | undefined> =>
    (await store.get(person)) ?? pendingPersist.get(person);

  /** Syncs local store against a grant snapshot and returns whether this process holds a usable token for it. */
  const readyFor = async (grant: GrantSnapshot): Promise<boolean> => {
    const stored = await heldToken(grant.managedUserId);
    if (isLapsedAccess(grant)) return false;
    if (isTerminal(grant.status)) {
      if (stored !== undefined && stored.grantId === grant.id) {
        await store.remove(grant.managedUserId, grant.id);
        clearPending(grant.managedUserId, grant.id);
      }
      return false;
    }
    return grant.status === 'active' && stored?.grantId === grant.id;
  };

  /**
   * Claims the one-time token for an approved grant (or retries persisting a
   * previously claimed token held in agent-only memory) and stores it under the
   * person's lock. Checks that no newer active grant superseded this one before
   * writing, and never returns the token.
   */
  const claimAndStoreLocked = async (
    grant: GrantSnapshot,
    op: 'approve_and_claim' | 'claim'
  ): Promise<ManagedAccountGrant> => {
    const managedPerson = checkPerson(grant.managedUserId);
    let token: string | undefined;
    try {
      const pending = pendingPersist.get(managedPerson);
      let record: StoredToken;
      if (pending !== undefined && pending.grantId === grant.id) {
        token = pending.token;
        record = pending;
      } else {
        // Confirm this grant is still current before consuming its one-time token.
        const latest = await backend
          .between(managedPerson)
          .catch(() => undefined);
        if (
          latest !== undefined &&
          latest.id !== grant.id &&
          latest.status === 'active'
        )
          throw new Error(
            `grant ${grant.id} for ${managedPerson} was superseded by newer active grant ${latest.id}`
          );
        token = await backend.claimToken(grant.id);
        const claimedAt = isoText(clock.now());
        record = {
          version: 1,
          grantId: grant.id,
          person: managedPerson,
          token,
          claimedAt,
        };
        pendingPersist.set(managedPerson, record);
      }

      await store.put(record);
      clearPending(managedPerson, grant.id);

      const refreshed = await backend.byId(grant.id).catch(() => undefined);
      const active: GrantSnapshot =
        refreshed === undefined
          ? { ...grant, status: 'active', claimedAt: record.claimedAt }
          : { ...refreshed, status: 'active' };
      log({
        op,
        person: active.managedUserId,
        grantId: active.id,
        status: active.status,
        outcome: 'claimed',
      });
      return toView(active, true);
    } catch (error) {
      log({
        op,
        grantId: grant.id,
        outcome: 'failed',
        error: errorClass(error),
      });
      throw safeError(error, token);
    }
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
    const local =
      initial === undefined
        ? ((await store.getByGrantId(checked.grantId)) ??
          pendingByGrantId(checked.grantId))
        : undefined;
    const person = initial?.managedUserId ?? local?.person;
    if (person === undefined) return work(checked, undefined);
    return withPersonLock(person, async () => {
      // Re-read inside the person lock so decisions use post-lock state.
      const fresh = await backend.byId(checked.grantId);
      return work(checked, fresh);
    });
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
              if ('person' in checked) {
                await store.remove(checked.person);
                clearPending(checked.person);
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
                  op: 'approve_and_claim',
                  person: grant.managedUserId,
                  grantId: grant.id,
                  outcome: 'approve_failed',
                  error: errorClass(error),
                });
                throw safeError(error);
              }
              return claimAndStoreLocked(
                { ...grant, status: 'approved' },
                'approve_and_claim'
              );
            })
            .with('approved', () =>
              claimAndStoreLocked(grant, 'approve_and_claim')
            )
            .with('active', async () => {
              const pending = pendingPersist.get(grant.managedUserId);
              if (pending !== undefined && pending.grantId === grant.id)
                return claimAndStoreLocked(grant, 'approve_and_claim');
              const ready = await readyFor(grant);
              if (ready) {
                log({
                  op: 'approve_and_claim',
                  person: grant.managedUserId,
                  grantId: grant.id,
                  status: 'active',
                  outcome: 'already_claimed',
                });
                return toView(grant, true);
              }
              throw new Error(
                `grant ${grant.id} for ${grant.managedUserId} is already active on Macro, but its one-time token is not stored here; revoke it and request access again`
              );
            })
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
            .with('approved', () => claimAndStoreLocked(grant, 'claim'))
            .with('active', async () => {
              // If an earlier claim succeeded on Macro but `store.put` failed,
              // retry persisting the buffered one-time token without re-claiming.
              const pending = pendingPersist.get(grant.managedUserId);
              if (pending !== undefined && pending.grantId === grant.id)
                return claimAndStoreLocked(grant, 'claim');
              const ready = await readyFor(grant);
              if (ready) {
                log({
                  op: 'claim',
                  person: grant.managedUserId,
                  grantId: grant.id,
                  status: 'active',
                  outcome: 'already_claimed',
                });
                return toView(grant, true);
              }
              throw new Error(
                `grant ${grant.id} for ${grant.managedUserId} is already active on Macro, but its one-time token is not stored here; revoke it and request access again`
              );
            })
            .with('pending', async () => {
              if (grant.requestedBy === 'managed')
                throw new Error(
                  `${grant.managedUserId} asked you to manage their account (grant ${grant.id}); call approveAccountAccess to approve and claim it`
                );
              throw new Error(
                `waiting for ${grant.managedUserId} to approve your request (grant ${grant.id}) before the token can be claimed`
              );
            })
            .with('declined', 'revoked', 'expired', async (ended) => {
              await readyFor(grant);
              if (isLapsedAccess(grant))
                throw new Error(
                  `your access to ${grant.managedUserId}'s account (grant ${grant.id}) expired. ${renewHint(grant.managedUserId)}`
                );
              throw new Error(
                `this account-manager grant for ${grant.managedUserId} is ${ended} and cannot be claimed`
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
            await store.removeByGrantId(grant.id);
            clearPending(grant.managedUserId, grant.id);
            const refreshed = await backend
              .byId(grant.id)
              .catch(() => undefined);
            const declined: GrantSnapshot = refreshed ?? {
              ...grant,
              status: 'declined',
            };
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
          const local =
            'person' in checked
              ? await heldToken(checked.person)
              : ((await store.getByGrantId(checked.grantId)) ??
                pendingByGrantId(checked.grantId));

          if (grant === undefined && local === undefined)
            throw new Error('no account-manager grant found');

          const person = checkPerson(
            grant?.managedUserId ?? local?.person ?? ''
          );
          // When revoking by person, a newer pending grant returned by `between`
          // can shadow an older active grant whose token is still stored locally:
          // revoke both so active access is never left behind.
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
            let lastOutcome: 'revoked' | 'already_ended' | 'dropped_local' =
              grant === undefined ? 'dropped_local' : 'revoked';
            let tokenRemoved = false;
            for (const id of grantIds) {
              if (grant !== undefined) {
                lastOutcome = await backend.revoke(id);
              }
              const removedDisk =
                (await store.removeByGrantId(id)) ||
                (await store.remove(person, id));
              const removedPending = clearPending(person, id);
              if (removedDisk || removedPending) tokenRemoved = true;
            }
            log({
              op: 'revoke',
              person,
              grantId: primaryGrantId,
              status: 'revoked',
              outcome: lastOutcome,
            });
            return {
              person,
              grantId: primaryGrantId,
              status: 'revoked',
              tokenRemoved,
            };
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
    token: string
  ): Promise<Response> => {
    const responseHeaders = scrubbedResponseHeaders(upstream.headers, token);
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
    const body = scrubToken(await upstream.text(), token);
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
    stored,
    service,
    span,
  }: {
    readonly incoming: Request;
    readonly upstream: Response;
    readonly stored: StoredToken;
    readonly service: string;
    readonly span: TraceSpan;
  }): Promise<Response> | Response => {
    const needed = refusedScopes(upstream);
    if (needed.length === 0) {
      span.set('account_manager.outcome', 'ok');
      return forwardScrubbed(incoming, upstream, stored.token);
    }

    span.set('account_manager.outcome', 'scope_refused');
    span.set('account_manager.scope_refused', needed.join(','));
    log({
      op: 'proxy',
      person: stored.person,
      grantId: stored.grantId,
      service,
      outcome: 'scope_refused',
    });
    return Response.json(
      { message: scopeRefusalMessage(stored.person, needed) },
      { status: 403, headers: { [scopeRefusalHeader]: needed.join(',') } }
    );
  };

  /**
   * Why Macro refused a managed call with 401, checked against the grant under
   * the person's lock: still `active` (an operation-level 401, or a status
   * lookup that failed), `expired` (kept: renewal revives the token), or
   * `revoked` (the stored token is dropped).
   */
  const settleUnauthorized = (
    person: string,
    grantId: string
  ): Promise<'active' | 'expired' | 'revoked'> =>
    withPersonLock(person, async () => {
      try {
        const grant = await backend.byId(grantId);
        if (grant !== undefined && grant.status === 'active') return 'active';
        if (grant !== undefined && isLapsedAccess(grant)) return 'expired';
        await store.remove(person, grantId);
        clearPending(person, grantId);
        return 'revoked';
      } catch {
        // Transient status lookup failure: preserve the token rather than
        // permanently losing an active one-time credential.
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
        const stored = await heldToken(checked);
        if (stored === undefined) {
          span.set('account_manager.outcome', 'missing_token');
          return Response.json(
            {
              message: `No stored account-manager access for ${checked}. Check accountAccessStatus or ask them with requestAccountAccess.`,
            },
            { status: 401, headers: { [missingTokenHeader]: '1' } }
          );
        }
        span.set('account_manager.grant_id', stored.grantId);
        const headers = new Headers();
        for (const [name, value] of incoming.headers)
          if (!droppedHeaders.has(name) && !name.startsWith(botHeaderPrefix))
            headers.set(name, value);
        headers.set(keyHeader, stored.token);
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
            grantId: stored.grantId,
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
        // Verify with the account-managers API before dropping on 401: some
        // downstream endpoints return 401 for operation-level authorization
        // even while the managed account's grant is still active.
        if (upstream.status === 401) {
          const ended = await settleUnauthorized(checked, stored.grantId);
          if (ended === 'expired') {
            span.set('account_manager.outcome', 'expired_401');
            log({
              op: 'proxy',
              person: checked,
              grantId: stored.grantId,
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
          if (ended === 'revoked') {
            span.set('account_manager.outcome', 'revoked_401');
            log({
              op: 'proxy',
              person: checked,
              grantId: stored.grantId,
              service,
              outcome: 'revoked_401',
            });
            return Response.json(
              {
                message: `Access to ${checked}'s Macro account was revoked or is no longer valid. The stored token has been removed; ask them with requestAccountAccess if you still need access.`,
              },
              { status: 401, headers: { [revokedHeader]: '1' } }
            );
          }
          span.set('account_manager.outcome', 'upstream_401');
          log({
            op: 'proxy',
            person: checked,
            grantId: stored.grantId,
            service,
            outcome: 'upstream_401',
          });
          return forwardScrubbed(incoming, upstream, stored.token);
        }
        return answerUpstream({
          incoming,
          upstream,
          stored,
          service,
          span,
        });
      },
      incoming.headers.get('traceparent') ?? undefined
    );

  return {
    request,
    status,
    list: async () => {
      const persisted = await store.list();
      const seen = new Set(persisted.map(({ person }) => person));
      const combined = [...persisted];
      for (const record of pendingPersist.values()) {
        if (seen.has(record.person)) continue;
        combined.push({
          person: record.person,
          grantId: record.grantId,
          claimedAt: record.claimedAt,
        });
      }
      return combined.sort((left, right) =>
        left.person.localeCompare(right.person)
      );
    },
    hasToken: async (person) =>
      (await heldToken(checkPerson(person))) !== undefined,
    approve,
    claim,
    decline,
    revoke,
    proxy,
  };
};
