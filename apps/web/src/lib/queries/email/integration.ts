import { fireAndForget } from '@core/util/fireAndForget';
import { throwOnErr } from '@core/util/result';
import { emailClient } from '@service-email/client';
import { storageServiceClient } from '@service-storage/client';
import {
  setGraphqlEmailThreadArchived,
  setGraphqlEmailThreadsArchived,
} from '@service-storage/graphql-email-archive-state';
import {
  getGraphqlCacheHost,
  getGraphqlSoupClient,
} from '@service-storage/graphql-soup';
import {
  QueryAccountChangedError,
  queryAccountSession,
} from '../auth/account-scope';
import { invalidateEmailReminderCollection } from '../reminders/email-collection';
import { getUnmaintainedGraphqlSoupRevalidations } from '../soup/graphql/active-queries';
import { updateEntitySharePolicy } from '../storage/entity-mutations';
import { observeEmailMutationSettlement } from './observe-mutation-settlement';
import { noteEmailThreadsDone } from './trash-visibility';

/** Provider operations used by email's production adapters alongside shared mutations. */
export const scheduleEmailMessage = (
  ...args: Parameters<typeof emailClient.scheduleMessage>
) => throwOnErr(() => emailClient.scheduleMessage(...args));
export type EmailArchiveDisposition = 'committed' | 'queued';

/** Shared archive path for Done, Not Done, send completion, and Undo/Redo.
 * GraphQL owns optimistic state and durable replay. The optimistic
 * `inboxVisible` and the committed record update every list the cache
 * maintains (FE-58); only the others, such as grouped lists, are read again
 * when the write commits, including on a replay after reload. Without a
 * working cache the client's revalidation exchange reads every mounted list
 * again before the write settles. */
export async function archiveEmailThread({
  id,
  value,
  awaitQueuedSettlement = false,
}: {
  id: string;
  value: boolean;
  awaitQueuedSettlement?: boolean;
}): Promise<EmailArchiveDisposition> {
  const giveBack = value ? noteEmailThreadsDone([id]) : undefined;
  const client = getGraphqlSoupClient();
  const host = awaitQueuedSettlement ? getGraphqlCacheHost() : undefined;
  const session = queryAccountSession();
  const uuid = host && crypto.randomUUID();
  const tracked =
    host && uuid ? observeEmailMutationSettlement(host, uuid) : undefined;
  try {
    let disposition = await setGraphqlEmailThreadArchived(
      client,
      id,
      value,
      getUnmaintainedGraphqlSoupRevalidations(),
      uuid
    );
    if (disposition === 'queued' && tracked) {
      const result = await tracked.settlement;
      if (!result || result.status === 'superseded')
        throw new Error('Email archive change did not settle');
      if (result.status === 'permanently-failed') throw new Error(result.error);
      disposition = 'committed';
    }
    if (awaitQueuedSettlement && queryAccountSession() !== session)
      throw new QueryAccountChangedError();
    if (disposition === 'committed')
      fireAndForget(invalidateEmailReminderCollection(), 'email-reminders');
    return disposition;
  } catch (error) {
    if (awaitQueuedSettlement && queryAccountSession() !== session)
      throw new QueryAccountChangedError();
    giveBack?.([id]);
    throw error;
  } finally {
    tracked?.stop();
  }
}

/** The email service's per-request cap (`MAX_BULK_ARCHIVE_THREADS`). */
const ARCHIVE_THREADS_PER_REQUEST = 100;

/** Bulk Done and Not Done: one request per 100 threads, so the server sends
 * Gmail one write per inbox rather than one per thread. Settles each thread as
 * `archiveEmailThread` would; a thread the server could not change rejects. */
export async function archiveEmailThreads(
  ids: string[],
  value: boolean
): Promise<PromiseSettledResult<EmailArchiveDisposition>[]> {
  const giveBack = value ? noteEmailThreadsDone(ids) : undefined;
  const requests: Promise<PromiseSettledResult<EmailArchiveDisposition>[]>[] =
    [];
  for (let start = 0; start < ids.length; start += ARCHIVE_THREADS_PER_REQUEST)
    requests.push(
      archiveThreadsRequest(
        ids.slice(start, start + ARCHIVE_THREADS_PER_REQUEST),
        value
      )
    );
  const results = (await Promise.all(requests)).flat();
  giveBack?.(ids.filter((_, index) => results[index]?.status === 'rejected'));
  if (
    results.some(
      (result) => result.status === 'fulfilled' && result.value === 'committed'
    )
  )
    fireAndForget(invalidateEmailReminderCollection(), 'email-reminders');
  return results;
}

async function archiveThreadsRequest(
  ids: string[],
  value: boolean
): Promise<PromiseSettledResult<EmailArchiveDisposition>[]> {
  const settle = (failed: ReadonlySet<string>) =>
    ids.map(
      (id): PromiseSettledResult<EmailArchiveDisposition> =>
        failed.has(id)
          ? {
              status: 'rejected',
              reason: new Error('Email thread archive state did not change'),
            }
          : { status: 'fulfilled', value: 'committed' }
    );
  try {
    const result = await setGraphqlEmailThreadsArchived(
      getGraphqlSoupClient(),
      ids,
      value,
      getUnmaintainedGraphqlSoupRevalidations()
    );
    if (result.kind === 'queued' || result.kind === 'committed-without-content')
      return ids.map(() => ({ status: 'fulfilled', value: 'queued' }));
    return settle(result.failedThreadIds);
  } catch (reason) {
    return ids.map(() => ({ status: 'rejected', reason }));
  }
}

export const unscheduleEmailMessage = (
  ...args: Parameters<typeof emailClient.unscheduleMessage>
) => emailClient.unscheduleMessage(...args);
export const restoreEmailDraft = (
  ...args: Parameters<typeof emailClient.createDraft>
) => emailClient.createDraft(...args);
export const getEmailAttachmentDocument = (id: string) =>
  emailClient.getOrCreateAttachmentDocumentId({ id });

export async function ensureEmailAttachmentPublic(attachmentId: string) {
  const permissions = await storageServiceClient.getDocumentPermissions({
    document_id: attachmentId,
  });
  if (
    permissions.isOk() &&
    permissions.value.linkShare === 'PUBLIC' &&
    permissions.value.linkShareAccessLevel === 'view'
  )
    return undefined;
  return updateEntitySharePolicy('document', attachmentId, {
    linkShare: 'PUBLIC',
    linkShareAccessLevel: 'view',
  });
}
