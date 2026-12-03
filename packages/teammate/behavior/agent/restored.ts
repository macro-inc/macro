/**
 * Credits coming back: agent_harness_service closes a teammate's
 * out-of-credits pause when its payer can spend again (credits added, the
 * allowance reset, a new month) and wakes the teammate's computer.
 * The agent reads those transitions as `usage.restored` events from
 * `POST /brain/teammate/usage-restored`, after the last one it handled, so
 * one is never lost to a restart or a hibernation: the source is replayable.
 *
 * It asks at boot, and then once a minute only while something is held (a
 * pause in this process, a paused job, or a conversation told it is paused).
 */
import { source } from '@macro-inc/muppet/core/event';
import { z } from 'zod';
import type { Disk } from '../context/disk.ts';
import {
  type Answer,
  askHarness,
  failure,
  type HarnessPorts,
} from '../context/harness.ts';
import { maintenanceSource } from '../context/runtime-maintenance.ts';

const restoredRoute = 'brain/teammate/usage-restored';

/** Why credits are back: the route's reason, snake_case. */
export const RestoreReason = z.enum([
  'credits_added',
  'allowance_reset',
  'month_rolled_over',
]);
export type RestoreReason = z.infer<typeof RestoreReason>;

/**
 * One transition from refused to able to spend, as the harness answers it
 * (camelCase). `remaining` is the payer's AI credits and allowance left, in
 * US cents, when the harness could read them.
 */
export const UsageRestored = z.object({
  id: z.uuid(),
  restoredAt: z.iso.datetime({ offset: true }),
  reason: RestoreReason,
  remaining: z
    .object({ minor: z.number().int(), currency: z.literal('USD') })
    .nullable(),
});
export type UsageRestored = z.infer<typeof UsageRestored>;

/** The route's answer: the transitions after `after`, oldest first. */
export const RestoredAnswer = z.object({ events: z.array(UsageRestored) });
export type RestoredAnswer = z.infer<typeof RestoredAnswer>;

/** The transitions after `after` (exclusive), or all of them. Never throws. */
export const readRestored = (
  ports: HarnessPorts,
  after: string | undefined
): Promise<Answer<RestoredAnswer>> =>
  ports.trace('agent.usage_restored.read', async (span) => {
    const answer = await askHarness(ports, restoredRoute, RestoredAnswer, {
      body: { after: after ?? null },
    });
    span.set('outcome', answer.outcome);
    if (answer.outcome === 'answered')
      span.set('agent.usage_restored.count', answer.value.events.length);
    return answer;
  });

/** The last transition handled, so the next read starts after it. */
export type RestoredCursor = {
  readonly read: () => Promise<string | undefined>;
  readonly write: (id: string) => Promise<void>;
};

const cursorFile = 'restored-cursor';

/** `RestoredCursor` as a file in `directory` (the budget's `run` bucket). */
export const fileRestoredCursor = ({
  disk,
  join,
  directory,
}: {
  readonly disk: Pick<Disk, 'read' | 'write'>;
  readonly join: (...parts: readonly string[]) => string;
  readonly directory: string;
}): RestoredCursor => ({
  read: async () =>
    (await disk.read(join(directory, cursorFile)))?.trim() || undefined,
  write: (id) => disk.write(join(directory, cursorFile), `${id}\n`),
});

/**
 * The most transitions one read answers (the route's page). A full page
 * means more may be waiting, so the next read is at once.
 */
export const restoredPageSize = 100;

/** How often the transitions are asked for while something is held. */
export const restoredPollMs = 60_000;

/**
 * The `usage.restored` source. Each event is handed on once the read after
 * the cursor returns it; its handler moves the cursor once it has done
 * everything (`events/handlers/restored.ts`). A handler that didn't is asked
 * again at the next read, and the rest of that read waits for it.
 */
export const restoredSource = ({
  read,
  cursor,
  held,
  sleep,
  log,
  pollMs = restoredPollMs,
}: {
  readonly read: (after: string | undefined) => Promise<Answer<RestoredAnswer>>;
  readonly cursor: Pick<RestoredCursor, 'read'>;
  /** Whether anything waits on spending coming back. */
  readonly held: () => Promise<boolean>;
  readonly sleep: (ms: number) => Promise<void>;
  readonly log: (entry: object) => Promise<void>;
  readonly pollMs?: number;
}) => {
  async function* events(): AsyncIterable<UsageRestored> {
    // At boot it asks whatever is held: a computer woken for credits coming
    // back hears of it here. After that, a minute between reads, except
    // straight after a full page (more are waiting).
    let wait = false;
    // An event whose handler didn't finish holds the reads on until it does.
    let unfinished = false;
    for (;;) {
      if (wait) {
        await sleep(pollMs);
        if (!unfinished && !(await held())) continue;
      }
      wait = true;
      const answer = await read(await cursor.read());
      if (answer.outcome !== 'answered') {
        await log({ usage_restored: 'unread', ...failure(answer) });
        continue;
      }
      const { events } = answer.value;
      unfinished = false;
      for (const event of events) {
        yield event;
        // Its handler didn't finish: it is asked again, before anything after it.
        if ((await cursor.read()) !== event.id) {
          unfinished = true;
          break;
        }
      }
      if (!unfinished && events.length === restoredPageSize) wait = false;
    }
  }
  return maintenanceSource(source(events()), 'replayable');
};
