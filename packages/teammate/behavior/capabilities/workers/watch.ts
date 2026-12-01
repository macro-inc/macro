/**
 * The watch: every couple of minutes while any worker runs, one look at
 * Macro for all of them, and a wake only when one of them has news the
 * agent hasn't been told: a question, a stall, a finished turn, an end.
 */
import { fill } from '../../prompt/fill.ts';
import {
  adoptWithinMinutes,
  endedMark,
  forgetUnseenAfterMinutes,
  replyChars,
  startGraceMinutes,
} from './config.ts';
import {
  clipped,
  fingerprint,
  reported,
  type WorkerStatus,
  within,
} from './decide.ts';
import type { WorkersContext } from './index.ts';
import { look } from './look.ts';
import type { WorkerRecord } from './records.ts';
import updateText from './update.md' with { type: 'text' };
import updateWorkerText from './update-worker.md' with { type: 'text' };

/** One worker's news. */
export type News = {
  readonly record: WorkerRecord;
  readonly status: WorkerStatus;
  readonly sessionUrl: string;
  /** What to record as seen once the agent has been told. */
  readonly mark: string;
};

export type Looked = {
  readonly news: readonly News[];
  /** Workers whose sessions couldn't be read this time. */
  readonly unreadable: number;
  /** Workers whose unfinished start the watch finished. */
  readonly adopted: number;
};

/**
 * Looks at every worker whose end hasn't been told and returns the news.
 * What isn't news is recorded as seen at once; news is recorded only once
 * the agent has been told (`told`), so a wake that fails loses nothing.
 * Stops the watch once nothing is left to follow. Only the agent's own
 * process runs it: it is the one writer of what was seen.
 */
export const watch = async (context: WorkersContext): Promise<Looked> => {
  const { workers, clock, config } = context;
  const records = await workers.records.all();
  const seen = await Promise.all(
    records.map(async (record) => ({
      record,
      before: await workers.records.seen(record.sessionId),
    }))
  );
  const now = clock.now();
  // A worker is followed from its start until its end has been told; one
  // never seen that is long over was lost from tracking (the run state
  // went), and is put away without news.
  const followed = seen.filter(({ before }) => before !== endedMark);
  const statuses = await look(
    context,
    followed.map(({ record }) => record)
  );
  const news: News[] = [];
  let unreadable = 0;
  let adopted = 0;
  for (const [index, { record, before }] of followed.entries()) {
    const { sessionId, startedAt } = record;
    const status = statuses[index];
    if (status === undefined || status.kind === 'unreadable') {
      unreadable += 1;
      continue;
    }
    if (
      status.kind === 'ended' &&
      before === undefined &&
      !within(startedAt, now, forgetUnseenAfterMinutes)
    ) {
      await workers.records.setSeen(sessionId, endedMark);
      continue;
    }
    // A start whose answer was lost (or was cut short) left a session
    // nobody linked or registered: the watch finishes it, once its own
    // start has had time to.
    if (
      status.kind === 'ended' &&
      status.by === 'unregistered' &&
      before === undefined &&
      !within(startedAt, now, startGraceMinutes) &&
      within(startedAt, now, adoptWithinMinutes)
    ) {
      const finished = await workers.coding
        .adopt(sessionId, {
          taskId: record.taskId,
          name: record.name,
          owner: config.owner,
        })
        .then(
          () => true,
          () => false
        );
      if (finished) {
        adopted += 1;
        continue;
      }
    }
    if (status.kind === 'ended' && (await workers.records.stopped(sessionId))) {
      // The agent stopped it itself: its end is no news.
      await workers.records.setSeen(sessionId, endedMark);
      continue;
    }
    const mark = status.kind === 'ended' ? endedMark : fingerprint(status);
    if (before === mark) continue;
    if (!reported[status.kind]) {
      await workers.records.setSeen(sessionId, mark);
      continue;
    }
    news.push({
      record,
      status,
      sessionUrl: await workers.coding.sessionUrl(sessionId),
      mark,
    });
  }
  if (followed.length === 0) {
    await workers.watching.stop();
    // A worker started while this look ran must not lose its watch.
    const late = await workers.records.all();
    if (late.length > records.length) await workers.watching.ensure();
  }
  return { news, unreadable, adopted };
};

/** Records the news as seen: the agent has been told. */
export const told = async (
  { workers }: Pick<WorkersContext, 'workers'>,
  news: readonly News[]
): Promise<void> => {
  for (const { record, mark } of news)
    await workers.records.setSeen(record.sessionId, mark);
};

/** One line on where a worker is, for the wake. */
const said = (status: WorkerStatus): string => {
  const lines: Readonly<
    Record<WorkerStatus['kind'], (status: WorkerStatus) => string>
  > = {
    starting: () => 'started; no reply yet',
    working: () => 'working',
    needs_answer: (status) =>
      status.kind === 'needs_answer'
        ? `waits for your answer (${status.request}): ${JSON.stringify(clipped(status.summary, replyChars))}`
        : '',
    stalled: (status) =>
      status.kind === 'stalled'
        ? `seems stuck: ${JSON.stringify(clipped(status.summary, replyChars))}`
        : '',
    turn_done: (status) =>
      status.kind === 'turn_done'
        ? [
            `finished a turn (${status.stop})`,
            `pull requests: ${status.pullRequests.length === 0 ? 'none' : status.pullRequests.join(', ')}`,
            `it wrote: ${JSON.stringify(clipped(status.reply, replyChars))}`,
          ].join('; ')
        : '',
    ended: (status) =>
      status.kind === 'ended'
        ? `ended (${status.by}); pull requests: ${status.pullRequests.length === 0 ? 'none' : status.pullRequests.join(', ')}`
        : '',
    unreadable: () => "couldn't be read",
  };
  return lines[status.kind](status);
};

/** The wake for some workers' news. */
export const updateWake = (
  news: readonly Pick<News, 'record' | 'status' | 'sessionUrl'>[]
): string =>
  fill(updateText, {
    workers: news
      .map(({ record, status, sessionUrl }) =>
        fill(updateWorkerText, {
          name: record.name,
          taskId: record.taskId,
          sessionUrl,
          status: said(status),
        })
      )
      .join('\n'),
  });
