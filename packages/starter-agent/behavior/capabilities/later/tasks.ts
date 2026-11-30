/**
 * A handed-over task's record, so nobody waiting on it is left in silence:
 * the acknowledgement posted once it was saved, the run's state, and what
 * the run reported (a milestone, a blocker, one final word), each with
 * whether it reached the conversation. Three writers, three kinds of file,
 * so no file has two: whoever handed the task over writes `task.json`, the
 * agent's own process writes `run.json` as the run starts and ends, and the
 * run's scripts write one file per report.
 */
import type { Clock } from '@macro-inc/muppet/utilities/time';
import { isoText } from '@macro-inc/muppet/utilities/time';
import { z } from 'zod';
import { type Disk, readJson, writeJson } from '../../context/disk.ts';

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

export const Task = z.object({
  id: z.string(),
  label: z.string(),
  channelId: z.string().optional(),
  root: z.string().optional(),
  queuedAt: z.string(),
  /** The "on it" line, posted only once the task was saved. */
  ack: Delivery.optional(),
});
export type Task = z.infer<typeof Task>;

export const Run = z.object({
  status: z.enum(['running', 'finished']),
  startedAt: z.string(),
  endedAt: z.string().optional(),
  /** How the run ended: done, failed, timed out, or lost to a restart. */
  outcome: z.enum(['done', 'failed', 'timed_out', 'lost']).optional(),
  /** The final word, when the agent's process had to say it for the run. */
  fallback: Delivery.optional(),
  /** When a notice that the run had gone quiet was last posted. */
  quietNoticeAt: z.string().optional(),
});
export type Run = z.infer<typeof Run>;

export const Report = z.object({
  kind: z.enum(['milestone', 'blocker', 'final']),
  text: z.string(),
  /** A final report's outcome. */
  outcome: z.enum(['done', 'failed']).optional(),
  at: z.string(),
  delivery: Delivery,
});
export type Report = z.infer<typeof Report>;

/** Everything recorded about one task. */
export type Record = {
  readonly task: Task;
  readonly run?: Run;
  /** Oldest first. */
  readonly reports: readonly Report[];
};

const taskFile = 'task.json';
const runFile = 'run.json';
const reportsDirectory = 'reports';

/** A task id names a directory: anything that looks like a path is refused. */
export const safeId = (id: string): boolean => /^[A-Za-z0-9_-]+$/.test(id);

const byTime = (a: { at: string }, b: { at: string }): number =>
  Temporal.Instant.compare(
    Temporal.Instant.from(a.at),
    Temporal.Instant.from(b.at)
  );

export type Tasks = ReturnType<typeof tasks>;

/** The task records, under `directory`, one directory per task. */
export const tasks = ({
  disk,
  join,
  directory,
  clock,
  id,
}: {
  readonly disk: Pick<Disk, 'read' | 'write' | 'list' | 'remove'>;
  readonly join: (...parts: readonly string[]) => string;
  readonly directory: string;
  readonly clock: Clock;
  /** A name no report has had before. */
  readonly id: () => string;
}) => {
  const folder = (taskId: string): string => {
    if (!safeId(taskId)) throw new Error(`taskId: not a task id: ${taskId}`);
    return join(directory, taskId);
  };
  const read = async (taskId: string): Promise<Record | undefined> => {
    const here = folder(taskId);
    const task = await readJson(disk, join(here, taskFile), Task);
    if (task === undefined) return undefined;
    const run = await readJson(disk, join(here, runFile), Run);
    const reportsFolder = join(here, reportsDirectory);
    const reports = (
      await Promise.all(
        (
          await disk.list(reportsFolder)
        ).map((name) => readJson(disk, join(reportsFolder, name), Report))
      )
    )
      .flatMap((report) => (report === undefined ? [] : [report]))
      .sort(byTime);
    return { task, ...(run === undefined ? {} : { run }), reports };
  };
  return {
    read,
    /** Every task on record, oldest first. */
    all: async (): Promise<readonly Record[]> =>
      (
        await Promise.all(
          (
            await disk.list(directory)
          )
            .filter(safeId)
            .map((taskId) => read(taskId))
        )
      )
        .flatMap((record) => (record === undefined ? [] : [record]))
        .sort((a, b) =>
          byTime({ at: a.task.queuedAt }, { at: b.task.queuedAt })
        ),
    /** Written by whoever handed the task over. */
    saveTask: (task: Task): Promise<void> =>
      writeJson(disk, join(folder(task.id), taskFile), task),
    /** Written by the agent's own process. */
    saveRun: (taskId: string, run: Run): Promise<void> =>
      writeJson(disk, join(folder(taskId), runFile), run),
    /**
     * Written by the run's scripts, one file each. `file`, from an earlier
     * call, writes the same report again: a pending one, once it is posted.
     */
    addReport: async (
      taskId: string,
      report: Omit<Report, 'at'>,
      earlier?: { readonly file: string; readonly at: string }
    ): Promise<Report & { readonly file: string }> => {
      const file = earlier?.file ?? `${id()}.json`;
      const recorded = { ...report, at: earlier?.at ?? isoText(clock.now()) };
      await writeJson(
        disk,
        join(folder(taskId), reportsDirectory, file),
        recorded
      );
      return { ...recorded, file };
    },
    remove: (taskId: string): Promise<void> => disk.remove(folder(taskId)),
  };
};

/**
 * Runs `work` for a task once whatever the agent's process is already doing
 * for it has finished: the end of its run and a quiet check never
 * interleave, so neither writes back a record the other has moved on from.
 */
export const forTask = async <Value>(
  locks: Map<string, Promise<unknown>>,
  taskId: string,
  work: () => Promise<Value>
): Promise<Value> => {
  // What is kept in `locks` never rejects, so awaiting it only waits.
  const before = locks.get(taskId);
  const mine = (async () => {
    await before;
    return work();
  })();
  const settled = (async () => {
    try {
      await mine;
    } catch {
      // The caller hears of it; the next one only waits.
    }
  })();
  locks.set(taskId, settled);
  try {
    return await mine;
  } finally {
    if (locks.get(taskId) === settled) locks.delete(taskId);
  }
};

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

/** The final word the run gave, if any. */
export const finalOf = (record: Record): Report | undefined =>
  record.reports.find(({ kind }) => kind === 'final');

/** How a run ended, for the record and the final word said for it. */
export type Ending = 'done' | 'failed' | 'timed_out' | 'lost';

/** What the agent's process says when a run ended without its final word. */
export const fallbackText = (label: string, ending: Ending): string => {
  const why = {
    done: 'I stopped before finishing',
    failed: 'something went wrong on my side and I stopped',
    timed_out: 'I ran out of time and stopped',
    lost: 'I was restarted while working on it',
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
export const lastActivity = (record: Record): Temporal.Instant | undefined => {
  const times = [
    record.run?.startedAt,
    record.run?.quietNoticeAt,
    ...record.reports.filter(seen).map(({ at }) => at),
  ].flatMap((at) => (at === undefined ? [] : [Temporal.Instant.from(at)]));
  return times.sort(Temporal.Instant.compare).at(-1);
};

const minutesSince = (at: string, now: Temporal.Instant): number =>
  Math.max(
    0,
    Math.round(now.since(Temporal.Instant.from(at)).total('minutes'))
  );

/** How long finished tasks stay in what a wake is shown. */
export const recentlyFinished = Temporal.Duration.from({ hours: 1 });

/**
 * The tasks as a wake sees them, so a reply can say what is going on from
 * the task's own record: waiting, running (since when, the latest update),
 * or finished within the hour. "None." when there are none.
 */
export const statusText = (
  records: readonly Record[],
  now: Temporal.Instant
): string => {
  const lines = records.flatMap((record) => {
    const { task, run, reports } = record;
    if (
      run?.status === 'finished' &&
      run.endedAt !== undefined &&
      Temporal.Duration.compare(
        now.since(Temporal.Instant.from(run.endedAt)),
        recentlyFinished
      ) > 0
    )
      return [];
    const where =
      task.channelId === undefined
        ? 'nobody waiting'
        : `for channel ${task.channelId}${task.root === undefined ? '' : `, thread ${task.root}`}`;
    const state =
      run === undefined
        ? `waiting to start (queued ${minutesSince(task.queuedAt, now)} min ago)`
        : run.status === 'running'
          ? `running for ${minutesSince(run.startedAt, now)} min`
          : `finished ${minutesSince(run.endedAt ?? run.startedAt, now)} min ago (${run.outcome ?? 'done'})`;
    const latest = reports.at(-1);
    const update =
      latest === undefined
        ? 'no update yet'
        : `last update ${minutesSince(latest.at, now)} min ago, ${latest.kind}: ${JSON.stringify(latest.text)}`;
    return [`- ${task.id} "${task.label}" (${where}): ${state}; ${update}`];
  });
  return lines.length === 0 ? 'None.' : lines.join('\n');
};
