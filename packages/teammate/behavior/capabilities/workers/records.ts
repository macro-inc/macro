/**
 * What the agent keeps of its workers on disk. Macro holds the truth (the
 * sessions, their task links, which are registered as the agent's work);
 * this is only what Macro can't say: which task and name each session was
 * started for, and what the watch last reported.
 *
 * Each file has one writer. A worker's record is written once, by the
 * process that started it (a script's, usually), and its stop note once, by
 * the one that stopped it; what the watch has seen is written only by the
 * agent's own process, which runs the watch.
 */
import { z } from 'zod';
import type { Disk } from '../../context/disk.ts';
import { readJson, writeJson } from '../../context/disk.ts';

export const WorkerRecord = z.object({
  /** What the agent and its people call the worker: the task's short name and a few words. */
  name: z.string().min(1),
  sessionId: z.string().min(1),
  taskId: z.string().min(1),
  /** When it was started (ISO instant). */
  startedAt: z.string().refine((text) => {
    try {
      Temporal.Instant.from(text);
      return true;
    } catch {
      return false;
    }
  }, 'not an instant'),
  /** Where it runs; absent on records from before there was a choice: Macro's. */
  on: z.enum(['macro', 'computer']).optional(),
  /** The trace of its start (W3C `traceparent`). */
  traceparent: z.string().optional(),
});
export type WorkerRecord = z.infer<typeof WorkerRecord>;

const Seen = z.object({ fingerprint: z.string() });

const extension = '.json';

export type Records = {
  readonly add: (record: WorkerRecord) => Promise<void>;
  readonly all: () => Promise<readonly WorkerRecord[]>;
  /** What the watch last reported for a session, if it has. */
  readonly seen: (sessionId: string) => Promise<string | undefined>;
  readonly setSeen: (sessionId: string, fingerprint: string) => Promise<void>;
  /** Notes that the agent stopped this worker itself, so its end isn't news to it. */
  readonly markStopped: (sessionId: string) => Promise<void>;
  readonly stopped: (sessionId: string) => Promise<boolean>;
  /** Takes the note back, when the stop didn't happen. */
  readonly unmarkStopped: (sessionId: string) => Promise<void>;
};

/** Records as files: one per worker under `started`, one per followed session under `seen`. */
export const diskRecords = ({
  disk,
  join,
  started,
  seen,
  stops,
}: {
  readonly disk: Disk;
  readonly join: (...parts: readonly string[]) => string;
  /** Where workers' records go: durable, they say what was started for what. */
  readonly started: string;
  /** Where the watch keeps what it has reported: volatile. */
  readonly seen: string;
  /** Where stopWorker notes the workers the agent stopped. */
  readonly stops: string;
}): Records => {
  const ids = async (directory: string) =>
    (await disk.list(directory))
      .filter((name) => name.endsWith(extension))
      .map((name) => name.slice(0, -extension.length));
  const file = (directory: string, sessionId: string) => {
    // A session id is a UUID; anything else would name a path elsewhere.
    if (!/^[0-9a-fA-F-]+$/.test(sessionId))
      throw new Error('sessionId: not a session id');
    return join(directory, `${sessionId}${extension}`);
  };
  return {
    add: (record) => writeJson(disk, file(started, record.sessionId), record),
    all: async () =>
      (
        await Promise.all(
          (
            await ids(started)
          ).map((id) => readJson(disk, file(started, id), WorkerRecord))
        )
      ).flatMap((record) => (record === undefined ? [] : [record])),
    seen: async (sessionId) =>
      (await readJson(disk, file(seen, sessionId), Seen))?.fingerprint,
    setSeen: (sessionId, fingerprint) =>
      writeJson(disk, file(seen, sessionId), { fingerprint }),
    markStopped: (sessionId) =>
      writeJson(disk, file(stops, sessionId), { stopped: true }),
    stopped: (sessionId) => disk.exists(file(stops, sessionId)),
    unmarkStopped: (sessionId) => disk.remove(file(stops, sessionId)),
  };
};
