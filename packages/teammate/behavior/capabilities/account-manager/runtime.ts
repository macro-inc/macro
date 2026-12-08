/**
 * Agent-side account manager runtime: requests, inspects, approves, claims,
 * revokes, and proxies Macro SDK calls for managed accounts.
 *
 * Claimed tokens never leave the agent's own process: they are persisted only
 * in `TokenStore` (`state/run/account-manager/tokens`, hidden from sandboxed
 * children and gitignored), never returned to scripts or the LLM, never logged,
 * and scrubbed from any text error or text/JSON proxy response.
 */
import type { Clock } from '@macro-inc/muppet/utilities/time';
import { isoText } from '@macro-inc/muppet/utilities/time';
import { match } from 'ts-pattern';
import type { Trace } from '../../agent/trace.ts';
import type { Hosts } from '../../context/addresses.ts';
import { errorClass } from '../../context/log.ts';
import { credentialDeliveryHeader, keyHeader } from '../../context/relay.ts';
import { maskSecrets } from '../../redaction/index.ts';
import { missingTokenHeader, revokedHeader } from './config.ts';
import type { TokenStore } from './store.ts';
import {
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
  readonly claimedAt: string | null;
  readonly lastUsedAt: string | null;
};

/** Thin backend port over `@macro-inc/sdk`'s `macro.accountManagers`. */
export type AccountManagerBackend = {
  readonly askToManage: (person: string) => Promise<GrantSnapshot>;
  readonly between: (person: string) => Promise<GrantSnapshot | undefined>;
  readonly byId: (grantId: string) => Promise<GrantSnapshot | undefined>;
  readonly approve: (grantId: string) => Promise<GrantSnapshot>;
  readonly decline: (grantId: string) => Promise<GrantSnapshot>;
  readonly claimToken: (grantId: string) => Promise<{
    readonly grant: GrantSnapshot;
    readonly token: string;
  }>;
  readonly revoke: (
    grantId: string
  ) => Promise<GrantSnapshot | 'already_ended'>;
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
const tokenReplacement = '…[redacted ACCOUNT_MANAGER_TOKEN]';

/** Replaces every literal occurrence of `token` in `text`, so a raw token can never echo back. */
export const scrubToken = (text: string, token: string): string =>
  token === '' ? text : text.split(token).join(tokenReplacement);

/** Whether a content-type holds text or JSON that can be inspected for an echoed token. */
const isTextualContentType = (contentType: string): boolean => {
  const media = contentType.split(';', 1)[0]?.trim().toLowerCase() ?? '';
  return (
    media.startsWith('text/') ||
    media === 'application/json' ||
    media.endsWith('+json') ||
    media === 'application/javascript'
  );
};

/** Whether a grant status is terminal and any locally stored token for it is stale. */
const isTerminal = (status: GrantStatus): boolean =>
  status === 'declined' || status === 'revoked' || status === 'expired';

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
  ready,
});

const safeError = (error: unknown, token?: string): Error => {
  const raw = error instanceof Error ? error.message : String(error);
  const withoutToken = token === undefined ? raw : scrubToken(raw, token);
  const masked = maskSecrets(withoutToken).value;
  return new Error(masked);
};

export type AccountManagerRuntime = {
  readonly request: (
    person: string,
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
  const lookup = async (
    target: GrantTarget
  ): Promise<GrantSnapshot | undefined> => {
    const checked = checkTarget(target);
    return 'person' in checked
      ? backend.between(checked.person)
      : backend.byId(checked.grantId);
  };

  /** Syncs local store against a grant snapshot and returns whether this process holds a usable token for it. */
  const readyFor = async (grant: GrantSnapshot): Promise<boolean> => {
    const stored = await store.get(grant.managedUserId);
    if (isTerminal(grant.status)) {
      if (stored !== undefined && stored.grantId === grant.id)
        await store.remove(grant.managedUserId, grant.id);
      return false;
    }
    return grant.status === 'active' && stored?.grantId === grant.id;
  };

  /** Claims the one-time token for an approved grant and stores it privately; never returns the token. */
  const claimAndStore = async (
    grantId: string,
    op: 'approve_and_claim' | 'claim'
  ): Promise<ManagedAccountGrant> => {
    let token: string | undefined;
    try {
      const claimed = await backend.claimToken(grantId);
      token = claimed.token;
      const claimedAt = claimed.grant.claimedAt ?? isoText(clock.now());
      const managedPerson = checkPerson(claimed.grant.managedUserId);
      await store.put({
        grantId: claimed.grant.id,
        person: managedPerson,
        token: claimed.token,
        claimedAt,
      });
      log({
        op,
        person: claimed.grant.managedUserId,
        grantId: claimed.grant.id,
        status: claimed.grant.status,
        outcome: 'claimed',
      });
      return toView({ ...claimed.grant, status: 'active', claimedAt }, true);
    } catch (error) {
      log({
        op,
        grantId,
        outcome: 'failed',
        error: errorClass(error),
      });
      throw safeError(error, token);
    }
  };

  const request = (
    person: string,
    parent?: string
  ): Promise<ManagedAccountGrant> =>
    trace(
      'account_manager.request',
      async (span) => {
        const checked = checkPerson(person);
        try {
          const grant = await backend.askToManage(checked);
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
        const checked = checkTarget(target);
        try {
          const grant = await lookup(checked);
          if (grant === undefined) {
            if ('person' in checked) await store.remove(checked.person);
            span.set('account_manager.status', 'none');
            return null;
          }
          const ready = await readyFor(grant);
          span.set('account_manager.grant_id', grant.id);
          span.set('account_manager.status', grant.status);
          span.set('account_manager.ready', ready);
          return toView(grant, ready);
        } catch (error) {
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
      async (span) => {
        const checked = checkTarget(target);
        const grant = await lookup(checked);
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
            return claimAndStore(grant.id, 'approve_and_claim');
          })
          .with('approved', () => claimAndStore(grant.id, 'approve_and_claim'))
          .with('active', async () => {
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
      },
      parent
    );

  const claim = (
    target: GrantTarget,
    parent?: string
  ): Promise<ManagedAccountGrant> =>
    trace(
      'account_manager.claim',
      async (span) => {
        const checked = checkTarget(target);
        const grant = await lookup(checked);
        if (grant === undefined)
          throw new Error('no account-manager grant found');
        span.set('account_manager.grant_id', grant.id);
        return match(grant.status)
          .with('approved', () => claimAndStore(grant.id, 'claim'))
          .with('active', async () => {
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
            throw new Error(
              `this account-manager grant for ${grant.managedUserId} is ${ended} and cannot be claimed`
            );
          })
          .exhaustive();
      },
      parent
    );

  const decline = (
    target: GrantTarget,
    parent?: string
  ): Promise<ManagedAccountGrant> =>
    trace(
      'account_manager.decline',
      async (span) => {
        const checked = checkTarget(target);
        const grant = await lookup(checked);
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
          const declined = await backend.decline(grant.id);
          await store.removeByGrantId(grant.id);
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
      },
      parent
    );

  const revoke = (
    target: GrantTarget,
    parent?: string
  ): Promise<RevokedGrant> =>
    trace(
      'account_manager.revoke',
      async (span) => {
        const checked = checkTarget(target);
        const grant = await lookup(checked);
        if (grant === undefined) {
          const stored =
            'person' in checked
              ? await store.get(checked.person)
              : await store.getByGrantId(checked.grantId);
          if (stored === undefined)
            throw new Error('no account-manager grant found');
          const removed = await store.remove(stored.person, stored.grantId);
          log({
            op: 'revoke',
            person: stored.person,
            grantId: stored.grantId,
            status: 'revoked',
            outcome: 'dropped_local',
          });
          return {
            person: stored.person,
            grantId: stored.grantId,
            status: 'revoked',
            tokenRemoved: removed,
          };
        }
        span.set('account_manager.grant_id', grant.id);
        try {
          const outcome = await backend.revoke(grant.id);
          const removedByGrant = await store.removeByGrantId(grant.id);
          const removedByPerson = await store.remove(
            grant.managedUserId,
            grant.id
          );
          const tokenRemoved = removedByGrant || removedByPerson;
          log({
            op: 'revoke',
            person: grant.managedUserId,
            grantId: grant.id,
            status: 'revoked',
            outcome: outcome === 'already_ended' ? 'already_ended' : 'revoked',
          });
          return {
            person: checkPerson(grant.managedUserId),
            grantId: grant.id,
            status: 'revoked',
            tokenRemoved,
          };
        } catch (error) {
          log({
            op: 'revoke',
            person: grant.managedUserId,
            grantId: grant.id,
            outcome: 'failed',
            error: errorClass(error),
          });
          throw safeError(error);
        }
      },
      parent
    );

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
        const stored = await store.get(checked);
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
        // 401 means the managed account's token was revoked or invalidated:
        // drop only this grant's stored token and tell the caller plainly.
        if (upstream.status === 401) {
          await store.remove(checked, stored.grantId);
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
        span.set('account_manager.outcome', 'ok');
        const contentType = upstream.headers.get('content-type') ?? '';
        if (!isTextualContentType(contentType)) return upstream;
        // Scrub any literal echo of the managed token from text/JSON answers.
        const body = scrubToken(await upstream.text(), stored.token);
        const responseHeaders = new Headers(upstream.headers);
        responseHeaders.delete('content-encoding');
        responseHeaders.delete('content-length');
        return new Response(body, {
          status: upstream.status,
          statusText: upstream.statusText,
          headers: responseHeaders,
        });
      },
      incoming.headers.get('traceparent') ?? undefined
    );

  return {
    request,
    status,
    list: () => store.list(),
    hasToken: async (person) =>
      (await store.get(checkPerson(person))) !== undefined,
    approve,
    claim,
    decline,
    revoke,
    proxy,
  };
};
