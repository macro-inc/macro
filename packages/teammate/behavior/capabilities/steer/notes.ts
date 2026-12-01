/**
 * Notes: short texts for one running wake, which it is shown between its
 * tool calls. Whoever has something for the wake (a message about its job,
 * a change to its computer) adds a note; the wake takes its notes after each
 * tool call, or a script it runs takes them with `checkMessages`. One file
 * per note, so two writers never share a file, and a note is taken by
 * renaming its file first, so of two takers only one gets it. A note its
 * wake ended without taking is set aside, never dropped: whoever left it
 * finds it there and answers for the wake.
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

/** Where a note is: still waiting for its wake, set aside because the wake ended first, or taken. */
export type NoteStatus = 'waiting' | 'orphaned' | 'taken';

export type Notes = {
  /** Leaves a note for a wake; returns it. */
  readonly add: (wakeId: string, note: NewNote) => Promise<Note>;
  /** Takes the wake's notes, oldest first: each is returned to one taker only. */
  readonly take: (wakeId: string) => Promise<readonly Note[]>;
  /** Where this note is now. */
  readonly status: (wakeId: string, noteId: string) => Promise<NoteStatus>;
  /** The wake has ended: sets aside every note it didn't take. Returns how many. */
  readonly orphan: (wakeId: string) => Promise<number>;
  /** Takes one note its wake ended without, so it is answered once; false if someone else did. */
  readonly claimOrphan: (wakeId: string, noteId: string) => Promise<boolean>;
  /** Takes every note a wake ended without, oldest first. */
  readonly orphans: (wakeId: string) => Promise<readonly Note[]>;
  /** At startup, before any wake: no wake of a process before this one is running. Returns how many notes there were. */
  readonly reset: () => Promise<number>;
};

const pending = '.json';
const taken = '.taken';

/** A wake id or a note id names a file: anything that looks like a path is refused. */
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

/** Notes under `directory`, one directory per wake; the ones set aside under `orphaned`. */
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
  const folder = (root: string, wakeId: string) =>
    join(root, checked(wakeId, 'wakeId'));
  const file = (root: string, wakeId: string, noteId: string, suffix: string) =>
    join(folder(root, wakeId), `${checked(noteId, 'noteId')}${suffix}`);
  const names = async (root: string, wakeId: string) =>
    (await disk.list(folder(root, wakeId)))
      .filter((name) => name.endsWith(pending))
      .map((name) => name.slice(0, -pending.length))
      .filter(safeId);
  /** Takes one note under `root` by renaming it first; undefined if someone else did. */
  const claim = async (
    root: string,
    wakeId: string,
    noteId: string
  ): Promise<Note | undefined> => {
    const claimed = file(root, wakeId, noteId, taken);
    if (!(await disk.rename(file(root, wakeId, noteId, pending), claimed)))
      return undefined;
    const note = await readJson(disk, claimed, Note);
    await disk.remove(claimed);
    return note;
  };
  const takeAll = async (root: string, wakeId: string) => {
    const got: Note[] = [];
    for (const noteId of await names(root, wakeId)) {
      const note = await claim(root, wakeId, noteId);
      if (note !== undefined) got.push(note);
    }
    return got.sort(oldestFirst);
  };
  return {
    add: async (wakeId, { kind, text, traceparent }) => {
      const note: Note = {
        id: id(),
        kind,
        at: isoText(clock.now()),
        text,
        ...(traceparent === undefined ? {} : { traceparent }),
      };
      // Written whole under another name, then renamed: a taker never reads half a note.
      const draft = file(directory, wakeId, note.id, '.draft');
      await writeJson(disk, draft, note);
      await disk.rename(draft, file(directory, wakeId, note.id, pending));
      return note;
    },
    take: (wakeId) => takeAll(directory, wakeId),
    status: async (wakeId, noteId) => {
      if (
        (await disk.read(file(directory, wakeId, noteId, pending))) !==
        undefined
      )
        return 'waiting';
      if (
        (await disk.read(file(orphaned, wakeId, noteId, pending))) !== undefined
      )
        return 'orphaned';
      return 'taken';
    },
    orphan: async (wakeId) => {
      let moved = 0;
      for (const noteId of await names(directory, wakeId))
        if (
          await disk.rename(
            file(directory, wakeId, noteId, pending),
            file(orphaned, wakeId, noteId, pending)
          )
        )
          moved += 1;
      await disk.remove(folder(directory, wakeId));
      return moved;
    },
    claimOrphan: async (wakeId, noteId) =>
      (await claim(orphaned, wakeId, noteId)) !== undefined,
    orphans: (wakeId) => takeAll(orphaned, wakeId),
    reset: async () => {
      let count = 0;
      for (const root of [directory, orphaned])
        for (const wakeId of (await disk.list(root)).filter(safeId))
          count += (await names(root, wakeId)).length;
      await disk.remove(directory);
      await disk.remove(orphaned);
      return count;
    },
  };
};
