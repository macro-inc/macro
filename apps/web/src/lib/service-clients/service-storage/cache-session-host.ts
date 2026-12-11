import { perfMark } from '@app/observability/perf-marks';
import { fireAndForget } from '@core/util/fireAndForget';
import { StaleCacheAuthorityError } from '@graphql-cache/authority';
import {
  type CacheRetirementScope,
  cacheSession,
  configureCacheSession,
} from '@graphql-cache/cache-session';
import {
  initialCacheRetirement,
  startupAuthorityHint,
} from '@graphql-cache/generation-mirror';
import type { CacheHost } from '@graphql-cache/host/types';
import { cacheSessionGeneration } from '@graphql-cache/session-generation';
import { Telemetry } from '@macro-inc/observability';
import { fetchUserInfo } from '@queries/auth/user-info';
import { queryClient, queryPersistence } from '@queries/client';
import {
  installCrmAccess,
  restartCrmAccess,
  retireCrmAccess,
} from './crm-access-cache';

let host: CacheHost | undefined;
let installed = false;

function retire(scope: CacheRetirementScope | undefined, generation: string) {
  if (scope === 'permission') return retireCrmAccess(generation);
  return Telemetry.span('cache.session.retire', async (span) => {
    span.setAttr('cache.session.scope', scope ?? 'none');
    span.setAttr('cache.session.generation', generation);
    try {
      await cacheSessionGeneration.transition(async () => {
        // Cancel every pre-transition query; mutations retain their real server outcome.
        await span.span('cache.session.cancel_queries', () =>
          queryClient.cancelQueries()
        );
        if (scope)
          await span.span('cache.session.retire_persisted', () =>
            queryPersistence.retire(() => true)
          );
      }, generation);
    } finally {
      // Failed disk pruning remains quarantined, but fresh server reads can still
      // replace the retired memory snapshot once this transition has unpaused.
      if (cacheSessionGeneration.isCurrent(generation))
        fireAndForget(
          queryClient.refetchQueries({ type: 'active' }),
          'cache.session.refetch'
        );
    }
  });
}

function install() {
  if (installed) return;
  installed = true;
  installCrmAccess();
  configureCacheSession({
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
    retire,
    async bindAccount(owner, generation, account) {
      const context = Telemetry.captureContext();
      const target = host;
      if (
        !target ||
        target.authority !== owner ||
        cacheSession.account() !== account
      )
        throw new StaleCacheAuthorityError();
      // Only fresh authenticated identity may bind a restored anonymous profile.
      const identity = await fetchUserInfo({ fresh: true });
      if (
        !identity.authenticated ||
        identity.userId !== account ||
        target !== host ||
        cacheSession.account() !== account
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
}

export function installCacheSessionHost(next: CacheHost | undefined) {
  install();
  const previous = cacheSession.snapshot();
  // A lost transport is not a new account or permission policy. Keep the
  // same-account baseline while the network owner verifies access again;
  // otherwise its empty policy retires every cached view's data.
  const detachedSameAccount =
    next === undefined &&
    previous?.account != null &&
    previous.account === cacheSession.account();
  host = next;
  cacheSession.setHost(
    next?.disabled ? undefined : next?.authority,
    next?.paused || detachedSameAccount ? previous : undefined
  );
}

/** Local owner initialization only; permission verification starts after login. */
export function initializeCacheSessionOwner() {
  install();
  return cacheSession.initialize();
}

export function setCacheSessionAccount(account: string | undefined, epoch = 0) {
  install();
  if (cacheSession.setSession(account, epoch)) restartCrmAccess();
}
