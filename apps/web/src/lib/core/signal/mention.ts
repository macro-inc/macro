import { ENABLE_MENTION_TRACKING } from '@core/constant/featureFlags';
import { fireAndForget } from '@core/util/fireAndForget';
import {
  catchToResult,
  thrownResultErrorHasCode,
  throwOnErr,
} from '@core/util/result';
import { queryClient } from '@queries/client';
import { refreshCrmAssociatedSoupQueries } from '@queries/soup/crm-association';
import { attachmentReferencesKeys } from '@queries/storage/keys';
import { type ItemType, storageServiceClient } from '@service-storage/client';
import type { QueryClient } from '@tanstack/solid-query';
import { v7 } from 'uuid';

type MentionId = string;

/** Failures a later attempt can get past; anything else is final. */
const TRANSIENT_CODES = [
  'NETWORK_ERROR',
  'SERVER_ERROR',
  'HTTP_ERROR',
  'RATE_LIMITED',
];
const MAX_RECORD_ATTEMPTS = 6;

/**
 * Writes started by `recordMention` that have not settled, by mention id.
 * Each resolves to the id the server stored, or undefined when it was not
 * recorded.
 */
const PENDING_RECORDS = new Map<MentionId, Promise<MentionId | undefined>>();

/**
 * Ids the server stored under another id than the one the client chose: a
 * server that predates client-chosen ids generates its own.
 */
const STORED_IDS = new Map<MentionId, MentionId>();

/** CRM records whose associated-item lists include what references them. */
const isCrmTarget = (targetType: string | undefined) =>
  targetType === undefined ||
  targetType === 'crm_company' ||
  targetType === 'crm_contact';

type MentionRecord = {
  id: MentionId;
  sourceId: string;
  targetType: ItemType | 'user';
  targetId: string;
};

function isTransient(failureCount: number, error: unknown) {
  return (
    failureCount < MAX_RECORD_ATTEMPTS - 1 &&
    TRANSIENT_CODES.some((code) => thrownResultErrorHasCode(error, code))
  );
}

/**
 * Write one mention. The mutation pauses while the device is offline and
 * retries transient failures; the id makes a repeated write a no-op.
 */
async function writeMention(
  client: QueryClient,
  mention: MentionRecord
): Promise<MentionId | undefined> {
  const written = await catchToResult(() =>
    client
      .getMutationCache()
      .build(client, {
        retry: isTransient,
        gcTime: 0,
        mutationFn: (record: MentionRecord) =>
          throwOnErr(() =>
            storageServiceClient.createEntityMention({
              id: record.id,
              source_entity_type: 'document',
              source_entity_id: record.sourceId,
              entity_type: record.targetType,
              entity_id: record.targetId,
            })
          ),
      })
      .execute(mention)
  );
  if (written.isErr()) {
    console.error('Failed to track document mention', written.error);
    return undefined;
  }

  client.invalidateQueries({
    queryKey: attachmentReferencesKeys.list(
      mention.targetType,
      mention.targetId
    ).queryKey,
  });
  if (isCrmTarget(mention.targetType))
    fireAndForget(refreshCrmAssociatedSoupQueries(), 'mention-tracking');
  return written.value.id;
}

/**
 * Record that `sourceId` mentions a target. Returns the mention's id at once,
 * so the chip can be inserted without waiting; the write runs in the
 * background (paused while offline) and `untrackMention` waits for it.
 */
export function recordMention(
  sourceId: string,
  targetType: ItemType | 'user',
  targetId: string,
  client: QueryClient = queryClient
): MentionId | undefined {
  if (!ENABLE_MENTION_TRACKING) return;
  const id = v7();
  const pending = writeMention(client, {
    id,
    sourceId,
    targetType,
    targetId,
  });
  PENDING_RECORDS.set(id, pending);
  fireAndForget(settleRecord(id, pending), 'mention-tracking');
  return id;
}

async function settleRecord(
  id: MentionId,
  pending: Promise<MentionId | undefined>
) {
  const stored = await pending;
  if (stored && stored !== id) STORED_IDS.set(id, stored);
  PENDING_RECORDS.delete(id);
}

/** The id the server stored the mention under, once any write has settled. */
async function storedMentionId(
  mentionId: MentionId
): Promise<MentionId | undefined> {
  const pending = PENDING_RECORDS.get(mentionId);
  if (pending) return await pending;
  return STORED_IDS.get(mentionId) ?? mentionId;
}

/**
 * Remove a recorded mention. Pass the target type when known so only
 * removals that can change a CRM record's associated items refresh them.
 * A mention still being recorded is removed once its write settles.
 */
export async function untrackMention(
  mentionId: MentionId,
  targetType?: string
): Promise<void> {
  if (!ENABLE_MENTION_TRACKING) return;
  const storedId = await storedMentionId(mentionId);
  if (!storedId) return;
  STORED_IDS.delete(mentionId);

  const response = await storageServiceClient.deleteEntityMention({
    mention_id: storedId,
  });

  if (response.isErr()) {
    console.error('Failed to untrack document mention', response);
  }

  queryClient.invalidateQueries({
    queryKey: attachmentReferencesKeys.list._def,
  });
  if (isCrmTarget(targetType))
    fireAndForget(refreshCrmAssociatedSoupQueries(), 'mention-tracking');
}
