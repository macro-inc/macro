/**
 * The wakes running now, on disk, so any process can find them: the
 * agent's own (a message for a running job, a change to the computer) and a
 * script's (`steerJob`, the CAPTCHA solver). The agent's process writes a
 * wake's file as it starts and removes it as it ends.
 *
 * A job's run is a wake the job runner asks for with the job's request, and
 * the event behind it doesn't say which job it is. So the runner files the
 * job under its request before it wakes (`expect`), and the wake that gets
 * that request records the job as its own as it starts (`expected`).
 */
import { z } from 'zod';
import { type Disk, readJson, writeJson } from '../../context/disk.ts';
import { jobsDirectory } from './config.ts';
import { safeId } from './notes.ts';

/** The job a wake is doing, when it is one handed over with `doLater`. */
export const Job = z.object({
  taskId: z.string(),
  label: z.string(),
  /** The conversation it reports back in, and the thread in it. */
  channelId: z.string().optional(),
  root: z.string().optional(),
});
export type Job = z.infer<typeof Job>;

export const Running = z.object({
  wakeId: z.string(),
  /** The event that started the wake. */
  event: z.string(),
  startedAt: z.string(),
  job: Job.optional(),
});
export type Running = z.infer<typeof Running>;

export type RunningWakes = {
  readonly started: (running: Running) => Promise<void>;
  readonly ended: (wakeId: string) => Promise<void>;
  /** This wake, if it is running. */
  readonly get: (wakeId: string) => Promise<Running | undefined>;
  /** Every wake running now, oldest first. */
  readonly all: () => Promise<readonly Running[]>;
  /** The wake doing this job, if one is running. */
  readonly job: (taskId: string) => Promise<Running | undefined>;
  /** The job runner, before it wakes for a job: the wake asked `request` is this job's. */
  readonly expect: (request: string, job: Job) => Promise<void>;
  /** The job a wake asked `request` does, if the runner filed one. */
  readonly expected: (request: string) => Promise<Job | undefined>;
  /** The job runner, once that wake ended. */
  readonly unexpect: (request: string) => Promise<void>;
  /** At startup, before any wake: nothing a process before this one started is running. Returns how many records there were. */
  readonly reset: () => Promise<number>;
};

const suffix = '.json';

export const runningWakes = ({
  disk,
  join,
  directory,
  requestKey,
}: {
  readonly disk: Pick<Disk, 'read' | 'write' | 'list' | 'remove'>;
  readonly join: (...parts: readonly string[]) => string;
  readonly directory: string;
  /** Names a request as a file: a digest of it, so the request itself never sits on disk twice. */
  readonly requestKey: (request: string) => string;
}): RunningWakes => {
  const file = (wakeId: string) => {
    if (!safeId(wakeId)) throw new Error(`wakeId: not an id: ${wakeId}`);
    return join(directory, `${wakeId}${suffix}`);
  };
  const all = async (): Promise<readonly Running[]> =>
    (
      await Promise.all(
        (
          await disk.list(directory)
        )
          .filter((name) => name.endsWith(suffix))
          .map((name) => readJson(disk, join(directory, name), Running))
      )
    )
      .flatMap((running) => (running === undefined ? [] : [running]))
      .sort((a, b) =>
        Temporal.Instant.compare(
          Temporal.Instant.from(a.startedAt),
          Temporal.Instant.from(b.startedAt)
        )
      );
  return {
    started: (running) => writeJson(disk, file(running.wakeId), running),
    ended: (wakeId) => disk.remove(file(wakeId)),
    get: (wakeId) => readJson(disk, file(wakeId), Running),
    all,
    job: async (taskId) =>
      (await all()).find((running) => running.job?.taskId === taskId),
    expect: (request, job) =>
      writeJson(
        disk,
        join(directory, jobsDirectory, `${requestKey(request)}${suffix}`),
        job
      ),
    expected: (request) =>
      readJson(
        disk,
        join(directory, jobsDirectory, `${requestKey(request)}${suffix}`),
        Job
      ),
    unexpect: (request) =>
      disk.remove(
        join(directory, jobsDirectory, `${requestKey(request)}${suffix}`)
      ),
    reset: async () => {
      const count = (await disk.list(directory)).filter((name) =>
        name.endsWith(suffix)
      ).length;
      await disk.remove(directory);
      return count;
    },
  };
};
