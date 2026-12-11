import { perfMark } from '@app/observability/perf-marks';
import { fireAndForget } from '@core/util/fireAndForget';
import { StaleCacheAuthorityError } from '@graphql-cache/authority';
import {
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
import { focusManager, onlineManager } from '@tanstack/query-core';

let host: CacheHost | undefined;
let installed = false;

/** An account change: nothing cached for the previous account stays. */
function retire(generation: string) {
  return Telemetry.span('cache.session.retire', async (span) => {
    span.setAttr('cache.session.generation', generation);
    try {
      await cacheSessionGeneration.transition(async () => {
        // Cancel every pre-transition query; mutations retain their real server outcome.
        await span.span('cache.session.cancel_queries', () =>
          queryClient.cancelQueries()
        );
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
  // A bind that failed, or an owner left on another account, is tried again
  // when the page returns or the network does.
  focusManager.subscribe((focused) => {
    if (focused) cacheSession.rebind();
  });
  onlineManager.subscribe((online) => {
    if (online) cacheSession.rebind();
  });
  configureCacheSession({
    initialize(generation) {
      cacheSessionGeneration.initialize(generation);
      // urql keeps its observers and rereads only queries whose original
      // startup write stamp was rejected by the shared owner.
    },
    adopt: (generation) => cacheSessionGeneration.adopt(generation),
    restore: (authority) => {
      const scope = initialCacheRetirement(startupAuthorityHint, authority);
      if (scope)
        perfMark('cache.generation-baseline', {
          mirrorMatches: false,
          retirement: scope,
        });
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
  // A lost transport is not a new account: keep the same-account baseline, so
  // no cached view loses its data.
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

/** Local owner initialization only; binding the owner to the account waits for login. */
export function initializeCacheSessionOwner() {
  install();
  return cacheSession.initialize();
}

export function setCacheSessionAccount(account: string | undefined, epoch = 0) {
  install();
  cacheSession.setSession(account, epoch);
}
