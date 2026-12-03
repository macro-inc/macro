/**
 * When the teammate is paused: its payer is out of AI credits. Its owner
 * hears it once a day in their DM (`budget.ts`). Anyone else whose DM or
 * mention woke it while paused, and got no reply, hears it too, once per
 * conversation each day, in one fixed line that costs no model call
 * (`events/handlers/paused.ts`). Once credits are back (`usage.restored`),
 * each of those conversations hears it's back, once
 * (`events/handlers/restored.ts`), and the work it was asked picks up.
 */
import { z } from 'zod';
import { type Disk, jsonLine, parseLines } from '../context/disk.ts';

/** The one line a person hears while the teammate is paused. */
export const pausedLine =
  "I'm paused: my owner is out of AI credits. I'll pick this up once they add credits.";

/** The one line a person who heard the paused line hears once credits are back. */
export const backLine =
  "I'm back: AI credits are available again. I'm picking this up now.";

/** A conversation that heard the paused line on an owner's day, and in which thread. */
const Heard = z.object({
  channelId: z.string(),
  day: z.iso.date(),
  /** The thread the line went in, so the line that it's back goes there too. */
  root: z.string().optional(),
});
export type Heard = z.infer<typeof Heard>;

/** Which conversations heard the paused line, by the owner's day, until they hear it's back. */
export type PausedReplies = {
  readonly heard: (
    channelId: string,
    day: Temporal.PlainDate
  ) => Promise<boolean>;
  readonly record: (
    channelId: string,
    day: Temporal.PlainDate,
    root: string | undefined
  ) => Promise<void>;
  /** Every conversation that heard it and hasn't heard it's back. */
  readonly told: () => Promise<readonly Heard[]>;
  /** One conversation has heard it's back: it isn't told again. */
  readonly forget: (heard: Heard) => Promise<void>;
};

/** The file `PausedReplies` are kept in, beside the budget's `told` files. */
const pausedRepliesFile = 'paused-replies';

/**
 * `PausedReplies` as a file in `directory` (the budget's `run` bucket):
 * bookkeeping, like the `told` files. A conversation has one line, its
 * latest: told again on a later day, it still hears it's back once. Lines
 * stay until credits are back. Writes are read-modify-write of one file, so
 * they go one at a time in this process (the only writer).
 */
export const filePausedReplies = ({
  disk,
  join,
  directory,
}: {
  readonly disk: Pick<Disk, 'read' | 'write'>;
  readonly join: (...parts: readonly string[]) => string;
  readonly directory: string;
}): PausedReplies => {
  const path = join(directory, pausedRepliesFile);
  const all = async (): Promise<readonly Heard[]> =>
    parseLines(Heard, await disk.read(path));
  let writing: Promise<unknown> = Promise.resolve();
  const change = (
    next: (lines: readonly Heard[]) => readonly Heard[]
  ): Promise<void> => {
    const write = writing.then(async () => {
      const lines = next(await all());
      await disk.write(path, lines.map((heard) => jsonLine(heard)).join(''));
    });
    writing = write.catch(() => undefined);
    return write;
  };
  return {
    heard: async (channelId, day) =>
      (await all()).some(
        (heard) => heard.channelId === channelId && heard.day === day.toString()
      ),
    record: (channelId, day, root) =>
      change((lines) => [
        ...lines.filter((heard) => heard.channelId !== channelId),
        {
          channelId,
          day: day.toString(),
          ...(root === undefined ? {} : { root }),
        },
      ]),
    told: all,
    forget: (gone) =>
      change((lines) =>
        lines.filter(
          (heard) =>
            heard.channelId !== gone.channelId || heard.day !== gone.day
        )
      ),
  };
};
