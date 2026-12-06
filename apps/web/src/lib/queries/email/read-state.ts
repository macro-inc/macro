import {
  markGraphqlEmailThreadSeen,
  markGraphqlEmailThreadUnread,
} from '@service-storage/graphql-email-read-state';
import {
  getGraphqlCacheHost,
  getGraphqlSoupClient,
} from '@service-storage/graphql-soup';
import { getEmailListRevalidations } from './list-revalidations';
import { observeEmailMutationSettlement } from './observe-mutation-settlement';

export type MarkThreadAsSeenParams = {
  threadId: string;
  /** The thread reads as unread: the mark changes its messages too. */
  unread: boolean;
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
  await markGraphqlEmailThreadSeen(
    getGraphqlSoupClient(),
    params.threadId,
    getEmailListRevalidations(),
    params.unread
  );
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
    host && uuid ? observeEmailMutationSettlement(host, uuid) : undefined;
  let queued = false;
  try {
    const disposition = await markGraphqlEmailThreadUnread(
      client,
      threadId,
      getEmailListRevalidations(),
      uuid
    );
    queued = disposition === 'queued';
    if (queued)
      return {
        kind: 'queued',
        settlement: tracked?.settlement.then((result) =>
          result?.status === 'superseded' ? undefined : result?.status
        ),
      };
    return { kind: 'committed' };
  } finally {
    if (!queued) tracked?.stop();
  }
}
