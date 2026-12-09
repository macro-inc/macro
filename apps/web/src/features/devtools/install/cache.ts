import {
  devtoolsEvent,
  type Json,
  registerDevtoolsSource,
} from '@app/lib/devtools';
import { isTauri } from '@core/util/platform';
import { withinBudget } from '@core/util/within-budget';
import { CACHE_SOURCE } from '@graphql-cache/host/devtools-host';
import type { CacheHost, InspectQueryArgs } from '@graphql-cache/host/types';
import { syncDebug } from '@queries/soup/sync/sync-debug';
import {
  getGraphqlCacheHost,
  getGraphqlSoupCacheHost,
} from '@service-storage/graphql-soup';
import { getOperationAST, parse } from 'graphql';
import { createEffect, createRoot, on, onCleanup } from 'solid-js';
import { z } from 'zod';
import type { CacheSnapshot } from '../core/cache';

/** A snapshot read gives up after this long: the engine may not be open. */
const READ_TIMEOUT_MS = 1_000;

/** `InspectQueryArgs` as devtools sends them. */
const inspectArgs = z.object({
  query: z.string(),
  operationName: z.string().optional(),
  /** Response keys from the query root to the field. */
  path: z.array(z.object({ field: z.string() })).min(1),
  variableFilters: z.array(z.record(z.string(), z.unknown())).optional(),
});

/** `value` as the JSON it serializes to. */
const toJson = (value: unknown): Json =>
  JSON.parse(JSON.stringify(value) ?? 'null');

/** What `read` answers, or `null` when it fails or takes too long. */
async function answered<Answer>(
  read: () => Promise<Answer> | undefined
): Promise<Answer | null> {
  try {
    return (
      (await withinBudget(Promise.resolve(read()), READ_TIMEOUT_MS)) ?? null
    );
  } catch {
    return null;
  }
}

function backendOf(host: CacheHost | undefined): CacheSnapshot['backend'] {
  if (!host) return 'noop';
  return isTauri() ? 'tauri' : 'worker';
}

async function snapshot(): Promise<CacheSnapshot> {
  const host = getGraphqlSoupCacheHost();
  const [revision, storageGeneration, queue] = await Promise.all([
    answered(() => host?.currentRevision()),
    answered(() => host?.currentStorageGeneration()),
    answered(() => host?.inspectMutations?.()),
  ]);
  return {
    backend: backendOf(host),
    // A host without `isReady` is always ready.
    ready: host !== undefined && (host.isReady?.() ?? true),
    disabled: host?.disabled ?? true,
    paused: host?.paused ?? false,
    clientId: host?.clientId ?? null,
    revision,
    storageGeneration,
    queue:
      queue?.map((mutation) => ({
        transactionId: mutation.transactionId,
        operationName: mutation.operationName ?? null,
        superseded: mutation.superseded,
        enqueuedAtMs: mutation.enqueuedAtMs ?? null,
        leaseExpiresAtMs: mutation.lease?.expiresAtMs ?? null,
      })) ?? null,
    sync: toJson(syncDebug()),
  };
}

function requireHost(): CacheHost {
  const host = getGraphqlSoupCacheHost();
  if (!host) throw new Error('The app uses no cache now.');
  return host;
}

/** The host's arguments for an inspection that devtools asked for. */
function inspectionOf(args: Json): InspectQueryArgs {
  const asked = inspectArgs.parse(args);
  // As the app's own inspections do, name the operation the query defines.
  const defined = getOperationAST(parse(asked.query))?.name?.value;
  return { ...asked, operationName: asked.operationName ?? defined };
}

/** Reports what `host` announces as events, until the returned function runs. */
function reportAnnouncements(host: CacheHost): () => void {
  const stops = [
    host.onCacheChanged((revision, changes) =>
      devtoolsEvent(CACHE_SOURCE, 'cacheChanged', {
        revision,
        unchangedViews: changes?.unchangedViews?.length ?? null,
        searchChangedBuckets: changes?.searchChangedBuckets?.length ?? null,
      })
    ),
    host.onOpsAffected((opKeys, fieldChanges) =>
      devtoolsEvent(CACHE_SOURCE, 'opsAffected', {
        ops: opKeys.length,
        fieldChanges: fieldChanges?.length ?? null,
      })
    ),
    host.onMutationSettled((settlement) => {
      const failed = settlement.status === 'permanently-failed';
      devtoolsEvent(
        CACHE_SOURCE,
        'mutationSettled',
        {
          transactionId: settlement.transactionId,
          status: settlement.status,
          errorCode: (failed && settlement.errorCode) || null,
        },
        failed ? 'error' : 'info'
      );
    }),
    host.onCacheGenerationChanged((change) =>
      devtoolsEvent(
        CACHE_SOURCE,
        'cacheGenerationChanged',
        { storage: change.storage, queue: change.queue },
        'warn'
      )
    ),
  ];
  return () => {
    for (const stop of stops) stop();
  };
}

/**
 * The `cache` source: the GraphQL cache host's state, what it announces, and
 * actions to inspect a cached query or clear the cache. The host's calls
 * reach the same source from `createDevtoolsCacheHost`.
 */
export default function install(): () => void {
  const unregister = registerDevtoolsSource({
    id: CACHE_SOURCE,
    title: 'Cache',
    // A list view makes tens of calls as it opens.
    bufferSize: 2_000,
    snapshot,
    actions: {
      inspectQuery: async (args) =>
        toJson(await requireHost().inspectQuery(inspectionOf(args))),
      inspectQueryVariants: async (args) =>
        toJson(await requireHost().inspectQueryVariants(inspectionOf(args))),
      clear: () => requireHost().clear(),
    },
  });

  // The app replaces its host on sign-in and after a recovery: follow it.
  // `getGraphqlCacheHost` only reads, where `getGraphqlSoupCacheHost` can
  // build the client, which must not happen inside an effect.
  const stopFollowing = createRoot((dispose) => {
    createEffect(
      on(getGraphqlCacheHost, (host) => {
        if (host) onCleanup(reportAnnouncements(host));
      })
    );
    return dispose;
  });

  return () => {
    stopFollowing();
    unregister();
  };
}
