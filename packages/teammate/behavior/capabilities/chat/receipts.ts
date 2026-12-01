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
  /** A top-level post or a thread reply, both confirmed by the message id Macro gave back; or a reaction. */
  kind: z.enum(['post', 'reply', 'reaction']),
  channelId: z.string(),
  /** The posted message's id, or the reacted-to message's. */
  messageId: z.string(),
  /** The thread a reply went to. */
  root: z.string().optional(),
  at: z.string(),
});
export type Receipt = z.infer<typeof Receipt>;

/** What a wake sent, by its receipts. */
export type Delivery = 'posted' | 'reacted' | 'none';

export type Receipts = {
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
  readonly disk: Pick<Disk, 'write' | 'read' | 'list' | 'remove' | 'modified'>;
  readonly join: (...parts: readonly string[]) => string;
  readonly directory: string;
  readonly clock: Clock;
  /** The wake this process runs in, if any: a script's process knows it, the agent's own doesn't. */
  readonly wakeId: string | undefined;
  /** A name no receipt has had before. */
  readonly id: () => string;
}): Receipts => ({
  record: async (receipt) => {
    if (wakeId === undefined || !safe(wakeId)) return;
    try {
      // One file per send: parallel scripts of one wake never share a file.
      await writeJson(disk, join(directory, wakeId, `${id()}.json`), {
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
});
