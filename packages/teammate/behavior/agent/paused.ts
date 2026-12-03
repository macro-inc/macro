/**
 * When the teammate is paused: its payer is out of AI credits. Its owner
 * hears it once a day in their DM (`budget.ts`). Anyone else whose DM or
 * mention woke it while paused, and got no reply, hears it too, once per
 * conversation each day, in one fixed line that costs no model call
 * (`events/handlers/paused.ts`). The line promises nothing: no work is
 * resumed by itself once credits are added.
 */
import { z } from 'zod';
import { type Disk, jsonLine, parseLines } from '../context/disk.ts';

/** The one line a person hears while the teammate is paused. */
export const pausedLine = "I'm paused: my owner is out of AI credits.";

/** A conversation that heard the paused line on an owner's day. */
const Heard = z.object({ channelId: z.string(), day: z.iso.date() });
type Heard = z.infer<typeof Heard>;

/** Which conversations heard the paused line, by the owner's day. */
export type PausedReplies = {
  readonly heard: (
    channelId: string,
    day: Temporal.PlainDate
  ) => Promise<boolean>;
  readonly record: (
    channelId: string,
    day: Temporal.PlainDate
  ) => Promise<void>;
};

/** The file `PausedReplies` are kept in, beside the budget's `told` files. */
const pausedRepliesFile = 'paused-replies';

/**
 * `PausedReplies` as a file in `directory` (the budget's `run` bucket):
 * bookkeeping, like the `told` files. Older days are dropped as a new one
 * is recorded. Writes are read-modify-write of one file, so they go one at a
 * time in this process (the only writer).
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
  return {
    heard: async (channelId, day) =>
      (await all()).some(
        (heard) => heard.channelId === channelId && heard.day === day.toString()
      ),
    record: (channelId, day) => {
      const write = writing.then(async () => {
        const today = day.toString();
        const kept = (await all()).filter((heard) => heard.day === today);
        const next = [...kept, { channelId, day: today }];
        await disk.write(path, next.map((heard) => jsonLine(heard)).join(''));
      });
      writing = write.catch(() => undefined);
      return write;
    },
  };
};
