/**
 * What a job says to whoever waits on it, and when: which reports are
 * posted, the line the agent's process says when a run ends without its
 * final word, and the notice that a run has gone quiet. Pure.
 */
import type { Digest, Report, RunOutcome } from './digest.ts';

/** The least time between two posted milestones: more often is noise. */
export const milestoneGap = Temporal.Duration.from({ minutes: 10 });

/**
 * Whether a report should be posted now: a blocker always is (unless it
 * repeats the last one word for word), a milestone only once enough time has
 * passed since the last posted update, and a final word always.
 */
export const shouldPost = (
  kind: Report['kind'],
  text: string,
  earlier: readonly Report[],
  now: Temporal.Instant
): boolean => {
  const posted = earlier.filter(({ delivery }) => delivery.status === 'posted');
  const last = posted.at(-1);
  if (kind === 'final') return true;
  if (kind === 'blocker')
    return !(last?.kind === 'blocker' && last.text === text);
  if (last === undefined) return true;
  return (
    Temporal.Duration.compare(
      now.since(Temporal.Instant.from(last.at)),
      milestoneGap
    ) >= 0
  );
};

/** What the agent's process says when a run ended without its final word. */
export const fallbackText = (
  label: string,
  ending: Exclude<RunOutcome, 'blocked' | 'paused' | 'cancelled'>
): string => {
  const why = {
    done: 'I stopped before finishing',
    failed: 'something went wrong on my side and I stopped',
    timed_out: 'I ran out of time and stopped',
    lost: 'I was restarted while working on it, more than once',
  }[ending];
  return `About "${label}": ${why}, so it isn't done. Tell me if you'd like me to try again.`;
};

/** What a run that has gone quiet says, so the silence is never mistaken for work. */
export const quietText = (label: string, minutes: number): string =>
  `Still on "${label}", but I haven't made visible progress in ${minutes} minutes. I'll tell you when I'm past it or if I'm stuck.`;

/** Reports whoever waits may have seen: not those kept back or that failed to post. */
const seen = (report: Report): boolean =>
  report.delivery.status !== 'coalesced' && report.delivery.status !== 'failed';

/** When the run last showed a sign of life: its start, a quiet notice, or its latest report that may have been seen. */
export const lastActivity = (
  digest: Pick<Digest, 'run' | 'reports'>
): Temporal.Instant | undefined => {
  const startedAt = digest.run?.startedAt;
  const times = [
    startedAt,
    digest.run?.quietNoticeAt,
    ...digest.reports
      .filter(seen)
      // Only this run's reports: an earlier run's say nothing about this one.
      .filter(
        ({ at }) =>
          startedAt === undefined ||
          Temporal.Instant.compare(
            Temporal.Instant.from(at),
            Temporal.Instant.from(startedAt)
          ) >= 0
      )
      .map(({ at }) => at),
  ].flatMap((at) => (at === undefined ? [] : [Temporal.Instant.from(at)]));
  return times.sort(Temporal.Instant.compare).at(-1);
};

/**
 * What a run of a job is asked: the job's own request, and, when it isn't
 * the first run, what happened before, so it picks up instead of starting
 * over.
 */
export const runRequest = (digest: Digest): string => {
  const earlier = digest.reports.filter(({ kind }) => kind !== 'final');
  const lines: string[] = [digest.request];
  // The job as it was before this run claimed it: any run before means this one picks up.
  if (digest.attempts > 0 || digest.answers.length > 0) {
    lines.push(
      '',
      "This isn't the first run of this task. Pick up where it left off; check before repeating anything that has an effect (a message sent, a form submitted, a purchase)."
    );
    if (earlier.length > 0)
      lines.push(
        'What was reported so far:',
        ...earlier.map(
          ({ kind, text, at }) => `- ${at} ${kind}: ${JSON.stringify(text)}`
        )
      );
    if (digest.run?.outcome === 'lost')
      lines.push('The last run was cut off by a restart.');
    const answer = digest.answers.at(-1);
    if (answer !== undefined && digest.asker !== undefined)
      lines.push(
        `Your blocker was answered: read message ${answer.messageId} in channel ${digest.asker.channelId}, then continue. If it is about something else, your blocker still stands: report it with stillWaiting: true before reporting anything else, which posts nothing, and end the run.`
      );
  }
  return lines.join('\n');
};
