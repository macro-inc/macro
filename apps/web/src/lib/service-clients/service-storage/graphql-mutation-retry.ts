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
/** Server faults in a row for each queued draft or calendar write. */
const serverFaults = new Map<string, number>();
// Transaction ids restart when the cache is rebuilt; the draft's key does not.
const writeKey = (mutation: QueuedMutation) =>
  `${mutation.uuid}:${mutation.transactionId}`;

/**
 * A draft write is a full-state upsert (or an idempotent delete) under its own
 * handle, so sending it again after the server faulted is safe. The calendar
 * says which of its failures passed without changing anything.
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

/**
 * Retry transport failures. Application errors release the queue head, except
 * a server fault on an email draft write, a failure the calendar marks
 * retryable, or an appearance mutation reaching a server replica that has yet
 * to receive its schema.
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

  // Any other failure ends the write's run of server faults.
  if (mutation) serverFaults.delete(writeKey(mutation));
  return !refused && isTransientRequestError(error);
}
