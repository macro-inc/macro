import { firstOrAborted, untilAborted } from '@core/util/abort-signal';
import { normalizedCacheResultMetadata } from '@graphql-cache/exchange/normalized-cache-exchange';
import { Telemetry } from '@macro-inc/observability';
import {
  EmailSendAttemptDocument,
  type EmailSendAttemptInput,
} from '@service-storage/graphql/generated/graphql';
import {
  getGraphqlSoupClient,
  graphqlCacheEnabled,
} from '@service-storage/graphql-soup';
import { ok, type Result, ResultAsync } from 'neverthrow';
import { filter, pipe } from 'wonka';
import { emailSendFailureKind } from '../send-telemetry';

export type DeliveredSendCaching =
  | 'cached'
  | 'not-delivered'
  | 'uncached'
  | 'no-cache'
  | 'timeout'
  | 'stopped';

const CACHE_WAIT_MS = 5_000;

async function readDeliveredSendIntoCache(
  input: EmailSendAttemptInput,
  signal: AbortSignal
): Promise<DeliveredSendCaching> {
  const settled = await firstOrAborted(
    pipe(
      getGraphqlSoupClient().query(
        EmailSendAttemptDocument,
        { input },
        { requestPolicy: 'network-only' }
      ),
      filter((result) => !result.stale && !result.hasNext)
    ),
    signal
  );
  if (settled.kind !== 'value') {
    signal.throwIfAborted();
    throw new Error('Email status read ended without an answer');
  }
  const result = settled.value;
  if (result.error) throw result.error;
  if (result.data?.user.emailSendAttempt?.message?.isDraft !== false)
    return 'not-delivered';
  const metadata = normalizedCacheResultMetadata(result);
  const revision =
    metadata?.source !== 'live-network'
      ? undefined
      : metadata.persistence
        ? await untilAborted(metadata.persistence, signal)
        : metadata.revision;
  return revision === undefined ? 'uncached' : 'cached';
}

/**
 * Reads a delivered send's status through the cache client, so the delivered
 * message is written over the draft that cached thread pages still list under
 * the same id. Delivery reads status outside the cache (`email-send.ts`); this
 * read only changes what a page renders before its own thread read answers.
 * Resolves once the answer is in the cache, after `waitMs` at most, or when
 * `stop` aborts; the last two end the request.
 */
export async function cacheDeliveredEmailSend(
  input: EmailSendAttemptInput,
  stop: AbortSignal,
  waitMs = CACHE_WAIT_MS
): Promise<Result<DeliveredSendCaching, unknown>> {
  if (!graphqlCacheEnabled()) return ok('no-cache');
  if (stop.aborted) return ok('stopped');
  return await Telemetry.span('email.send.cache', async (span) => {
    span.setAttr('email_send.attempt_id', input.attemptId);
    span.setAttr('email_send.link_id', input.linkId);
    const read = new AbortController();
    const end = () => read.abort();
    stop.addEventListener('abort', end, { once: true });
    const timer = setTimeout(end, waitMs);
    const answer = await ResultAsync.fromPromise(
      readDeliveredSendIntoCache(input, read.signal),
      (error) => error
    );
    clearTimeout(timer);
    stop.removeEventListener('abort', end);
    const outcome = answer.isOk()
      ? answer.value
      : stop.aborted
        ? 'stopped'
        : read.signal.aborted
          ? 'timeout'
          : undefined;
    if (outcome === undefined) {
      if (answer.isErr())
        span.error(
          `Email cache write failed: ${emailSendFailureKind(answer.error)}`
        );
      return answer;
    }
    span.setAttr('email_send.cache_outcome', outcome);
    return ok(outcome);
  });
}
