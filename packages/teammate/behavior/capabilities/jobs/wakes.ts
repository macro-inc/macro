/**
 * The wakes digest: one line per wake, `state/jobs/wakes/<yyyy-mm-dd>.jsonl`,
 * committed with the job digests, so the owner's Activity sees every wake
 * (a chat reply, a heartbeat tick, a job's run) with its outcome, cost and
 * session, not only jobs. After two weeks a day's file is folded into the
 * daily rollup (`telemetry/rollup.ts`) and removed. The Pi runtime calls `ended(run)` once per wake,
 * after its session is copied into the repository; a job's run also adds
 * its cost and session to the job's digest. Pure parts here; the IO is the
 * caller's.
 */
import { match } from 'ts-pattern';
import { z } from 'zod';
import { type Disk, jsonLine } from '../../context/disk.ts';
import type { Committer } from '../heartbeat/committer.ts';
import { stuckEvent } from '../heartbeat/stuck.ts';
import type { Digest } from './digest.ts';
import type { JobStore } from './store.ts';

/** What the runtime says when a wake ends (t595's `ended(run)`). */
export type Ended = {
  readonly wakeId: string;
  /** The raw event name: `conversations`, `schedules`, `unanswered`, `calls`, … */
  readonly event: string;
  readonly session: {
    readonly kind: 'wake' | 'job' | 'call' | 'side';
    readonly id: string;
    /** The committed transcript, `state/private/sessions/…`. */
    readonly path: string;
  };
  readonly jobId?: string;
  readonly outcome: 'done' | 'failed' | 'timed_out' | 'cancelled';
  /** Why a failed wake failed; `error` is a wake that threw. */
  readonly reason?:
    | 'budget'
    | 'turns'
    | 'provider_error'
    | 'no_reply'
    | 'error';
  readonly costUsd: number;
  readonly turns: number;
  readonly startedAt: string;
  readonly endedAt: string;
  readonly traceId?: string;
};

/** What kind of wake it was, as Activity names it. */
export const WakeKind = z.enum([
  'chat',
  'job',
  'heartbeat',
  'call',
  'schedule',
  'other',
]);
export type WakeKind = z.infer<typeof WakeKind>;

export const WakeLine = z.object({
  wakeId: z.string(),
  kind: WakeKind,
  event: z.string(),
  jobId: z.string().optional(),
  outcome: z.enum(['done', 'failed', 'timed_out', 'cancelled']),
  reason: z
    .enum(['budget', 'turns', 'provider_error', 'no_reply', 'error'])
    .optional(),
  costUsd: z.number().nonnegative(),
  turns: z.number().int().nonnegative(),
  startedAt: z.string(),
  endedAt: z.string(),
  sessionPath: z.string(),
  traceId: z.string().optional(),
});
export type WakeLine = z.infer<typeof WakeLine>;

/** The kind of a wake, from its event and session. */
export const kindOf = (
  ended: Pick<Ended, 'event' | 'session' | 'jobId'>
): WakeKind =>
  ended.jobId !== undefined || ended.session.kind === 'job'
    ? 'job'
    : match(ended.event)
        .with('conversations', 'unanswered', () => 'chat' as const)
        .with('calls', () => 'call' as const)
        .with('schedules', () => 'schedule' as const)
        // A heartbeat's check on stale work (`heartbeat/stuck.ts`).
        .with(stuckEvent, () => 'heartbeat' as const)
        .otherwise(() =>
          ended.session.kind === 'call' ? ('call' as const) : ('other' as const)
        );

/** The line a wake leaves. */
export const wakeLine = (ended: Ended): WakeLine => ({
  wakeId: ended.wakeId,
  kind: kindOf(ended),
  event: ended.event,
  ...(ended.jobId === undefined ? {} : { jobId: ended.jobId }),
  outcome: ended.outcome,
  ...(ended.reason === undefined ? {} : { reason: ended.reason }),
  costUsd: Math.max(0, ended.costUsd),
  turns: Math.max(0, Math.round(ended.turns)),
  startedAt: ended.startedAt,
  endedAt: ended.endedAt,
  sessionPath: ended.session.path,
  ...(ended.traceId === undefined ? {} : { traceId: ended.traceId }),
});

/** The day file a wake goes in: the UTC date it ended. */
export const dayOf = (endedAt: string): string =>
  Temporal.Instant.from(endedAt)
    .toZonedDateTimeISO('UTC')
    .toPlainDate()
    .toString();

/** A job's digest after one of its runs ended: its cost grows, and its session is on record. */
export const withRun = (digest: Digest, ended: Ended): Digest => ({
  ...digest,
  costUsd: (digest.costUsd ?? 0) + Math.max(0, ended.costUsd),
  sessionPath: ended.session.path,
});

const extension = '.jsonl';
/** The wakes digest's directory, inside the jobs bucket. */
export const wakesDirectory = 'wakes';

/**
 * The port the runtime calls once per wake, after its session is in the
 * repository: `ended(run)` appends the day's wakes file and, for a job's run,
 * adds the run's cost and session to the job's digest; then asks for a
 * commit (not urgent: it joins the next batch).
 */
export const wakes = ({
  disk,
  join,
  directory,
  jobs,
  commits,
}: {
  readonly disk: Pick<Disk, 'append'>;
  readonly join: (...parts: readonly string[]) => string;
  /** `state/jobs/wakes`. */
  readonly directory: string;
  readonly jobs: Pick<JobStore, 'change'>;
  readonly commits: Pick<Committer, 'soon'>;
}) => ({
  ended: async (run: Ended): Promise<void> => {
    const line = wakeLine(run);
    await disk.append(
      join(directory, `${dayOf(line.endedAt)}${extension}`),
      jsonLine(line)
    );
    if (run.jobId === undefined) {
      commits.soon({ what: 'wake', urgent: false });
      return;
    }
    const after = await jobs.change(run.jobId, (digest) =>
      digest === undefined ? undefined : withRun(digest, run)
    );
    commits.soon({
      what: 'run ended',
      ...(after === undefined ? {} : { job: after.label }),
      urgent: false,
    });
  },
});

export type Wakes = ReturnType<typeof wakes>;
