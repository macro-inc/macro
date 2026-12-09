/**
 * "Am I stuck?": work that has gone stale, as a section of the heartbeat's
 * snapshot. The snapshot changes only when something happens, so a job that
 * stopped moving, or a wait nobody answered, would never wake the agent.
 * Each finding here carries its age as a bucket (over 30 minutes, 2 hours,
 * 8 hours, a day, then whole days), so the snapshot changes when something
 * gets older by a bucket, and at most once a day for anything a day old.
 * Pure: the facts are the caller's.
 */

import type { Status } from '@macro-inc/muppet/utilities/schedules';
import { match } from 'ts-pattern';
import type { Digest } from '../jobs/digest.ts';

export const stuckHeading = '## Is anything stuck?';

/** The event a stuck check's wake is for: its own, so it gets its own short profile. */
export const stuckEvent = 'stuckChecks';

/**
 * How often a check may wake the agent, and what it may spend: the same
 * guard as a diagnosis (`telemetry/diagnosis.ts` `withinLimits`).
 */
export const stuckLimits = {
  sameEvery: Temporal.Duration.from({ hours: 1 }),
  perDay: 6,
  spentShare: 0.8,
  budgetUsd: 0.5,
  maxTurns: 8,
  timeoutMs: 10 * 60_000,
} as const;

/** A check the heartbeat decided on: the request, what it is about, and the decision's trace, which its wake joins. */
export type StuckCheck = {
  readonly prompt: string;
  readonly kinds: readonly StuckKind[];
  readonly fresh: number;
  readonly traceparent?: string;
};

/** What kind of thing has gone stale. */
export type StuckKind =
  /** A job running with nothing said or done for a while. */
  | 'stalled'
  /** A job blocked on a person for over a day. */
  | 'blocked'
  /** A schedule whose firing is overdue. */
  | 'missed'
  /** A job whose run ended without its final word (no `finishTask`). */
  | 'unfinished'
  /** Commits that haven't reached the remote, or a committer that keeps failing. */
  | 'unpushed'
  /** A watch (a wait for mail or a code) whose file hasn't come. */
  | 'waiting';

export type Finding = {
  readonly kind: StuckKind;
  /** What it is about: a job's or schedule's id, or a fixed name. */
  readonly subject: string;
  /** Since when it has been stale. */
  readonly since: Temporal.Instant;
  /** One line about it, in our words and its typed fields. */
  readonly text: string;
};

const minute = 60_000;
const hour = 60 * minute;
const day = 24 * hour;

/** How old each kind must be before it is stuck. */
export const thresholds: Readonly<Record<StuckKind, number>> = {
  stalled: 30 * minute,
  blocked: day,
  // Long enough that schedules held up behind a slow one, and fired once
  // it ends, aren't taken for missed.
  missed: 2 * hour,
  unfinished: 0,
  unpushed: 30 * minute,
  waiting: 2 * hour,
};

/** How long a run that ended without its final word stays in the section. */
export const unfinishedShownMs = day;

/** The age buckets below a day, oldest last. */
const buckets: readonly (readonly [number, string])[] = [
  [30 * minute, 'over 30 min'],
  [2 * hour, 'over 2 h'],
  [8 * hour, 'over 8 h'],
];

/** An age as its bucket: the same for every age between two boundaries. */
export const ageBucket = (ms: number): string => {
  if (ms >= day) {
    const days = Math.floor(ms / day);
    return days === 1 ? 'over 1 day' : `over ${days} days`;
  }
  const found = buckets.filter(([at]) => ms >= at).at(-1);
  return found === undefined ? 'just now' : found[1];
};

const ageOf = (now: Temporal.Instant, since: Temporal.Instant): number =>
  now.since(since).total('milliseconds');

/**
 * What makes a finding a new one: its kind, subject and bucket. A line that
 * only got older within its bucket is the same. A run that ended without its
 * final word is over: it is new once, however old it gets.
 */
export const findingKey = (finding: Finding, now: Temporal.Instant): string =>
  `${finding.kind}:${finding.subject}:${
    finding.kind === 'unfinished'
      ? 'ended'
      : ageBucket(ageOf(now, finding.since))
  }`;

/** An instant the records hold; one that isn't throws, and the tick logs it. */
const instant = (text: string | undefined): Temporal.Instant | undefined =>
  text === undefined ? undefined : Temporal.Instant.from(text);

const quoted = (label: string): string => JSON.stringify(label.slice(0, 80));

/**
 * When a running job last did something: its start, or its latest report
 * of this run. A quiet notice isn't progress: it is said because there is
 * none.
 */
export const lastProgress = (
  digest: Pick<Digest, 'run' | 'reports'>
): Temporal.Instant | undefined => {
  const started = instant(digest.run?.startedAt);
  if (started === undefined) return undefined;
  return digest.reports
    .flatMap(({ at }) => {
      const reported = instant(at);
      return reported === undefined ? [] : [reported];
    })
    .reduce(
      (latest, at) => (Temporal.Instant.compare(at, latest) > 0 ? at : latest),
      started
    );
};

/** What the jobs say: stalled and long-blocked jobs, and runs that ended without their final word. */
export const jobFindings = (
  digests: readonly Digest[],
  now: Temporal.Instant
): readonly Finding[] =>
  digests.flatMap((digest): readonly Finding[] =>
    match(digest.status)
      .with('running', (): readonly Finding[] => {
        const since = lastProgress(digest);
        return since === undefined
          ? []
          : [
              {
                kind: 'stalled',
                subject: digest.id,
                since,
                text: `Job ${digest.id} ${quoted(digest.label)} is running and has reported nothing`,
              },
            ];
      })
      .with('blocked', (): readonly Finding[] => {
        const since = instant(digest.blocker?.at);
        return since === undefined
          ? []
          : [
              {
                kind: 'blocked',
                subject: digest.id,
                since,
                text: `Job ${digest.id} ${quoted(digest.label)} is blocked on a person's answer`,
              },
            ];
      })
      .with('done', 'failed', 'cancelled', (): readonly Finding[] => {
        const ended = instant(digest.run?.endedAt);
        return digest.run?.fallback === undefined ||
          ended === undefined ||
          ageOf(now, ended) > unfinishedShownMs
          ? []
          : [
              {
                kind: 'unfinished',
                subject: digest.id,
                since: ended,
                text: `Job ${digest.id} ${quoted(digest.label)} ended without its final word (no finishTask), so the asker got the fallback line`,
              },
            ];
      })
      // Paused for credits isn't stuck: the owner was told, and it resumes
      // when credits are back.
      .with('queued', 'paused', (): readonly Finding[] => [])
      .exhaustive()
  );

/** Schedules whose firing is overdue: due, not running, not paused. */
export const scheduleFindings = (
  statuses: readonly Status[]
): readonly Finding[] =>
  statuses.flatMap((status): readonly Finding[] => {
    const next = instant(status.next ?? undefined);
    if (next === undefined || status.paused || status.running) return [];
    return [
      {
        kind: 'missed',
        subject: status.name,
        since: next,
        text: `Schedule ${quoted(status.name)} (${status.when}) was due and hasn't fired${
          status.missed === undefined || status.missed === 0
            ? ''
            : `; ${status.missed} firings passed over`
        }`,
      },
    ];
  });

/** The repository's commits: the oldest one the remote doesn't have, and a committer that keeps failing. */
export const commitFindings = ({
  oldestUnpushed,
  failingSince,
}: {
  readonly oldestUnpushed: Temporal.Instant | undefined;
  readonly failingSince: Temporal.Instant | undefined;
}): readonly Finding[] => {
  const push: readonly Finding[] =
    oldestUnpushed === undefined
      ? []
      : [
          {
            kind: 'unpushed',
            subject: 'push',
            since: oldestUnpushed,
            text: 'Commits on main have not reached the remote',
          },
        ];
  const library: readonly Finding[] =
    failingSince === undefined
      ? []
      : [
          {
            kind: 'unpushed',
            subject: 'committer',
            since: failingSince,
            text: 'Committing what the library writes (jobs, sessions) keeps failing; see the heartbeat log',
          },
        ];
  return [...push, ...library];
};

/** Watches (waits for a file: mail, a code) by when the heartbeat first saw each. */
export const watchFindings = (
  watches: readonly { readonly name: string; readonly file: string }[],
  firstSeen: Readonly<Record<string, string>>
): readonly Finding[] =>
  watches.flatMap(({ name, file }): readonly Finding[] => {
    const since = instant(firstSeen[name]);
    return since === undefined
      ? []
      : [
          {
            kind: 'waiting',
            subject: name,
            since,
            text: `Watch ${quoted(name)} is still waiting for ${file}`,
          },
        ];
  });

/** The findings old enough to be stuck, oldest first. */
export const stuck = (
  findings: readonly Finding[],
  now: Temporal.Instant
): readonly Finding[] =>
  findings
    .filter((finding) => ageOf(now, finding.since) >= thresholds[finding.kind])
    .toSorted((a, b) => Temporal.Instant.compare(a.since, b.since));

/** The section: empty when nothing is stuck. */
export const stuckSection = (
  findings: readonly Finding[],
  now: Temporal.Instant
): string =>
  findings.length === 0
    ? ''
    : [
        stuckHeading,
        ...findings.map(
          (finding) =>
            `- [${ageBucket(ageOf(now, finding.since))}] ${finding.text}.`
        ),
      ].join('\n');

/**
 * Whether the section warrants a check: something new is stuck, or got a
 * bucket older. Things that got unstuck never wake.
 */
export const grew = (
  keys: readonly string[],
  before: readonly string[] | undefined
): readonly string[] => keys.filter((key) => !(before ?? []).includes(key));
