/**
 * Notes: short texts for one running wake, which it is shown between its
 * tool calls. Whoever has something for the wake (a message about its job,
 * a change to its computer) adds a note; the wake takes its notes after each
 * tool call, or a script it runs takes them with `checkMessages`. One file
 * per note, so two writers never share a file, and a note is taken by
 * renaming its file first, so of two takers only one gets it.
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

export type Notes = {
  /** Leaves a note for a wake; returns it. */
  readonly add: (wakeId: string, note: NewNote) => Promise<Note>;
  /** Takes the wake's notes, oldest first: each is returned to one taker only. */
  readonly take: (wakeId: string) => Promise<readonly Note[]>;
  /** Whether this note is still waiting for its wake. */
  readonly waiting: (wakeId: string, noteId: string) => Promise<boolean>;
  /** Forgets every note a wake left untaken: it has ended. */
  readonly clear: (wakeId: string) => Promise<void>;
};

const pending = '.json';
const taken = '.taken';

/** A wake id or a note id names a file: anything that looks like a path is refused. */
export const safeId = (id: string): boolean => /^[A-Za-z0-9_-]+$/.test(id);

const checked = (id: string, what: string): string => {
  if (!safeId(id)) throw new Error(`${what}: not an id: ${id}`);
  return id;
};

/** Notes under `directory`, one directory per wake. */
export const notes = ({
  disk,
  join,
  directory,
  clock,
  id,
}: {
  readonly disk: Pick<Disk, 'read' | 'write' | 'list' | 'remove' | 'rename'>;
  readonly join: (...parts: readonly string[]) => string;
  readonly directory: string;
  readonly clock: Clock;
  /** A name no note has had before; sorts in the order notes are made (UUIDv7). */
  readonly id: () => string;
}): Notes => {
  const folder = (wakeId: string) => join(directory, checked(wakeId, 'wakeId'));
  const file = (wakeId: string, noteId: string, suffix: string) =>
    join(folder(wakeId), `${checked(noteId, 'noteId')}${suffix}`);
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
      const draft = file(wakeId, note.id, '.draft');
      await writeJson(disk, draft, note);
      await disk.rename(draft, file(wakeId, note.id, pending));
      return note;
    },
    take: async (wakeId) => {
      const names = (await disk.list(folder(wakeId))).filter((name) =>
        name.endsWith(pending)
      );
      const got: Note[] = [];
      for (const name of names) {
        const noteId = name.slice(0, -pending.length);
        if (!safeId(noteId)) continue;
        const claimed = file(wakeId, noteId, taken);
        if (!(await disk.rename(file(wakeId, noteId, pending), claimed)))
          continue;
        const note = await readJson(disk, claimed, Note);
        await disk.remove(claimed);
        if (note !== undefined) got.push(note);
      }
      return got.sort((a, b) =>
        a.at === b.at ? a.id.localeCompare(b.id) : a.at.localeCompare(b.at)
      );
    },
    waiting: async (wakeId, noteId) =>
      (await disk.read(file(wakeId, noteId, pending))) !== undefined,
    clear: (wakeId) => disk.remove(folder(wakeId)),
  };
};
