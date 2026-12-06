import type { CacheHost } from '@graphql-cache/host/types';
import { cacheSessionGeneration } from '@graphql-cache/session-generation';
import {
  markGraphqlEmailThreadSeen,
  markGraphqlEmailThreadUnread,
} from '@service-storage/graphql-email-read-state';
import {
  getGraphqlCacheHost,
  getGraphqlSoupClient,
  initializeGraphqlSoupCache,
} from '@service-storage/graphql-soup';
import { queryAccountSession } from '../auth/account-scope';
import { getEmailListRevalidations } from './list-revalidations';

export type MarkThreadAsSeenParams = {
  threadId: string;
  /** The thread reads as unread: the mark changes its messages too. */
  unread: boolean;
  /** Unread message cards already shown in the detail view. */
  shownUnreadMessageIds?: readonly string[];
};
export type MarkThreadAsUnreadParams = { threadId: string };

type UnreadSettlement = 'committed' | 'permanently-failed' | undefined;
export type MarkThreadAsUnreadResult =
  | { kind: 'committed' }
  | { kind: 'queued'; settlement?: Promise<UnreadSettlement> };

/** Shared by row opens and detail controls. Never invalidate the messages cache:
 * remounting its Suspense boundary would reset the open thread's scroll.
 * Marking an unread thread brings back its messages' read flags in the same
 * reply: a thread read before the mark committed keeps them unread in the
 * cache, and a revisit would open that mail expanded. The reply reads them
 * after the write, so a lagging read cannot put the old flags back. */
export async function markEmailThreadSeen(
  params: MarkThreadAsSeenParams
): Promise<void> {
  if (
    params.shownUnreadMessageIds?.length &&
    !cacheSessionGeneration.confirmed()
  ) {
    // A cold deep link can render from the network before the cache learns
    // its owner's generation. The read flags need that generation to be queued.
    const session = queryAccountSession();
    await initializeGraphqlSoupCache();
    if (session !== queryAccountSession()) return;
  }
  await markGraphqlEmailThreadSeen(
    getGraphqlSoupClient(),
    params.threadId,
    getEmailListRevalidations(),
    params.unread,
    params.shownUnreadMessageIds
  );
}

function observeUnreadSettlement(host: CacheHost, uuid: string) {
  const session = queryAccountSession();
  let finish!: (result: UnreadSettlement) => void;
  const settlement = new Promise<UnreadSettlement>((resolve) => {
    finish = (result) => {
      unsubscribe();
      unsubscribeGeneration();
      resolve(queryAccountSession() === session ? result : undefined);
    };
  });
  const unsubscribe = host.onMutationSettled((result) => {
    if (result.mutationUuid !== uuid) return;
    finish(result.status === 'superseded' ? undefined : result.status);
  });
  const unsubscribeGeneration = host.onCacheGenerationChanged((change) => {
    if (change.queue === 'reset') finish(undefined);
  });
  return { settlement, stop: () => finish(undefined) };
}

export async function markEmailThreadUnread(
  { threadId }: MarkThreadAsUnreadParams,
  observeQueuedSettlement: boolean
): Promise<MarkThreadAsUnreadResult> {
  // Initialize the client before asking for its host. Listen before submitting
  // because a fast replay can settle before the caller receives "queued".
  const client = getGraphqlSoupClient();
  const host = observeQueuedSettlement ? getGraphqlCacheHost() : undefined;
  const uuid = host && crypto.randomUUID();
  const tracked =
    host && uuid ? observeUnreadSettlement(host, uuid) : undefined;
  let queued = false;
  try {
    const disposition = await markGraphqlEmailThreadUnread(
      client,
      threadId,
      getEmailListRevalidations(),
      uuid
    );
    queued = disposition === 'queued';
    if (queued) return { kind: 'queued', settlement: tracked?.settlement };
    return { kind: 'committed' };
  } finally {
    if (!queued) tracked?.stop();
  }
}
