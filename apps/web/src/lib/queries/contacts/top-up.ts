import { fireAndForget } from '@core/util/fireAndForget';
import { CacheWriteSupersededError } from '@graphql-cache/host/errors';
import { captureContactWriteScope } from '@graphql-cache/people/sync';
import { isStaleHydrationScopeError } from '@graphql-cache/protocol';
import { classifyCacheError } from '@graphql-cache/telemetry';
import { Telemetry } from '@macro-inc/observability';
import { fetchContactDirectoryByIds } from '@service-storage/graphql-contacts';
import { CombinedError } from '@urql/core';
import { type Accessor, createEffect, onCleanup } from 'solid-js';
import { useQueryAccount } from '../auth/use-query-account';
import { ContactDirectoryScopeError } from './cache-scope';
import { type ContactLookupHost, resolveContactDirectory } from './lookup';
import { subscribeContactTopUp } from './refresh';
import { acquireContactWriteTurn } from './write-turn';

/**
 * A bounded name for why a top-up failed, for its span: `fenced` when the
 * cache's contact scope moved under it, the HTTP status, `graphql` or
 * `network` for the server read, the cache host's code, else the cache's
 * failure kind. What the server or cache said never leaves.
 */
export function topUpFailureKind(error: unknown): string {
  if (
    error instanceof ContactDirectoryScopeError ||
    error instanceof CacheWriteSupersededError ||
    isStaleHydrationScopeError(error)
  )
    return 'fenced';
  if (error instanceof CombinedError) {
    const status = error.response?.status;
    if (status != null && status >= 400) return `http-${status}`;
    return error.graphQLErrors.length > 0 ? 'graphql' : 'network';
  }
  if (error instanceof Error && 'errorCode' in error) {
    const code: unknown = error.errorCode;
    if (typeof code === 'string') return code;
  }
  return classifyCacheError(error);
}

/** Re-read the contacts an invalidation named and store them in the local
 * cache, so pickers show a new contact without waiting for the next scan. The
 * exact lookup writes under the contact write scope; ids it omits are left for
 * the scan's verification pass to remove. */
export async function topUpContacts(
  viewer: string,
  host: ContactLookupHost,
  ids: readonly string[],
  signal: AbortSignal,
  fetchIds = fetchContactDirectoryByIds
): Promise<void> {
  await Telemetry.span('contacts.top_up', async (span) => {
    span.setAttr('contacts.requested_count', ids.length);
    const release = await span.span('contacts.top_up.wait', () =>
      acquireContactWriteTurn(host)
    );
    try {
      // A host that cannot take a fenced contact write would discard the
      // lookup, so it does not make one.
      const scope = {
        identity: viewer,
        storageGeneration: await host.currentStorageGeneration(),
      };
      if (!(await captureContactWriteScope(host, scope, signal))) {
        span.setAttr('contacts.source', 'unsupported');
        return;
      }

      // Browser context does not survive the waits above; keep the lookup's
      // spans and request under this one.
      const resolution = await span.run(() =>
        resolveContactDirectory(
          viewer,
          host,
          { kind: 'ids', values: ids },
          signal,
          fetchIds
        )
      );
      span.setAttr('contacts.resolved_count', resolution.users.length);
      span.setAttr('contacts.source', resolution.source);
    } catch (error) {
      // The periodic scan the same invalidation scheduled covers a failure.
      if (!signal.aborted) {
        const kind = topUpFailureKind(error);
        span.setAttr('error.type', kind);
        // Error names are class or DOMException names, never what it said.
        if (error instanceof Error || error instanceof DOMException)
          span.setAttr('error.name', error.name);
        span.error(`Contact top-up failed: ${kind}`);
      }
    } finally {
      release();
    }
  });
}

/** Runs top-ups in the tab that runs the contact backfill, for as long as it
 * owns the account's cache. */
export function useContactTopUp(
  userId: Accessor<string | undefined>,
  host: Accessor<ContactLookupHost | undefined>,
  generation: Accessor<number>
): void {
  const account = useQueryAccount();
  createEffect(() => {
    const owner = account();
    const id = userId();
    const cache = host();
    generation();
    if (!owner || owner.userId !== id || !id || !cache || cache.disabled)
      return;

    const controller = new AbortController();
    const unsubscribe = subscribeContactTopUp((ids, context) => {
      fireAndForget(
        context.run(() => topUpContacts(id, cache, ids, controller.signal)),
        'contacts-top-up'
      );
    });
    onCleanup(() => {
      unsubscribe();
      controller.abort();
    });
  });
}
