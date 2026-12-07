/**
 * A job's digest: what one file per job holds, `.jobs/<id>.md` in the
 * agent's repository (`file.ts`), committed and pushed, so the job outlives the computer
 * and Macro can index it for the owner's dashboard. It answers "what's going
 * on" by itself: what was asked and by whom, where the job is, the reports it
 * posted (each with whether it reached the conversation), and what it waits
 * on. The job's step-by-step record is its session; the digest is what the
 * index and every wake read.
 *
 * Everything here is pure: the transitions take a digest and the facts and
 * return the next digest, and `picks` says which jobs start now. A teammate
 * runs a few jobs at once (`jobPool` in agent.json), the most urgent and
 * then the oldest first, and at most one of them on the computer.
 */
import { match } from 'ts-pattern';
import { z } from 'zod';

/** What the digest format is, so a reader can refuse one it doesn't know. */
export const digestVersion = 2;

/** Whether a line reached the conversation, by Macro's own answer. */
export const Delivery = z.discriminatedUnion('status', [
  z.object({ status: z.literal('posted'), messageId: z.string() }),
  z.object({ status: z.literal('failed') }),
  /** Nowhere to post it: nobody asked from a conversation. */
  z.object({ status: z.literal('none') }),
  /** A milestone too soon after the last one: kept, not posted. */
  z.object({ status: z.literal('coalesced') }),
  /** Being posted, or posted with no record of the answer: it may have got through. */
  z.object({ status: z.literal('pending') }),
]);
export type Delivery = z.infer<typeof Delivery>;

export const Asker = z.object({
  channelId: z.string(),
  /** The thread the job reports in, if it was asked in one. */
  root: z.string().optional(),
  userId: z.string().optional(),
});
export type Asker = z.infer<typeof Asker>;

export const Report = z.object({
  kind: z.enum(['milestone', 'blocker', 'final']),
  text: z.string(),
  /** A final report's outcome. */
  outcome: z.enum(['done', 'failed']).optional(),
  at: z.string(),
  delivery: Delivery,
});
export type Report = z.infer<typeof Report>;

/**
 * How a run ended. `blocked` frees the slot until someone answers; `lost`
 * was a restart; `paused` was the payer out of AI credits; `cancelled` was
 * the job called off (`cancelJob`).
 */
export const RunOutcome = z.enum([
  'done',
  'failed',
  'timed_out',
  'blocked',
  'lost',
  'paused',
  'cancelled',
]);
export type RunOutcome = z.infer<typeof RunOutcome>;

export const Run = z.object({
  /** The boot that ran it: a run on record as running under another boot was cut off. */
  bootId: z.string(),
  startedAt: z.string(),
  endedAt: z.string().optional(),
  outcome: RunOutcome.optional(),
  /** When a notice that the run had gone quiet was last posted. */
  quietNoticeAt: z.string().optional(),
  /** The final word, when the agent's process had to say it for the run. */
  fallback: Delivery.optional(),
});
export type Run = z.infer<typeof Run>;

/** What a blocked job waits on: the blocker it posted, and where. */
export const Blocker = z.object({
  text: z.string(),
  at: z.string(),
  /** The blocker's own message, so a reply in its thread is known to answer it. */
  messageId: z.string().optional(),
});
export type Blocker = z.infer<typeof Blocker>;

/** How soon a job should run: the queue goes by this first, then by age. */
export const Priority = z.enum(['urgent', 'high', 'normal', 'low']);
export type Priority = z.infer<typeof Priority>;

/** Why a job that is due hasn't started. */
export const Waiting = z.enum([
  /** As many jobs as the pool holds are running. */
  'pool_full',
  /** It needs the computer, and another job has it. */
  'computer_busy',
  /** A spending limit holds new work (the day's budget, the team's monthly limit). */
  'held',
]);
export type Waiting = z.infer<typeof Waiting>;

/** Who called a job off: its owner (or whoever asked for it), the agent itself, or someone on a call. */
export const CancelledBy = z.enum(['owner', 'agent', 'call']);
export type CancelledBy = z.infer<typeof CancelledBy>;

/**
 * Why a job is called off. `note`: for `call`, who on the call asked, by
 * display name (never an id); otherwise why, in a few words.
 */
export const CancelReason = z.object({
  by: CancelledBy,
  note: z.string().optional(),
});
export type CancelReason = z.infer<typeof CancelReason>;

/** A cancel as the job keeps it: the reason, and when it was asked for. */
export const Cancel = CancelReason.extend({ at: z.string() });
export type Cancel = z.infer<typeof Cancel>;

export const Status = z.enum([
  'queued',
  'running',
  'blocked',
  /** Its run was refused for money: it waits, in its place, until spending is back. */
  'paused',
  'done',
  'failed',
  'cancelled',
]);
export type Status = z.infer<typeof Status>;

export const Digest = z.object({
  version: z.literal(digestVersion),
  id: z.string(),
  label: z.string(),
  /** The task as handed over: it must stand alone, since the run that does it remembers nothing else. */
  request: z.string(),
  asker: Asker.optional(),
  macroTaskId: z.string().optional(),
  /** How soon it should run. */
  priority: Priority,
  /** Whether it needs the computer (the browser or the desktop): one such job runs at a time. */
  computer: z.boolean(),
  status: Status,
  /** Why it is due and still waiting, while it is. */
  waiting: Waiting.optional(),
  /** Its place in the queue: the oldest goes first. Kept when a blocked job resumes. */
  queuedAt: z.string(),
  /** Not before this instant. */
  notBefore: z.string().optional(),
  updatedAt: z.string(),
  /** Runs started, the lost ones included. */
  attempts: z.number().int().nonnegative(),
  /** The "on it" line, posted only once the job was saved. */
  ack: Delivery.optional(),
  /** The latest run. */
  run: Run.optional(),
  /** Open while the job waits on a person. */
  blocker: Blocker.optional(),
  /**
   * The blocker the latest answer resumed the job from: a run that finds the
   * message wasn't about it can wait on it again (`stillWaiting`).
   */
  answeredBlocker: Blocker.optional(),
  /** When its run was refused for AI credits: only while paused. */
  pausedAt: z.string().optional(),
  /**
   * Called off: set as the cancel is asked for, so a run still ending, or a
   * restart that cut it off, ends the job cancelled instead of going on.
   */
  cancel: Cancel.optional(),
  /** The messages that answered a blocker, oldest first. */
  answers: z
    .array(z.object({ messageId: z.string(), at: z.string() }))
    .default([]),
  /** Oldest first. */
  reports: z.array(Report).default([]),
  costUsd: z.number().nonnegative().optional(),
  /** The job's session file, once runs keep one. */
  sessionPath: z.string().optional(),
  /** The hand-over's span: every run joins its trace. */
  traceparent: z.string().optional(),
});
export type Digest = z.infer<typeof Digest>;

/** A job id names a file: anything that looks like a path is refused. */
export const safeId = (id: string): boolean => /^[A-Za-z0-9_-]+$/.test(id);

const at = (text: string): Temporal.Instant => Temporal.Instant.from(text);
const iso = (instant: Temporal.Instant): string => instant.toString();

/** A new job, waiting its turn. */
export const created = ({
  id,
  label,
  request,
  asker,
  now,
  notBefore,
  traceparent,
  queuedAt,
  priority = 'normal',
  computer = false,
}: {
  readonly id: string;
  readonly label: string;
  readonly request: string;
  readonly asker?: Asker;
  readonly priority?: Priority;
  readonly computer?: boolean;
  readonly now: Temporal.Instant;
  readonly notBefore?: Temporal.Instant;
  readonly traceparent?: string;
  /** Its place in the queue, if not now: a rescue goes where the unanswered message was. */
  readonly queuedAt?: Temporal.Instant;
}): Digest => {
  if (!safeId(id)) throw new Error(`id: not a job id: ${id}`);
  if (label.trim() === '') throw new Error('label: empty');
  if (request.trim() === '') throw new Error('request: empty');
  return {
    version: digestVersion,
    id,
    label: label.trim(),
    request,
    ...(asker === undefined ? {} : { asker }),
    priority,
    computer,
    status: 'queued',
    queuedAt: iso(queuedAt ?? now),
    ...(notBefore === undefined ? {} : { notBefore: iso(notBefore) }),
    updatedAt: iso(now),
    attempts: 0,
    answers: [],
    reports: [],
    ...(traceparent === undefined ? {} : { traceparent }),
  };
};

/** Whether the job is over and will never run again. */
export const finished = (digest: Digest): boolean =>
  digest.status === 'done' ||
  digest.status === 'failed' ||
  digest.status === 'cancelled';

const rank: Readonly<Record<Priority, number>> = {
  urgent: 0,
  high: 1,
  normal: 2,
  low: 3,
};

/** Queue order: the most urgent first, then the oldest, then by id, so every reader agrees. */
export const byQueue = (a: Digest, b: Digest): number =>
  rank[a.priority] - rank[b.priority] ||
  Temporal.Instant.compare(at(a.queuedAt), at(b.queuedAt)) ||
  (a.id < b.id ? -1 : a.id > b.id ? 1 : 0);

const due = (digest: Digest, now: Temporal.Instant): boolean =>
  digest.notBefore === undefined ||
  Temporal.Instant.compare(at(digest.notBefore), now) <= 0;

/** The pool's size: how many jobs of one teammate run at once. */
export const defaultPoolSize = 3;

/** What to start now, and why each due job left waiting waits. */
export type Picks = {
  /** The jobs to start now, in queue order. */
  readonly start: readonly Digest[];
  /** Due jobs that stay queued, and why. */
  readonly waiting: ReadonlyMap<string, Waiting>;
  /** When the soonest job not yet due is, if any. */
  readonly next?: Temporal.Instant;
};

/**
 * Which jobs start now. Up to `size` jobs of this boot run at once, the
 * most urgent and then the oldest first; of those, one at most needs the
 * computer. A computer job that has to wait doesn't hold up the jobs behind
 * it that don't need it. Nothing running is stopped for a more urgent job.
 * `held` (the spending cap, say) starts nothing. A job running under
 * another boot was cut off by a restart and is settled (`lost`) first, so it
 * takes no place here.
 */
export const picks = (
  digests: readonly Digest[],
  now: Temporal.Instant,
  bootId: string,
  { size, held }: { readonly size: number; readonly held: boolean }
): Picks => {
  const running = digests.filter(
    (digest) => digest.status === 'running' && digest.run?.bootId === bootId
  );
  const queued = digests
    .filter((digest) => digest.status === 'queued')
    .sort(byQueue);
  let free = Math.max(0, size - running.length);
  let computerFree = !running.some((digest) => digest.computer);
  const start: Digest[] = [];
  const waiting = new Map<string, Waiting>();
  for (const digest of queued.filter((job) => due(job, now))) {
    if (held) waiting.set(digest.id, 'held');
    else if (free === 0) waiting.set(digest.id, 'pool_full');
    else if (digest.computer && !computerFree)
      waiting.set(digest.id, 'computer_busy');
    else {
      start.push(digest);
      free -= 1;
      if (digest.computer) computerFree = false;
    }
  }
  const next = queued
    .flatMap((digest) =>
      digest.notBefore === undefined || due(digest, now)
        ? []
        : [at(digest.notBefore)]
    )
    .sort(Temporal.Instant.compare)[0];
  return { start, waiting, ...(next === undefined ? {} : { next }) };
};

/** A queued job's wait, as it is now: set while it waits, gone once it doesn't. */
export const waited = (
  digest: Digest,
  why: Waiting | undefined,
  now: Temporal.Instant
): Digest | undefined => {
  if (digest.status !== 'queued' || digest.waiting === why) return undefined;
  const { waiting: _, ...rest } = digest;
  return {
    ...rest,
    ...(why === undefined ? {} : { waiting: why }),
    updatedAt: iso(now),
  };
};

/** Runs on record as running under a boot that isn't this one: cut off by a restart. */
export const interrupted = (
  digests: readonly Digest[],
  bootId: string
): readonly Digest[] =>
  digests.filter(
    (digest) => digest.status === 'running' && digest.run?.bootId !== bootId
  );

/** 1 for the next to run, 2 for the one after, …; undefined if it isn't queued. */
export const queuePosition = (
  digests: readonly Digest[],
  id: string
): number | undefined => {
  const queued = digests
    .filter((digest) => digest.status === 'queued')
    .sort(byQueue);
  const index = queued.findIndex((digest) => digest.id === id);
  return index === -1 ? undefined : index + 1;
};

const expect = (digest: Digest, ...allowed: readonly Status[]): void => {
  if (!allowed.includes(digest.status))
    throw new Error(
      `${digest.id} is ${digest.status}, not ${allowed.join(' or ')}`
    );
};

/** The job's run starts: it holds the slot. */
export const claim = (
  digest: Digest,
  bootId: string,
  now: Temporal.Instant
): Digest => {
  expect(digest, 'queued');
  const { waiting: _, ...rest } = digest;
  return {
    ...rest,
    status: 'running',
    attempts: digest.attempts + 1,
    run: { bootId, startedAt: iso(now) },
    updatedAt: iso(now),
  };
};

/** The "on it" line's delivery, once it was posted (or wasn't). */
export const acknowledged = (
  digest: Digest,
  ack: Delivery,
  now: Temporal.Instant
): Digest => ({ ...digest, ack, updatedAt: iso(now) });

/**
 * A report the run made. A blocker opens what the job waits on; anything
 * after it (a milestone, the final word) says the run got past it. A report
 * the same `at`, kind and text as a pending one on record replaces it, once
 * its delivery is known.
 */
export const reported = (
  digest: Digest,
  report: Report,
  now: Temporal.Instant
): Digest => {
  // Only a pending report is ever written again (once its delivery is
  // known): a repeat of a line already settled is a report of its own.
  const same = (earlier: Report): boolean =>
    earlier.delivery.status === 'pending' &&
    earlier.at === report.at &&
    earlier.kind === report.kind &&
    earlier.text === report.text;
  const reports = digest.reports.some(same)
    ? digest.reports.map((earlier) => (same(earlier) ? report : earlier))
    : [...digest.reports, report].sort((a, b) =>
        Temporal.Instant.compare(at(a.at), at(b.at))
      );
  const latest = reports.at(-1);
  const { blocker: _, ...rest } = digest;
  // A blocker kept back as a repeat of the one posted before it is still
  // waiting on that post: a reply in its thread answers it.
  // The post it waits on: its own, or, for a repeat kept back, the one
  // posted before it (its message, and when it went out, so an answer
  // between the two still counts).
  const postedAs = (
    blocker: Report
  ): { readonly messageId: string; readonly at: string } | undefined => {
    if (blocker.delivery.status === 'posted')
      return { messageId: blocker.delivery.messageId, at: blocker.at };
    const earlier = reports
      .filter(
        (report) =>
          report.kind === 'blocker' &&
          report.text === blocker.text &&
          report.delivery.status === 'posted'
      )
      .at(-1);
    return earlier?.delivery.status === 'posted'
      ? { messageId: earlier.delivery.messageId, at: earlier.at }
      : undefined;
  };
  const posted = latest?.kind === 'blocker' ? postedAs(latest) : undefined;
  const blocker: Blocker | undefined =
    latest?.kind === 'blocker'
      ? posted === undefined
        ? { text: latest.text, at: latest.at }
        : { text: latest.text, at: posted.at, messageId: posted.messageId }
      : undefined;
  return {
    ...rest,
    reports,
    ...(blocker === undefined ? {} : { blocker }),
    updatedAt: iso(now),
  };
};

/** The final word the run gave, if any. */
export const finalOf = (digest: Digest): Report | undefined =>
  digest.reports.find(({ kind }) => kind === 'final');

/**
 * How a run that has ended leaves the job: its final word decides, even
 * over a cancel asked for while it was ending (the run finished first);
 * without one, a cancel ends it cancelled; an open blocker that was posted
 * where someone asked means it waits on a person; otherwise it failed, and
 * the agent's process says so for it (`fallback`).
 */
export const endingOf = (
  digest: Digest,
  woke: 'done' | 'failed' | 'timed_out'
): Exclude<RunOutcome, 'lost'> => {
  const final = finalOf(digest);
  if (final !== undefined) return final.outcome ?? 'done';
  if (digest.cancel !== undefined) return 'cancelled';
  // Waiting is only for a blocker someone saw and can answer: one nobody
  // was told of would wait forever, so the run failed and says so.
  if (digest.blocker?.messageId !== undefined && digest.asker !== undefined)
    return 'blocked';
  return woke === 'done' ? 'failed' : woke;
};

/**
 * Whether an answer came in after the open blocker was posted (while the run
 * was still ending). A blocker the run said still stands waits on its post
 * from before the run: the answer that started the run isn't one.
 */
export const answeredSinceBlocker = (digest: Digest): boolean => {
  const blocker = digest.blocker;
  if (blocker === undefined) return false;
  const started = digest.run?.startedAt;
  return digest.answers.some(
    ({ at: when }) =>
      Temporal.Instant.compare(at(when), at(blocker.at)) >= 0 &&
      (started === undefined ||
        Temporal.Instant.compare(at(when), at(started)) > 0)
  );
};

/** Whether the agent's process must post the final word for a run ending this way. */
export const needsFallback = (digest: Digest, outcome: RunOutcome): boolean =>
  finalOf(digest) === undefined &&
  outcome !== 'blocked' &&
  outcome !== 'lost' &&
  outcome !== 'cancelled';

/** The run ended. The slot is free again. */
export const ended = (
  digest: Digest,
  outcome: Exclude<RunOutcome, 'lost'>,
  now: Temporal.Instant,
  fallback?: Delivery
): Digest => {
  expect(digest, 'running');
  // Answered while the run was still ending: no wait, back in its place.
  const answered = outcome === 'blocked' && answeredSinceBlocker(digest);
  const status: Status = match(outcome)
    .with('done', () => 'done' as const)
    .with('blocked', () => (answered ? 'queued' : 'blocked'))
    .with('cancelled', () => 'cancelled' as const)
    .with('failed', 'timed_out', 'paused', () => 'failed' as const)
    .exhaustive();
  // The blocker an answer resumes it from is the one open now; a job that
  // waits or finishes keeps none, so a later run never goes back to an old one.
  const { blocker, answeredBlocker: _, ...rest } = digest;
  const kept = {
    ...rest,
    ...(answered
      ? blocker === undefined
        ? {}
        : { answeredBlocker: blocker }
      : blocker === undefined
        ? {}
        : { blocker }),
  };
  // A run that finished first keeps its own end: a cancel asked for as it
  // ended came too late, and leaves no trace.
  const { cancel: __, ...uncancelled } = kept;
  return {
    ...(outcome === 'cancelled' ? kept : uncancelled),
    status,
    ...(digest.run === undefined
      ? {}
      : {
          run: {
            ...digest.run,
            endedAt: iso(now),
            outcome,
            ...(fallback === undefined ? {} : { fallback }),
          },
        }),
    updatedAt: iso(now),
  };
};

/** How many runs a job gets before a restart's loss fails it. */
export const maxAttempts = 2;

/**
 * A run a restart cut off. The job goes back to its place in the queue to
 * pick up from its reports, unless it has had its runs; then it failed, and
 * the agent's process says so (`fallback`).
 */
export const lost = (
  digest: Digest,
  now: Temporal.Instant,
  fallback?: Delivery
): Digest => {
  expect(digest, 'running');
  const retry = digest.attempts < maxAttempts;
  return {
    ...digest,
    status: retry ? 'queued' : 'failed',
    ...(digest.run === undefined
      ? {}
      : {
          run: {
            ...digest.run,
            endedAt: iso(now),
            outcome: 'lost',
            ...(fallback === undefined ? {} : { fallback }),
          },
        }),
    updatedAt: iso(now),
  };
};

/** Someone answered the blocker: the job goes back to its own place in the queue. */
export const resumed = (
  digest: Digest,
  messageId: string,
  now: Temporal.Instant
): Digest => {
  expect(digest, 'blocked');
  const { blocker, answeredBlocker: _, ...rest } = digest;
  return {
    ...rest,
    status: 'queued',
    ...(blocker === undefined ? {} : { answeredBlocker: blocker }),
    answers: [...digest.answers, { messageId, at: iso(now) }],
    updatedAt: iso(now),
  };
};

/**
 * Whether the run may say the blocker the job was resumed from still stands:
 * there is one, and the run has reported nothing since the answer.
 */
export const mayStandAgain = (digest: Digest): boolean => {
  const since = digest.answers.at(-1)?.at;
  if (digest.answeredBlocker === undefined || since === undefined) return false;
  return !digest.reports.some(
    ({ at: when }) => Temporal.Instant.compare(at(when), at(since)) > 0
  );
};

/**
 * The run says the blocker the job was resumed from still stands: it is put
 * on record unsaid, in its own words, and the job waits on its post again.
 */
export const standsAgain = (
  digest: Digest,
  reportedAt: string,
  now: Temporal.Instant
): Digest => {
  const blocker = digest.answeredBlocker;
  if (blocker === undefined) return digest;
  const { answeredBlocker: _, ...rest } = digest;
  return {
    ...rest,
    reports: [
      ...digest.reports,
      {
        kind: 'blocker',
        text: blocker.text,
        at: reportedAt,
        delivery: { status: 'coalesced' },
      },
    ],
    blocker,
    updatedAt: iso(now),
  };
};

/**
 * The run was refused for AI credits: the job waits in its place until
 * credits are back. The run doesn't count as one of its attempts, and
 * nothing is said for it: the owner hears it from `budget.ts`, a person who
 * asked hears the paused line (`events/handlers/paused.ts`).
 */
export const paused = (digest: Digest, now: Temporal.Instant): Digest => {
  expect(digest, 'running');
  return {
    ...digest,
    status: 'paused',
    attempts: Math.max(0, digest.attempts - 1),
    pausedAt: iso(now),
    ...(digest.run === undefined
      ? {}
      : { run: { ...digest.run, endedAt: iso(now), outcome: 'paused' } }),
    updatedAt: iso(now),
  };
};

/**
 * Credits are back (`usage.restored`): a paused job goes back to its own
 * place in the queue. Every paused job does, whenever the pause began: one
 * still out of credits is refused once more and pauses again, where a
 * filter could leave a job paused for good.
 */
export const unpaused = (
  digest: Digest,
  now: Temporal.Instant
): Digest | undefined => {
  if (digest.status !== 'paused') return undefined;
  const { pausedAt: _, ...rest } = digest;
  return { ...rest, status: 'queued', updatedAt: iso(now) };
};

/**
 * Someone answered a running job's open blocker before its run ended: the
 * answer is kept, and the run's end puts the job straight back in line.
 */
export const answeredWhileRunning = (
  digest: Digest,
  messageId: string,
  now: Temporal.Instant
): Digest => {
  expect(digest, 'running');
  if (digest.answers.some((answer) => answer.messageId === messageId))
    return digest;
  return {
    ...digest,
    answers: [...digest.answers, { messageId, at: iso(now) }],
    updatedAt: iso(now),
  };
};

/**
 * A cancel asked for while a run is going: kept on the job, so the run's
 * end makes it cancelled. The first one asked for stands.
 */
export const cancelAsked = (
  digest: Digest,
  reason: CancelReason,
  now: Temporal.Instant
): Digest => {
  expect(digest, 'running');
  if (digest.cancel !== undefined) return digest;
  return {
    ...digest,
    cancel: { ...reason, at: iso(now) },
    updatedAt: iso(now),
  };
};

/**
 * Called off with no run of it going (queued, blocked, paused, or a run a
 * restart cut off): it is over at once and never runs. What it waited on
 * goes with it.
 */
export const cancelled = (
  digest: Digest,
  reason: CancelReason,
  now: Temporal.Instant
): Digest => {
  if (finished(digest)) return digest;
  const { blocker: _, waiting: __, pausedAt: ___, ...rest } = digest;
  return {
    ...rest,
    status: 'cancelled',
    cancel: digest.cancel ?? { ...reason, at: iso(now) },
    ...(digest.status !== 'running' || digest.run === undefined
      ? {}
      : { run: { ...digest.run, endedAt: iso(now), outcome: 'cancelled' } }),
    updatedAt: iso(now),
  };
};

/** A message that may answer a blocked job. */
export type Incoming = {
  readonly channelId: string;
  readonly messageId: string;
  /** When it was posted: only a message after the blocker answers it. */
  readonly at: string;
  /** The thread it is in, if any. */
  readonly root?: string;
};

export type Match =
  | {
      readonly kind: 'resume';
      readonly job: Digest;
      readonly match: 'thread' | 'only';
    }
  /** More than one job waits in this conversation: the reply run decides. */
  | { readonly kind: 'ambiguous'; readonly jobs: readonly Digest[] }
  | { readonly kind: 'none' };

/**
 * Whether a person's message answers a blocked job, without asking a model:
 * a reply in the thread of the job's blocker (or of the job's own thread)
 * answers that job; a message outside any thread answers the only job
 * blocked in that conversation. A reply in another thread answers nothing,
 * and with several jobs waiting the reply run judges.
 */
export const matchAnswer = (
  digests: readonly Digest[],
  message: Incoming
): Match => {
  // Waiting on a person: blocked, or still running on an open blocker it
  // has posted (the run is ending, and the answer must not be lost).
  const here = digests.filter(
    (digest) =>
      (digest.status === 'blocked' ||
        (digest.status === 'running' &&
          digest.blocker?.messageId !== undefined)) &&
      digest.asker?.channelId === message.channelId &&
      digest.blocker !== undefined &&
      // Only what came after the blocker, and only once: a replayed or
      // older message never resumes a job.
      Temporal.Instant.compare(at(message.at), at(digest.blocker.at)) > 0 &&
      !digest.answers.some(({ messageId }) => messageId === message.messageId)
  );
  if (here.length === 0) return { kind: 'none' };
  if (message.root !== undefined) {
    const threaded = here.filter(
      (digest) =>
        digest.blocker?.messageId === message.root ||
        digest.asker?.root === message.root
    );
    const [only] = threaded;
    if (threaded.length === 1 && only !== undefined)
      return { kind: 'resume', job: only, match: 'thread' };
    // A reply in another thread isn't for a job waiting outside it.
    return threaded.length > 1
      ? { kind: 'ambiguous', jobs: threaded }
      : { kind: 'none' };
  }
  const [only] = here;
  if (here.length === 1 && only !== undefined)
    return { kind: 'resume', job: only, match: 'only' };
  return { kind: 'ambiguous', jobs: here };
};

const minutesSince = (text: string, now: Temporal.Instant): number =>
  Math.max(0, Math.round(now.since(at(text)).total('minutes')));

/** How long finished jobs stay in what a wake is shown. */
export const recentlyFinished = Temporal.Duration.from({ hours: 1 });

const ordinal = (n: number): string => {
  const tens = n % 100;
  if (tens >= 11 && tens <= 13) return `${n}th`;
  return `${n}${{ 1: 'st', 2: 'nd', 3: 'rd' }[n % 10] ?? 'th'}`;
};

/** Why a due job waits, in words. */
const waitingText: Readonly<Record<Waiting, string>> = {
  pool_full:
    'waiting for a free place (as many tasks as run at once are running)',
  computer_busy: 'waiting for the computer',
  held: 'held: no new task starts past the spending cap',
};

/**
 * The jobs as a wake sees them, so a reply can say what is going on from the
 * job's own record: running (since when), queued (in which place, behind
 * what), blocked (on what), or finished within the hour, each with its
 * latest update. "None." when there are none.
 */
export const statusText = (
  digests: readonly Digest[],
  now: Temporal.Instant
): string => {
  const ordered = [...digests].sort(byQueue);
  const lines = ordered.flatMap((digest) => {
    if (
      finished(digest) &&
      Temporal.Duration.compare(
        now.since(at(digest.updatedAt)),
        recentlyFinished
      ) > 0
    )
      return [];
    const where =
      digest.asker === undefined
        ? 'nobody waiting'
        : `for channel ${digest.asker.channelId}${digest.asker.root === undefined ? '' : `, thread ${digest.asker.root}`}`;
    const state = match(digest.status)
      .with(
        'running',
        () =>
          `running for ${minutesSince(digest.run?.startedAt ?? digest.updatedAt, now)} min`
      )
      .with('queued', () => {
        const place = queuePosition(digests, digest.id) ?? 1;
        const why =
          digest.waiting === undefined
            ? ''
            : `, ${waitingText[digest.waiting]}`;
        const answer = digest.answers.at(-1);
        // A reply run that sees this knows the message it is answering
        // already resumed the job, and doesn't do the work itself.
        const resumedBy =
          answer === undefined
            ? ''
            : `, resumed by message ${answer.messageId}`;
        return `queued, ${ordinal(place)} in line${why}${resumedBy}`;
      })
      .with(
        'blocked',
        () =>
          `blocked ${minutesSince(digest.blocker?.at ?? digest.updatedAt, now)} min, waiting on: ${JSON.stringify(digest.blocker?.text ?? '')}`
      )
      .with(
        'paused',
        () =>
          `paused ${minutesSince(digest.pausedAt ?? digest.updatedAt, now)} min, out of AI credits; it picks up on its own once credits are back, so don't redo it`
      )
      .with(
        'done',
        'failed',
        'cancelled',
        (status) => `${status} ${minutesSince(digest.updatedAt, now)} min ago`
      )
      .exhaustive();
    const latest = digest.reports.at(-1);
    const update =
      latest === undefined
        ? 'no update yet'
        : `last update ${minutesSince(latest.at, now)} min ago, ${latest.kind}: ${JSON.stringify(latest.text)}`;
    const tags = [
      ...(digest.priority === 'normal' ? [] : [digest.priority]),
      ...(digest.computer ? ['computer'] : []),
    ];
    const tagged = tags.length === 0 ? '' : ` [${tags.join(', ')}]`;
    return [
      `- ${digest.id} "${digest.label}"${tagged} (${where}): ${state}; ${update}`,
    ];
  });
  return lines.length === 0 ? 'None.' : lines.join('\n');
};
