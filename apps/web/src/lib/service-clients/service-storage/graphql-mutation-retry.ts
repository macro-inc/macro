import { isTransientRequestError } from '@core/util/request-error';
import type { ClaimedMutation } from '@graphql-cache/protocol';
import type { CombinedError } from '@urql/core';

type QueuedMutation = Pick<
  ClaimedMutation,
  'transactionId' | 'uuid' | 'operationName'
>;

type GraphqlErrorEntry = CombinedError['graphQLErrors'][number];

type RetriedRefusal = {
  /** Whether an error says the server wrote nothing. */
  retries: (entry: GraphqlErrorEntry) => boolean;
  /** Refusals in a row before the write fails. */
  max: number;
};

const withCode =
  (...codes: string[]) =>
  (entry: GraphqlErrorEntry) =>
    codes.includes(String(entry.extensions.code));

// The queue head blocks every write behind it while it retries, so a write
// the server keeps faulting gives up after a few seconds of backoff.
const MAX_SERVER_FAULT_RETRIES = 2;

const DRAFT_REFUSAL: RetriedRefusal = {
  // A server fault, or an inbox that stayed locked past its lock timeout: the
  // write rolled back, so sending it again is safe.
  retries: withCode('INTERNAL', 'INBOX_BUSY'),
  max: MAX_SERVER_FAULT_RETRIES,
};

// A retried write reports itself queued, so only writes that hear their later
// answer and say when it is a refusal retry. A create carries its idempotency
// key to the provider and a delete removes what is already gone, so sending
// either again cannot repeat it.
const CALENDAR_REFUSAL: RetriedRefusal = {
  retries: (entry) => entry.extensions.retryable === true,
  max: MAX_SERVER_FAULT_RETRIES,
};

// Contention rolls back the whole dependency write, and its delta is idempotent.
const DEPENDENCY_REFUSAL: RetriedRefusal = {
  retries: (entry) =>
    entry.extensions.code === 'DEPENDENCY_BUSY' &&
    entry.extensions.retryable === true,
  max: MAX_SERVER_FAULT_RETRIES,
};

/**
 * Refusals that leave nothing written, so the same write can be sent again.
 * A draft write is a full-state upsert (or an idempotent delete) under its own
 * handle. A task create keyed by its client id answers `CREATE_IN_PROGRESS`
 * when an earlier send of it is still running; sending it again returns that
 * task once it finishes. Four tries back off for about 15 s.
 */
const RETRIED_REFUSALS = new Map<string, RetriedRefusal>([
  ['SaveEmailDraft', DRAFT_REFUSAL],
  ['DeleteEmailDraft', DRAFT_REFUSAL],
  ['CreateCalendarEvent', CALENDAR_REFUSAL],
  ['DeleteCalendarEvent', CALENDAR_REFUSAL],
  ['SetTaskProperty', DEPENDENCY_REFUSAL],
  ['CreateTask', { retries: withCode('CREATE_IN_PROGRESS'), max: 4 }],
]);
const MAX_TRACKED_WRITES = 256;
/** Retried refusals in a row for each queued write. */
const refusals = new Map<string, number>();
// Transaction ids restart when the cache is rebuilt; the write's key does not.
const writeKey = (mutation: QueuedMutation) =>
  `${mutation.uuid}:${mutation.transactionId}`;

function retriesRefusal(
  error: CombinedError,
  mutation: QueuedMutation
): boolean {
  const retried = RETRIED_REFUSALS.get(mutation.operationName ?? '');
  if (!retried || !error.graphQLErrors.every(retried.retries)) return false;

  const count = (refusals.get(writeKey(mutation)) ?? 0) + 1;
  if (count > retried.max) return false;

  // Writes that later succeed never report back; keep their counts bounded.
  if (refusals.size >= MAX_TRACKED_WRITES) refusals.clear();
  refusals.set(writeKey(mutation), count);
  return true;
}

/**
 * Retry transport failures. Application errors release the queue head, except
 * a refusal that left nothing written on a write that may be sent again (an
 * email draft write, a failure the calendar marks retryable, task dependency
 * contention, a task create still running) or an appearance mutation reaching
 * a server replica that has yet to receive its schema.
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
  if (refused && mutation && retriesRefusal(error, mutation)) return true;

  // Any other failure ends the write's run of refusals.
  if (mutation) refusals.delete(writeKey(mutation));
  return !refused && isTransientRequestError(error);
}
