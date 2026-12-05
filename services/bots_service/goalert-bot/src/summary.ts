import type { AlertChannel } from './channel';
import { notifySummaryPost } from './format';
import type { AlertBundlePayload } from './goalert';

/**
 * After a day the summary is posted anew instead of edited, so a service's
 * backlog surfaces in the channel again rather than only in an old message.
 */
export const SUMMARY_MAX_AGE_MS = 24 * 60 * 60 * 1000;

/** The message a service's summary was posted as. */
export type PostedSummary = { messageId: string; postedAt: number };

/** Where one service's summary message is remembered. */
export type SummaryRecord = {
  get(): Promise<PostedSummary | undefined>;
  put(summary: PostedSummary): Promise<void>;
};

export type SummaryOutcome = 'summary_posted' | 'summary_edited';

/** One channel message per non-paging GoAlert service, edited on each bundle. */
export type ServiceSummaries = {
  upsert(bundle: AlertBundlePayload): Promise<SummaryOutcome>;
};

/**
 * Edit the service's summary, or post it when there is none from today or the
 * edit fails.
 */
export async function upsertSummary(
  channel: AlertChannel,
  record: SummaryRecord,
  bundle: AlertBundlePayload,
  now: Date
): Promise<SummaryOutcome> {
  const body = notifySummaryPost(bundle, now);
  const current = await record.get();
  if (current && now.getTime() - current.postedAt < SUMMARY_MAX_AGE_MS) {
    try {
      await channel.edit(current.messageId, body);
      return 'summary_edited';
    } catch {
      // The message was deleted or can no longer be edited (the edit span
      // records why); without a new post the service would stay dark for a day.
    }
  }
  const messageId = await channel.post(body);
  await record.put({ messageId, postedAt: now.getTime() });
  return 'summary_posted';
}

/**
 * Upserts that run one at a time per service, so two bundles arriving
 * together never both post. In the worker each service's Durable Object holds
 * one of these; the local server and tests use one for every service.
 */
export function serialSummaries(
  channel: AlertChannel,
  recordFor: (serviceId: string) => SummaryRecord,
  clock: () => Date
): ServiceSummaries {
  const tails = new Map<string, Promise<unknown>>();
  return {
    upsert(bundle) {
      const serviceId = bundle.ServiceID;
      const previous = tails.get(serviceId) ?? Promise.resolve();
      // The previous upsert's caller already got its error; this one only waits.
      const run = previous
        .catch(() => undefined)
        .then(() =>
          upsertSummary(channel, recordFor(serviceId), bundle, clock())
        );
      tails.set(serviceId, run);
      run.then(
        () => tails.get(serviceId) === run && tails.delete(serviceId),
        () => tails.get(serviceId) === run && tails.delete(serviceId)
      );
      return run;
    },
  };
}

/** Summaries kept in process memory, for the local Bun server and tests. */
export function createMemorySummaries(
  channel: AlertChannel,
  clock: () => Date
): ServiceSummaries {
  const posted = new Map<string, PostedSummary>();
  return serialSummaries(
    channel,
    (serviceId) => ({
      get: async () => posted.get(serviceId),
      put: async (summary) => {
        posted.set(serviceId, summary);
      },
    }),
    clock
  );
}
