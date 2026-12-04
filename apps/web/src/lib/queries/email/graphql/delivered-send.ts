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
import { emailSendFailureKind } from '../send-telemetry';

export type DeliveredSendCaching =
  | 'cached'
  | 'uncached'
  | 'no-cache'
  | 'timeout';

const CACHE_WAIT_MS = 5_000;

async function readDeliveredSendIntoCache(
  input: EmailSendAttemptInput
): Promise<'cached' | 'uncached'> {
  const result = await getGraphqlSoupClient()
    .query(
      EmailSendAttemptDocument,
      { input },
      { requestPolicy: 'network-only' }
    )
    .toPromise();
  if (result.error) throw result.error;
  const metadata = normalizedCacheResultMetadata(result);
  const revision =
    metadata?.source !== 'live-network'
      ? undefined
      : metadata.persistence
        ? await metadata.persistence
        : metadata.revision;
  return revision === undefined ? 'uncached' : 'cached';
}

/**
 * Reads a delivered send's status through the cache client, so the delivered
 * message is written over the draft that cached thread pages still list under
 * the same id. Delivery reads status outside the cache (`email-send.ts`); this
 * read only changes what a page renders before its own thread read answers.
 * Resolves once the answer is in the cache, or after `waitMs` at most.
 */
export async function cacheDeliveredEmailSend(
  input: EmailSendAttemptInput,
  waitMs = CACHE_WAIT_MS
): Promise<DeliveredSendCaching> {
  if (!graphqlCacheEnabled()) return 'no-cache';
  return await Telemetry.span('email.send.cache', async (span) => {
    span.setAttr('email_send.attempt_id', input.attemptId);
    span.setAttr('email_send.link_id', input.linkId);
    let timer: ReturnType<typeof setTimeout> | undefined;
    // A read still going when the wait ends may still land; nobody waits on it.
    const settled = await Promise.race([
      settle(readDeliveredSendIntoCache(input)),
      new Promise<{ value: 'timeout' }>((resolve) => {
        timer = setTimeout(() => resolve({ value: 'timeout' }), waitMs);
      }),
    ]);
    clearTimeout(timer);
    if ('error' in settled) {
      span.error(
        `Email cache write failed: ${emailSendFailureKind(settled.error)}`
      );
      throw settled.error;
    }
    span.setAttr('email_send.cache_outcome', settled.value);
    return settled.value;
  });
}

async function settle<T>(
  work: Promise<T>
): Promise<{ value: T } | { error: unknown }> {
  try {
    return { value: await work };
  } catch (error) {
    return { error };
  }
}
