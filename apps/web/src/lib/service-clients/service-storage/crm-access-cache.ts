import { perfMark } from '@app/observability/perf-marks';
import { SERVER_HOSTS } from '@core/constant/servers';
import { fireAndForget } from '@core/util/fireAndForget';
import {
  guardResponseBody,
  guardResponseDecoders,
  registerResponseObserver,
} from '@core/util/response-observers';
import { StaleCacheAuthorityError } from '@graphql-cache/authority';
import {
  initialCacheRetirement,
  startupAuthorityHint,
} from '@graphql-cache/generation-mirror';
import type { CacheHost } from '@graphql-cache/host/types';
import { cacheSessionGeneration } from '@graphql-cache/session-generation';
import { type Span, Telemetry } from '@macro-inc/observability';
import { fetchUserInfo } from '@queries/auth/user-info';
import { queryClient, queryPersistence } from '@queries/client';
import {
  retiredByCrmDenial,
  retiredByCrmDenialIn,
  retiredByCrmTeamChange,
} from '@queries/crm-cache-scope';
import { teamKeys } from '@queries/team/keys';
import type { TeamWithMembers } from '@service-auth/generated/schemas/teamWithMembers';
import type { Query } from '@tanstack/query-core';
import { focusManager, onlineManager } from '@tanstack/solid-query';
import { dssFetch } from './client';
import {
  type CrmAccessProof,
  type CrmRetirementScope,
  configureCrmAccessAuthority,
  crmAccessAuthority,
  isCrmPolicy,
} from './crm-access-authority';
import type { CrmMemberAccessResponse } from './generated/schemas/crmMemberAccessResponse';

type CrmSignalHint = {
  policy: string;
  visibilityRevision?: number;
};

let host: CacheHost | undefined;
let installed = false;
const HINT_RETRY_MIN_MS = 1_000;
const HINT_RETRY_MAX_MS = 5 * 60_000;
let lastMismatchedHint: CrmSignalHint | undefined;
let lastHintAttempt = 0;
let hintFailures = 0;
let hintRefresh: Promise<void> | undefined;
let hintRerun = false;
let hintSession = 0;

function parseRevisionHeader(raw: string | null): number | undefined {
  if (raw === null || !/^\d+$/.test(raw)) return undefined;
  const parsed = Number(raw);
  return Number.isSafeInteger(parsed) ? parsed : undefined;
}

function snapshotSatisfiesHint(
  snapshot: ReturnType<typeof crmAccessAuthority.snapshot>,
  hint: CrmSignalHint
): boolean {
  if (snapshot?.policy !== hint.policy) return false;
  if (
    hint.visibilityRevision === undefined ||
    !crmAccessAuthority.carriesVisibilityRevision()
  )
    return true;
  return (
    snapshot.visibilityRevision != null &&
    snapshot.visibilityRevision >= hint.visibilityRevision
  );
}

function sameHint(a: CrmSignalHint | undefined, b: CrmSignalHint): boolean {
  return (
    a !== undefined &&
    a.policy === b.policy &&
    a.visibilityRevision === b.visibilityRevision
  );
}

function mergeHint(
  previous: CrmSignalHint | undefined,
  incoming: CrmSignalHint
): CrmSignalHint {
  if (!previous || previous.policy !== incoming.policy) return incoming;
  if (incoming.visibilityRevision === undefined) return previous;
  if (previous.visibilityRevision === undefined) return incoming;
  return {
    policy: incoming.policy,
    visibilityRevision: Math.max(
      previous.visibilityRevision,
      incoming.visibilityRevision
    ),
  };
}

async function fetchProof(timeoutMs: number): Promise<CrmAccessProof> {
  const signal = AbortSignal.timeout(timeoutMs);
  const result = await dssFetch<CrmMemberAccessResponse>('/crm/member-access', {
    cache: 'no-store',
    signal,
  });
  if (result.isErr()) {
    if (
      !signal.aborted &&
      result.error.some((error) => error.code === 'NETWORK_ERROR')
    )
      throw new TypeError('Unable to verify CRM access');
    throw new Error('Unable to verify CRM access');
  }
  if (result.value == null || typeof result.value.allowed !== 'boolean')
    throw new Error('Invalid CRM access response');
  const rawRevision = result.value.visibility_revision;
  if (
    rawRevision != null &&
    (typeof rawRevision !== 'number' ||
      !Number.isSafeInteger(rawRevision) ||
      rawRevision < 0)
  )
    throw new Error('Invalid CRM access response');
  const policy =
    result.value.team_id == null
      ? 'none'
      : `${result.value.team_id}:${result.value.allowed ? 'allowed' : 'denied'}`;
  return {
    policy,
    visibilityRevision:
      result.value.team_id != null && result.value.allowed
        ? (rawRevision ?? null)
        : null,
  };
}

function retireVisibleSnapshots(
  scope: CrmRetirementScope | undefined,
  generation: string
) {
  return Telemetry.span('crm.access.retire', async (span) => {
    span.setAttr('crm.access.scope', scope ?? 'none');
    span.setAttr('crm.access.generation', generation);
    await retireUnder(span, scope, generation);
  });
}

const READ_AGAIN_TIMEOUT_MS = 15_000;

async function retireUnder(
  span: Span,
  scope: CrmRetirementScope | undefined,
  generation: string
) {
  let shown: readonly Query[] | undefined;
  try {
    await cacheSessionGeneration.transition(async () => {
      // Cancel every pre-transition query; mutations retain their real server outcome.
      await span.span('crm.access.cancel_queries', () =>
        queryClient.cancelQueries()
      );
      // CRM references can appear in any query family, so every snapshot
      // goes, as after an account change; a denial keeps only the owner's
      // privacy controls, the signed-in identity and, in the same team, the
      // team. A visibility change keeps what is on screen until it is read
      // again.
      if (scope === 'visibility') {
        const unshown = queryPersistence.retireUnshown(retiredByCrmDenial);
        shown = unshown.shown;
        span.setAttr('crm.access.shown', unshown.shown.length);
        span.setAttr('crm.access.retired_unshown', unshown.retired);
        await span.span('crm.access.retire_unshown', () => unshown.pruned);
      } else if (scope)
        await span.span('crm.access.retire_persisted', () =>
          queryPersistence.retire(
            scope === 'session' ? () => true : permissionRetirement()
          )
        );
    }, generation);
  } finally {
    // Failed disk pruning remains quarantined, but fresh server reads can still
    // replace the retired memory snapshot once this transition has unpaused.
    if (cacheSessionGeneration.isCurrent(generation)) {
      const kept = shown;
      fireAndForget(
        kept
          ? span.span('crm.access.read_again', async (read) => {
              const counts = await queryPersistence.readAgain(
                kept,
                READ_AGAIN_TIMEOUT_MS
              );
              read.setAttr('crm.access.kept', counts.kept);
              read.setAttr('crm.access.refused', counts.refused);
              read.setAttr('crm.access.retired', counts.retired);
            })
          : queryClient.refetchQueries({ type: 'active' }),
        'crm.access.refetch'
      );
    }
  }
}

/** A denial keeps the team it was proven in; a change of team drops it. */
function permissionRetirement() {
  const policy = crmAccessAuthority.snapshot()?.policy;
  const shownTeam = queryClient.getQueryData<TeamWithMembers | null>(
    teamKeys.currentTeam.queryKey
  )?.team.id;
  return shownTeam !== undefined && policy === `${shownTeam}:denied`
    ? retiredByCrmDenialIn(shownTeam)
    : retiredByCrmTeamChange;
}

function refresh() {
  if (crmAccessAuthority.account())
    fireAndForget(crmAccessAuthority.refresh(), 'crm.access.refresh');
}

function refreshHint(hint: CrmSignalHint) {
  if (hintRefresh) {
    lastMismatchedHint = mergeHint(lastMismatchedHint, hint);
    hintRerun = true;
    return;
  }
  // The same hint waits out the current delay. So does any hint while earlier
  // policy mismatches have not converged: a failing endpoint, a denial that
  // cannot commit or a header that disagrees with the proof must not be polled
  // per response. A real policy change (denied or team change) never waits out
  // a backoff started by a same-policy visibility-revision check.
  const currentPolicy = crmAccessAuthority.snapshot()?.policy;
  const policyChangeDuringRevisionBackoff =
    hintFailures > 0 &&
    currentPolicy !== undefined &&
    lastMismatchedHint?.policy === currentPolicy &&
    hint.policy !== currentPolicy;
  if (policyChangeDuringRevisionBackoff) {
    hintFailures = 0;
    lastMismatchedHint = undefined;
  }
  const delay = Math.min(
    HINT_RETRY_MIN_MS * 2 ** Math.max(hintFailures - 1, 0),
    HINT_RETRY_MAX_MS
  );
  if (
    (sameHint(lastMismatchedHint, hint) || hintFailures > 0) &&
    Date.now() - lastHintAttempt < delay
  )
    return;
  lastMismatchedHint = mergeHint(lastMismatchedHint, hint);
  lastHintAttempt = Date.now();
  hintRerun = false;
  const session = hintSession;
  const converged = () =>
    !lastMismatchedHint ||
    snapshotSatisfiesHint(crmAccessAuthority.snapshot(), lastMismatchedHint);
  const work = (async () => {
    let failure: unknown;
    try {
      await crmAccessAuthority.refresh();
    } catch (error) {
      failure = error;
    }
    // The joined proof may predate this hint. If it did not establish the
    // hinted policy, take one fresh proof after it settles; bursts coalesce.
    if (session === hintSession && !converged() && (!failure || hintRerun)) {
      failure = undefined;
      try {
        await crmAccessAuthority.refresh();
      } catch (error) {
        failure = error;
      }
    }
    if (session === hintSession) {
      hintFailures = !failure && converged() ? 0 : hintFailures + 1;
      // A slow failure must not use up its own wait: count it from the end.
      lastHintAttempt = Date.now();
    }
    if (failure) throw failure;
  })().finally(() => {
    if (hintRefresh === work) hintRefresh = undefined;
  });
  hintRefresh = work;
  fireAndForget(work, 'crm.access.hint');
}

function install() {
  if (installed) return;
  installed = true;
  configureCrmAccessAuthority({
    initialize(generation) {
      cacheSessionGeneration.initialize(generation);
      // urql keeps its observers and rereads only queries whose original
      // startup write stamp was rejected by the shared owner.
    },
    restore: (authority) => {
      const scope = initialCacheRetirement(startupAuthorityHint, authority);
      if (scope)
        perfMark('cache.generation-baseline', {
          mirrorMatches: false,
          retirement: scope,
        });
      else if (authority.policy?.endsWith(':denied'))
        // This page restored nothing under the denial it began with. Another
        // window may still have written after the prune: drop that from disk.
        fireAndForget(queryPersistence.pruneExcluded(), 'crm.access.sweep');
      return scope ?? 'none';
    },
    fetchProof,
    retire: retireVisibleSnapshots,
    async bindAccount(owner, generation, account) {
      const context = Telemetry.captureContext();
      const target = host;
      if (
        !target ||
        target.authority !== owner ||
        crmAccessAuthority.account() !== account
      )
        throw new StaleCacheAuthorityError();
      // Only fresh authenticated identity may bind a restored anonymous profile.
      const identity = await fetchUserInfo({ fresh: true });
      if (
        !identity.authenticated ||
        identity.userId !== account ||
        target !== host ||
        crmAccessAuthority.account() !== account
      )
        throw new StaleCacheAuthorityError();
      await context.run(() =>
        target.writeQuery({
          query: '{ user { id } }',
          data: { user: { id: account } },
          identity: account,
          generation,
        })
      );
    },
  });
  focusManager.subscribe((focused) => {
    if (focused) refresh();
  });
  onlineManager.subscribe((online) => {
    if (online) refresh();
  });
  const storage = new URL(
    SERVER_HOSTS['document-storage-service'],
    document.baseURI
  );
  const base = storage.pathname.replace(/\/$/, '');
  registerResponseObserver((input, init) => {
    if (!crmAccessAuthority.account()) return;
    const url = new URL(
      input instanceof Request ? input.url : String(input),
      document.baseURI
    );
    const isStorage =
      url.origin === storage.origin && url.pathname.startsWith(`${base}/`);
    const path = isStorage ? url.pathname.slice(base.length) : '';
    if (path === '/crm/member-access') return;
    if (isStorage) {
      const headers = new Headers(
        init.headers ?? (input instanceof Request ? input.headers : undefined)
      );
      headers.set('x-macro-crm-access-signal', '1');
      init.headers = headers;
    }
    const generation = cacheSessionGeneration.capture();
    const method = (
      init.method ?? (input instanceof Request ? input.method : 'GET')
    ).toUpperCase();
    return (response) => {
      const policyHint = response.headers.get('x-macro-crm-access');
      if (isCrmPolicy(policyHint)) {
        const hint: CrmSignalHint = {
          policy: policyHint,
          visibilityRevision: policyHint.endsWith(':allowed')
            ? parseRevisionHeader(
                response.headers.get('x-macro-crm-visibility-revision')
              )
            : undefined,
        };
        const snapshot = crmAccessAuthority.snapshot();
        if (snapshotSatisfiesHint(snapshot, hint)) {
          const laggingRevisionHint =
            lastMismatchedHint?.policy === hint.policy &&
            lastMismatchedHint.visibilityRevision !== undefined &&
            (hint.visibilityRevision === undefined ||
              hint.visibilityRevision < lastMismatchedHint.visibilityRevision);
          if (!laggingRevisionHint) {
            lastMismatchedHint = undefined;
            hintFailures = 0;
          }
        } else {
          refreshHint(hint);
        }
      } else if (
        isStorage &&
        path.startsWith('/crm/') &&
        response.status === 403 &&
        crmAccessAuthority.state() !== 'denied'
      )
        refresh();
      // GraphQL distinguishes queries from mutations in its exchange. REST writes
      // keep their outcome; TanStack cancellation fences POST-based query results.
      if (method !== 'GET' && method !== 'HEAD') return response;
      // Only storage bodies can carry content a revocation retires chunk by
      // chunk. Other origins keep their native stream and are checked once
      // decoded.
      const guardBody = isStorage ? guardResponseBody : guardResponseDecoders;
      return guardBody(response, () => {
        if (!cacheSessionGeneration.isCurrent(generation))
          throw new StaleCacheAuthorityError();
      });
    };
  });
}

export function installCrmCacheHost(next: CacheHost | undefined) {
  install();
  const previous = crmAccessAuthority.snapshot();
  // A lost transport is not a new account or permission policy. Keep the
  // same-account baseline while the network owner verifies access again;
  // otherwise its empty policy retires every cached view's data.
  const detachedSameAccount =
    next === undefined &&
    previous?.account != null &&
    previous.account === crmAccessAuthority.account();
  host = next;
  crmAccessAuthority.setHost(
    next?.disabled ? undefined : next?.authority,
    next?.paused || detachedSameAccount ? previous : undefined
  );
}

/** Local owner initialization only; permission verification starts after login. */
export function initializeCrmCacheOwner() {
  install();
  return crmAccessAuthority.initialize();
}

export function setCrmAccessSession(account: string | undefined, epoch = 0) {
  install();
  if (crmAccessAuthority.setSession(account, epoch)) {
    hintSession += 1;
    hintFailures = 0;
    hintRefresh = undefined;
    hintRerun = false;
    lastMismatchedHint = undefined;
    refresh();
  }
}
