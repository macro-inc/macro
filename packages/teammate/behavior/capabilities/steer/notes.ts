/**
 * Notes: short texts for one job, which its running wake is shown between
 * its tool calls. Whoever has something for the job (a message in its
 * thread, a change to the computer it holds) adds a note; the job's wake
 * takes its notes after each tool call, or a script it runs takes them with
 * `checkMessages`. Notes are kept by job, not by wake: a job that stops on a
 * blocker and resumes, or is cut off by a restart and runs again, gets the
 * notes it hadn't read in its next run. One file per note, so two writers
 * never share a file, and a note is taken by renaming its file first, so of
 * two takers only one gets it. A note a job finished without taking is set
 * aside, never dropped: whoever left it finds it there and answers for the
 * job.
 */
import type { Clock } from '@macro-inc/muppet/utilities/time';
import { isoText } from '@macro-inc/muppet/utilities/time';
import { z } from 'zod';
import { type Disk, readJson, writeJson } from '../../context/disk.ts';

export const Note = z.object({
  id: z.string(),
  /** A message from a person, or a change to the agent's computer. */
  kind: z.enum(['message', 'computer']),
  at: z.string(),
  /** What the wake is shown, whole. */
  text: z.string(),
  /** The span that left it (W3C `traceparent`): telemetry only, never shown. */
  traceparent: z.string().optional(),
});
export type Note = z.infer<typeof Note>;

export type NewNote = Pick<Note, 'kind' | 'text' | 'traceparent'>;

/** Where a note is: still waiting for its job, set aside because the job finished first, or taken. */
export type NoteStatus = 'waiting' | 'orphaned' | 'taken';

export type Notes = {
  /** Leaves a note for a job; returns it. */
  readonly add: (jobId: string, note: NewNote) => Promise<Note>;
  /** Takes the job's notes, oldest first: each is returned to one taker only. */
  readonly take: (jobId: string) => Promise<readonly Note[]>;
  /** Where this note is now. */
  readonly status: (jobId: string, noteId: string) => Promise<NoteStatus>;
  /** The job has finished: sets aside every note it didn't take. Returns how many. */
  readonly orphan: (jobId: string) => Promise<number>;
  /** Takes one note its job finished without, so it is answered once; false if someone else did. */
  readonly claimOrphan: (jobId: string, noteId: string) => Promise<boolean>;
  /** Takes every note a job finished without, oldest first. */
  readonly orphans: (jobId: string) => Promise<readonly Note[]>;
  /** Puts notes taken from a finished job back, when they couldn't be answered. */
  readonly restoreOrphans: (
    jobId: string,
    notes: readonly Note[]
  ) => Promise<void>;
  /**
   * At startup, before any wake: a note a taker had claimed when the process
   * stopped, before it read it, goes back to waiting. Returns how many.
   */
  readonly recover: () => Promise<number>;
};

const pending = '.json';
const taken = '.taken';
/** A note being written: renamed to `pending` once whole. */
const draftSuffix = '.draft';

/** A job id or a note id names a file: anything that looks like a path is refused. */
export const safeId = (id: string): boolean => /^[A-Za-z0-9_-]+$/.test(id);

const checked = (id: string, what: string): string => {
  if (!safeId(id)) throw new Error(`${what}: not an id: ${id}`);
  return id;
};

const oldestFirst = (a: Note, b: Note): number =>
  Temporal.Instant.compare(
    Temporal.Instant.from(a.at),
    Temporal.Instant.from(b.at)
  ) || a.id.localeCompare(b.id);

/** Notes under `directory`, one directory per job; the ones set aside under `orphaned`. */
export const notes = ({
  disk,
  join,
  directory,
  orphaned,
  clock,
  id,
}: {
  readonly disk: Pick<Disk, 'read' | 'write' | 'list' | 'remove' | 'rename'>;
  readonly join: (...parts: readonly string[]) => string;
  readonly directory: string;
  readonly orphaned: string;
  readonly clock: Clock;
  /** A name no note has had before; sorts in the order notes are made (UUIDv7). */
  readonly id: () => string;
}): Notes => {
  const folder = (root: string, jobId: string) =>
    join(root, checked(jobId, 'jobId'));
  const file = (root: string, jobId: string, noteId: string, suffix: string) =>
    join(folder(root, jobId), `${checked(noteId, 'noteId')}${suffix}`);
  const names = async (root: string, jobId: string) =>
    (await disk.list(folder(root, jobId)))
      .filter((name) => name.endsWith(pending))
      .map((name) => name.slice(0, -pending.length))
      .filter(safeId);
  /** Takes one note under `root` by renaming it first; undefined if someone else did. */
  const claim = async (
    root: string,
    jobId: string,
    noteId: string
  ): Promise<Note | undefined> => {
    const claimed = file(root, jobId, noteId, taken);
    if (!(await disk.rename(file(root, jobId, noteId, pending), claimed)))
      return undefined;
    const note = await readJson(disk, claimed, Note);
    await disk.remove(claimed);
    return note;
  };
  /** Takes every note under `root`; if one can't be, those taken so far go back first. */
  const takeAll = async (root: string, jobId: string) => {
    const got: Note[] = [];
    try {
      for (const noteId of await names(root, jobId)) {
        const note = await claim(root, jobId, noteId);
        if (note !== undefined) got.push(note);
      }
    } catch (error) {
      for (const note of got)
        await writeJson(disk, file(root, jobId, note.id, pending), note);
      throw error;
    }
    return got.sort(oldestFirst);
  };
  return {
    add: async (jobId, { kind, text, traceparent }) => {
      const note: Note = {
        id: id(),
        kind,
        at: isoText(clock.now()),
        text,
        ...(traceparent === undefined ? {} : { traceparent }),
      };
      // Written whole under another name, then renamed: a taker never reads half a note.
      const draft = file(directory, jobId, note.id, draftSuffix);
      await writeJson(disk, draft, note);
      if (!(await disk.rename(draft, file(directory, jobId, note.id, pending))))
        throw new Error(`note ${note.id} for ${jobId} was not published`);
      return note;
    },
    take: (jobId) => takeAll(directory, jobId),
    status: async (jobId, noteId) => {
      if (
        (await disk.read(file(directory, jobId, noteId, pending))) !== undefined
      )
        return 'waiting';
      if (
        (await disk.read(file(orphaned, jobId, noteId, pending))) !== undefined
      )
        return 'orphaned';
      return 'taken';
    },
    orphan: async (jobId) => {
      let moved = 0;
      for (const noteId of await names(directory, jobId))
        if (
          await disk.rename(
            file(directory, jobId, noteId, pending),
            file(orphaned, jobId, noteId, pending)
          )
        )
          moved += 1;
      // The folder stays: a note published after this scan waits there, and
      // the listener's check on it still answers.
      return moved;
    },
    claimOrphan: async (jobId, noteId) =>
      (await claim(orphaned, jobId, noteId)) !== undefined,
    orphans: (jobId) => takeAll(orphaned, jobId),
    restoreOrphans: async (jobId, back) => {
      for (const note of back)
        await writeJson(disk, file(orphaned, jobId, note.id, pending), note);
    },
    recover: async () => {
      let back = 0;
      for (const root of [directory, orphaned])
        for (const jobId of (await disk.list(root)).filter(safeId))
          for (const name of await disk.list(folder(root, jobId))) {
            if (!name.endsWith(taken)) continue;
            const noteId = name.slice(0, -taken.length);
            if (!safeId(noteId)) continue;
            if (
              await disk.rename(
                file(root, jobId, noteId, taken),
                file(root, jobId, noteId, pending)
              )
            )
              back += 1;
          }
      return back;
    },
  };
};
