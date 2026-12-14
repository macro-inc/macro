/**
 * Send receipts: proof, from Macro's own answer, that a wake's post, reply or
 * reaction reached a conversation. A wake's scripts run in processes of their
 * own, so what they send is invisible to the process that woke them; each
 * send leaves a receipt on disk under the wake's id instead, and the handler
 * that asked for the wake reads its own wake's receipts back.
 */

import type { Clock } from '@macro-inc/muppet/utilities/time';
import { isoText } from '@macro-inc/muppet/utilities/time';
import { z } from 'zod';
import { type Disk, readJson, writeJson } from '../../context/disk.ts';

export const Receipt = z.object({
  /**
   * A top-level post or a thread reply, both confirmed by the message id
   * Macro gave back; a reaction; an email sent or queued from the agent's
   * own mailbox, in `emailChannel`; or an approval card asked in a
   * conversation (`confirmWithPeople`).
   */
  kind: z.enum(['post', 'reply', 'reaction', 'email', 'approval']),
  channelId: z.string(),
  /** The posted message's id, the reacted-to message's, the email's (sent or queued), or the approval request's. */
  messageId: z.string(),
  /** The thread a reply went to. */
  root: z.string().optional(),
  at: z.string(),
});
export type Receipt = z.infer<typeof Receipt>;

/** Where an email's receipt is filed: never a Macro channel id. */
export const emailChannel = 'email';

/** What a wake sent, by its receipts. */
export type Delivery = 'posted' | 'reacted' | 'none';

/** Refused: a reply run's second answer in one place of its conversation. */
export class AlreadyAnswered extends Error {
  constructor() {
    super(
      'Not posted: this run already answered here (a post, a reply, or a task\'s "on it" line). One message per place: next time put everything in that one. Answer any other thread of the conversation still waiting, then end the run.'
    );
  }
}

/**
 * Sends one answer through `send`, unless this reply run already answered
 * there (`AlreadyAnswered`). A failed send gives the claim back.
 */
export const answerOnce = async <Sent>(
  receipts: Pick<Receipts, 'claim' | 'unclaim'>,
  channelId: string,
  root: string | undefined,
  send: () => Promise<Sent>
): Promise<Sent> => {
  if (!(await receipts.claim(channelId, root))) throw new AlreadyAnswered();
  try {
    return await send();
  } catch (error) {
    // The send's own error is the one worth seeing.
    await receipts.unclaim(channelId, root).catch(() => undefined);
    throw error;
  }
};

/** Marks a reply run's wake, naming the conversation it answers. */
const replyRunFile = 'reply-run.json';
const ReplyRun = z.object({ channelId: z.string() });

/** Where a reply run answered, top-level or in one thread: one answer each. */
const answerFile = (root: string | undefined): string =>
  root === undefined ? 'answer-top' : `answer-${root}`;

export type Receipts = {
  /**
   * Marks `wakeId` as a reply run answering `channelId`, before it runs: its
   * scripts then post at most one answer there (`claim`). Never throws.
   */
  readonly replying: (wakeId: string, channelId: string) => Promise<void>;
  /**
   * Whether this process's wake may post in `channelId` (in `root`'s thread,
   * or top-level): false when it is a reply run for that conversation that
   * already answered there, by a post, a reply or a task's acknowledgement.
   * Claims the answer atomically, so of two parallel scripts one posts.
   * Outside a reply run, or in another conversation, always true.
   */
  readonly claim: (
    channelId: string,
    root: string | undefined
  ) => Promise<boolean>;
  /** Gives back a claim whose send failed, so the answer can be tried again. */
  readonly unclaim: (
    channelId: string,
    root: string | undefined
  ) => Promise<void>;
  /** Files a receipt under this process's wake. Outside a wake, does nothing. Never throws. */
  readonly record: (receipt: Omit<Receipt, 'at'>) => Promise<void>;
  /** A wake's receipts, oldest first. */
  readonly of: (wakeId: string) => Promise<readonly Receipt[]>;
  /** Forgets a wake's receipts, once whoever needed them has read them. */
  readonly clear: (wakeId: string) => Promise<void>;
  /** Forgets every wake whose latest receipt is older than `before`: wakes nobody reads back (a task's, a schedule's). */
  readonly sweep: (before: Temporal.Instant) => Promise<void>;
};

/** What a wake's receipts in one channel amount to. */
export const deliveryIn = (
  receipts: readonly Receipt[],
  channelId: string
): Delivery => {
  const here = receipts.filter((receipt) => receipt.channelId === channelId);
  if (here.some(({ kind }) => kind !== 'reaction')) return 'posted';
  return here.length > 0 ? 'reacted' : 'none';
};

/** A wake id names a directory: anything else that looks like a path is refused. */
const safe = (name: string): boolean => /^[A-Za-z0-9_-]+$/.test(name);

export const receipts = ({
  disk,
  join,
  directory,
  clock,
  wakeId,
  id,
}: {
  readonly disk: Pick<
    Disk,
    'write' | 'read' | 'list' | 'remove' | 'modified' | 'create'
  >;
  readonly join: (...parts: readonly string[]) => string;
  readonly directory: string;
  readonly clock: Clock;
  /** The wake this process runs in, if any: a script's process knows it, the agent's own doesn't. */
  readonly wakeId: string | undefined | (() => string | undefined);
  /** A name no receipt has had before. */
  readonly id: () => string;
}): Receipts => {
  const currentWake = (): string | undefined =>
    typeof wakeId === 'function' ? wakeId() : wakeId;
  /** This process's wake's folder when it is a reply run answering `channelId`. */
  const answering = async (channelId: string): Promise<string | undefined> => {
    const id = currentWake();
    if (id === undefined || !safe(id)) return undefined;
    const folder = join(directory, id);
    // A mark that can't be read lets the run post, as an unmarked one does.
    const run = await readJson(
      disk,
      join(folder, replyRunFile),
      ReplyRun
    ).catch(() => undefined);
    return run?.channelId === channelId ? folder : undefined;
  };
  const answerName = (root: string | undefined): string | undefined =>
    root === undefined || safe(root) ? answerFile(root) : undefined;
  return {
    replying: async (wake, channelId) => {
      if (!safe(wake)) return;
      try {
        await writeJson(disk, join(directory, wake, replyRunFile), {
          channelId,
        });
      } catch {
        // Unmarked, the run posts as freely as before.
      }
    },
    claim: async (channelId, root) => {
      const folder = await answering(channelId);
      const name = answerName(root);
      if (folder === undefined || name === undefined) return true;
      // A disk that can't say lets the run post, as an unmarked one does.
      return disk
        .create(join(folder, name), isoText(clock.now()))
        .catch(() => true);
    },
    unclaim: async (channelId, root) => {
      const folder = await answering(channelId);
      const name = answerName(root);
      if (folder !== undefined && name !== undefined)
        await disk.remove(join(folder, name));
    },
    record: async (receipt) => {
      const wake = currentWake();
      if (wake === undefined || !safe(wake)) return;
      try {
        // One file per send: parallel scripts of one wake never share a file.
        await writeJson(disk, join(directory, wake, `${id()}.json`), {
          ...receipt,
          at: isoText(clock.now()),
        });
      } catch {
        // The message is sent; a lost receipt only makes it look unsent.
      }
    },
    of: async (wake) => {
      if (!safe(wake)) return [];
      const folder = join(directory, wake);
      const read = await Promise.all(
        (await disk.list(folder)).map((name) =>
          readJson(disk, join(folder, name), Receipt)
        )
      );
      return read
        .flatMap((receipt) => (receipt === undefined ? [] : [receipt]))
        .sort((a, b) =>
          Temporal.Instant.compare(
            Temporal.Instant.from(a.at),
            Temporal.Instant.from(b.at)
          )
        );
    },
    clear: async (wake) => {
      if (safe(wake)) await disk.remove(join(directory, wake));
    },
    sweep: async (before) => {
      for (const wake of await disk.list(directory)) {
        if (!safe(wake)) continue;
        const folder = join(directory, wake);
        // Each file's time: its receipt's, or, for one that isn't a receipt
        // (a write in progress, or left by a crash), when it was written.
        const times = (
          await Promise.all(
            (
              await disk.list(folder)
            ).map(async (name) => {
              const path = join(folder, name);
              const receipt = await readJson(disk, path, Receipt);
              return receipt === undefined
                ? await disk.modified(path)
                : Temporal.Instant.from(receipt.at);
            })
          )
        ).flatMap((at) => (at === undefined ? [] : [at]));
        // A folder with nothing in it yet may be one being written right now.
        if (
          times.length > 0 &&
          times.every((at) => Temporal.Instant.compare(at, before) < 0)
        )
          await disk.remove(folder);
      }
    },
  };
};
