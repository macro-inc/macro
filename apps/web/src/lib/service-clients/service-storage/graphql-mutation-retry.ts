import { isTransientRequestError } from '@core/util/request-error';
import type { ClaimedMutation } from '@graphql-cache/protocol';
import type { CombinedError } from '@urql/core';

type QueuedMutation = Pick<
  ClaimedMutation,
  'transactionId' | 'uuid' | 'operationName'
>;

const DRAFT_WRITES = ['SaveEmailDraft', 'DeleteEmailDraft'];
// A retried write reports itself queued, so only writes that hear their later
// answer and say when it is a refusal retry. A create carries its idempotency
// key to the provider and a delete removes what is already gone, so sending
// either again cannot repeat it.
const CALENDAR_WRITES = ['CreateCalendarEvent', 'DeleteCalendarEvent'];
// The queue head blocks every write behind it while it retries, so a write
// the server keeps faulting gives up after a few seconds of backoff.
const MAX_SERVER_FAULT_RETRIES = 2;
const MAX_TRACKED_WRITES = 256;
// A server fault, or an inbox that stayed locked past its lock timeout: the
// write rolled back, so sending it again is safe.
const RETRIED_DRAFT_CODES = ['INTERNAL', 'INBOX_BUSY'];
// A send carries the message id the client chose and the server answers a
// replay of it without writing again, and a repeated delete answers with the
// tombstone: one the server committed but could not read back, or a
// conversation that stayed busy, is sent again rather than rolled back, which
// for a send would invite a resend under a new id. Edits and reactions are
// not: a replay after another device changed the message would undo that
// change. They are still sent again after a transport failure, like every
// queued write, since a write made offline must go out once the device is
// back; a lost response there can replay one over a newer change, which only
// a precondition the server checks would close. The queue runner bounds how
// many server failures it retries.
const CHANNEL_WRITES = ['SendChannelMessage', 'DeleteChannelMessage'];
const RETRIED_CHANNEL_CODES = ['SERVICE_UNAVAILABLE'];
/** Server faults in a row for each queued idempotent write. */
const serverFaults = new Map<string, number>();
// Transaction ids restart when the cache is rebuilt; the draft's key does not.
const writeKey = (mutation: QueuedMutation) =>
  `${mutation.uuid}:${mutation.transactionId}`;

/**
 * Draft replacements and task-property deltas are idempotent. Calendar writes
 * identify failures that passed without changing anything.
 */
function isRetriedServerFault(error: CombinedError, operationName: string) {
  if (DRAFT_WRITES.includes(operationName))
    return error.graphQLErrors.every((entry) =>
      RETRIED_DRAFT_CODES.includes(String(entry.extensions.code))
    );
  if (CALENDAR_WRITES.includes(operationName))
    return error.graphQLErrors.every(
      (entry) => entry.extensions.retryable === true
    );
  // Contention rolls back the whole dependency write.
  if (operationName === 'SetTaskProperty')
    return error.graphQLErrors.every(
      (entry) =>
        entry.extensions.code === 'DEPENDENCY_BUSY' &&
        entry.extensions.retryable === true
    );
  return false;
}

function retriesServerFault(
  error: CombinedError,
  mutation: QueuedMutation
): boolean {
  if (!isRetriedServerFault(error, mutation.operationName ?? '')) return false;

  const faults = (serverFaults.get(writeKey(mutation)) ?? 0) + 1;
  if (faults > MAX_SERVER_FAULT_RETRIES) return false;

  // Writes that later succeed never report back; keep their counts bounded.
  if (serverFaults.size >= MAX_TRACKED_WRITES) serverFaults.clear();
  serverFaults.set(writeKey(mutation), faults);
  return true;
}

function retriesChannelWrite(
  error: CombinedError,
  mutation: QueuedMutation
): boolean {
  return (
    CHANNEL_WRITES.includes(mutation.operationName ?? '') &&
    error.graphQLErrors.every((entry) =>
      RETRIED_CHANNEL_CODES.includes(String(entry.extensions.code))
    )
  );
}

/**
 * Retry transport failures. Application errors release the queue head, except
 * draft server faults, retryable calendar failures, task dependency contention,
 * appearance schema rollout, and an unavailable server on a channel write.
 */
export function shouldRetryGraphqlMutation(
  error: CombinedError,
  mutation?: QueuedMutation
): boolean {
  const refused = error.graphQLErrors.length > 0;
  if (
    refused &&
    mutation?.operationName === 'SetEntityAppearance' &&
    error.graphQLErrors.every(
      (entry) =>
        !entry.path?.length &&
        (entry.message === 'Unknown type "SetEntityAppearanceInput"' ||
          entry.message.startsWith(
            'Unknown field "setEntityAppearance" on type "CompleteMutationRoot".'
          ))
    )
  )
    return true;
  if (refused && mutation && retriesServerFault(error, mutation)) return true;
  if (refused && mutation && retriesChannelWrite(error, mutation)) return true;

  // Any other failure ends the write's run of server faults.
  if (mutation) serverFaults.delete(writeKey(mutation));
  return !refused && isTransientRequestError(error);
}
