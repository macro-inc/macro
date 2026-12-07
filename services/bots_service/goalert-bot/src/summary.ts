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
  try {
    await record.put({ messageId, postedAt: now.getTime() });
  } catch {
    // The summary is up; serialSummaries still remembers it in memory, and
    // the Durable Object's spans record the failed write.
  }
  return 'summary_posted';
}

/**
 * What a service's summaries are keyed by. GoAlert always sends ServiceID;
 * the name keeps two services apart should one arrive without it.
 */
export function serviceKey(
  bundle: Pick<AlertBundlePayload, 'ServiceID' | 'ServiceName'>
): string {
  return bundle.ServiceID || `name:${bundle.ServiceName}`;
}

/**
 * Upserts that run one at a time per service, so two bundles arriving
 * together never both post. In the worker each service's Durable Object holds
 * one of these; the local server and tests use one for every service.
 */
export function serialSummaries(
  channel: AlertChannel,
  recordFor: (key: string) => SummaryRecord,
  clock: () => Date
): ServiceSummaries {
  const tails = new Map<string, Promise<unknown>>();
  // The newest summary each service posted here, so a failed write to the
  // record does not make the next bundle post a second one.
  const remembered = new Map<string, PostedSummary>();
  const rememberingRecord = (key: string): SummaryRecord => {
    const stored = recordFor(key);
    return {
      get: async () => remembered.get(key) ?? (await stored.get()),
      put: async (summary) => {
        remembered.set(key, summary);
        await stored.put(summary);
      },
    };
  };
  return {
    upsert(bundle) {
      const key = serviceKey(bundle);
      const previous = tails.get(key) ?? Promise.resolve();
      // The previous upsert's caller already got its error; this one only waits.
      const run = previous
        .catch(() => undefined)
        .then(() =>
          upsertSummary(channel, rememberingRecord(key), bundle, clock())
        );
      tails.set(key, run);
      run.then(
        () => tails.get(key) === run && tails.delete(key),
        () => tails.get(key) === run && tails.delete(key)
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
    (key) => ({
      get: async () => posted.get(key),
      put: async (summary) => {
        posted.set(key, summary);
      },
    }),
    clock
  );
}
