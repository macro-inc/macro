import { firstOrAborted, untilAborted } from '@core/util/abort-signal';
import { normalizedCacheResultMetadata } from '@graphql-cache/exchange/normalized-cache-exchange';
import { type Span, Telemetry } from '@macro-inc/observability';
import {
  EmailSendAttemptDocument,
  type EmailSendAttemptInput,
  EmailThreadPageDocument,
} from '@service-storage/graphql/generated/graphql';
import {
  getGraphqlSoupClient,
  graphqlCacheEnabled,
} from '@service-storage/graphql-soup';
import type { AnyVariables, TypedDocumentNode } from '@urql/core';
import { ok, type Result, ResultAsync } from 'neverthrow';
import { filter, pipe } from 'wonka';
import { emailSendFailureKind } from '../send-telemetry';
import { emailThreadPageVariables } from './thread-page-variables';

export type DeliveredSendCaching =
  | 'cached'
  | 'not-delivered'
  | 'uncached'
  | 'no-cache'
  | 'timeout'
  | 'stopped';

const CACHE_WAIT_MS = 5_000;
/**
 * The cache drops an answer the server sent before a write the page then
 * made, such as marking the open thread seen, and the read is made again.
 */
const THREAD_PAGE_READS = 3;

/** Reads `query` from the network through the cache client and reports whether its answer was kept. */
async function readIntoCache<Data, Variables extends AnyVariables>(
  query: TypedDocumentNode<Data, Variables>,
  variables: Variables,
  signal: AbortSignal
): Promise<{ data: Data | undefined; kept: boolean }> {
  const settled = await firstOrAborted(
    pipe(
      getGraphqlSoupClient().query(query, variables, {
        requestPolicy: 'network-only',
      }),
      filter((result) => !result.stale && !result.hasNext)
    ),
    signal
  );
  if (settled.kind !== 'value') {
    signal.throwIfAborted();
    throw new Error('Email cache read ended without an answer');
  }
  const result = settled.value;
  if (result.error) throw result.error;
  const metadata = normalizedCacheResultMetadata(result);
  const revision =
    metadata?.source !== 'live-network'
      ? undefined
      : metadata.persistence
        ? await untilAborted(metadata.persistence, signal)
        : metadata.revision;
  return { data: result.data, kept: revision !== undefined };
}

async function readDeliveredSendIntoCache(
  input: EmailSendAttemptInput,
  signal: AbortSignal
): Promise<DeliveredSendCaching> {
  const read = await readIntoCache(EmailSendAttemptDocument, { input }, signal);
  if (read.data?.user.emailSendAttempt?.message?.isDraft !== false)
    return 'not-delivered';
  return read.kept ? 'cached' : 'uncached';
}

async function readThreadPageIntoCache(
  threadId: string,
  signal: AbortSignal,
  span: Span
): Promise<DeliveredSendCaching> {
  span.setAttr('email.thread_id', threadId);
  for (let read = 1; ; read++) {
    span.setAttr('email_send.thread_page_reads', read);
    // A read after an await would otherwise start its request in a trace of its own.
    const { kept } = await span.run(() =>
      readIntoCache(
        EmailThreadPageDocument,
        emailThreadPageVariables(threadId),
        signal
      )
    );
    if (kept) return 'cached';
    if (read === THREAD_PAGE_READS) return 'uncached';
  }
}

/** One read in its own child span, ended after `waitMs` at most or when `stop` aborts. */
async function cachePhase(
  parent: Span,
  name: string,
  stop: AbortSignal,
  waitMs: number,
  read: (signal: AbortSignal, span: Span) => Promise<DeliveredSendCaching>
): Promise<Result<DeliveredSendCaching, unknown>> {
  return await parent.span(name, async (span) => {
    const reading = new AbortController();
    const end = () => reading.abort();
    stop.addEventListener('abort', end, { once: true });
    const timer = setTimeout(end, waitMs);
    const answer = await ResultAsync.fromPromise(
      span.run(() => read(reading.signal, span)),
      (error) => error
    );
    clearTimeout(timer);
    stop.removeEventListener('abort', end);
    const outcome = answer.isOk()
      ? answer.value
      : stop.aborted
        ? 'stopped'
        : reading.signal.aborted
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

/**
 * Reads a delivered send's status through the cache client, so the delivered
 * message is written over the draft that cached thread pages still list under
 * the same id, then reads the thread's first page the same way, under the
 * thread view's own variables: a message the page never listed, because it
 * had no server draft before Send, is only added by reading the page.
 * Delivery reads status outside the cache (`email-send.ts`); these reads only
 * change what a page renders before its own thread read answers. Each of the
 * two resolves once its answer is in the cache, after `waitMs` at most (the
 * page's repeated reads share it), or when `stop` aborts; the last two end
 * the request. Resolves with the thread page's outcome; each phase's is on
 * its own span.
 */
export async function cacheDeliveredEmailSend(
  input: EmailSendAttemptInput,
  threadId: string | undefined,
  stop: AbortSignal,
  waitMs = CACHE_WAIT_MS
): Promise<Result<DeliveredSendCaching, unknown>> {
  if (!graphqlCacheEnabled()) return ok('no-cache');
  if (stop.aborted) return ok('stopped');
  return await Telemetry.span('email.send.cache', async (span) => {
    span.setAttr('email_send.attempt_id', input.attemptId);
    span.setAttr('email_send.link_id', input.linkId);
    const message = await cachePhase(
      span,
      'email.send.cache.message',
      stop,
      waitMs,
      (signal) => readDeliveredSendIntoCache(input, signal)
    );
    if (message.isOk()) span.setAttr('email_send.cache_outcome', message.value);
    if (stop.aborted) return ok('stopped');
    if (!threadId) return message;
    const page = await cachePhase(
      span,
      'email.send.cache.thread_page',
      stop,
      waitMs,
      (signal, phase) => readThreadPageIntoCache(threadId, signal, phase)
    );
    if (page.isOk())
      span.setAttr('email_send.thread_page_cache_outcome', page.value);
    return page;
  });
}
