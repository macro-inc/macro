/**
 * Spending is back (`usage.restored`, `agent/restored.ts`): the payer's AI
 * credits were added, its allowance reset, or a new month started. The
 * credits pause ends, the jobs it paused go back to their places in line,
 * each conversation that heard the paused line hears, in one fixed line,
 * that the teammate is back, and its owner hears why. All of it is said by
 * this code, never the model.
 *
 * The event's cursor moves only once all of that is done; anything that
 * failed is tried again at the next read. Delivery is at least once: a
 * retry after a partial failure may say a line again, but a conversation
 * that heard it's back is forgotten, and a requeued job isn't paused.
 */
import { behavior } from '@macro-inc/muppet/core/behavior';
import type { Source } from '@macro-inc/muppet/core/event';
import { match } from 'ts-pattern';
import type { CreditsTold } from '../../agent/budget.ts';
import {
  backLine,
  type Heard,
  type PausedReplies,
} from '../../agent/paused.ts';
import type { RestoredCursor, UsageRestored } from '../../agent/restored.ts';
import type { Chat } from '../../capabilities/chat/macro.ts';
import { unpaused } from '../../capabilities/jobs/digest.ts';
import { kick, type Restores, type Runner, type Running } from './later.ts';

const restoredLog = 'wakes';

/** What spending coming back touches, beside the job runner. */
export type Restoring = {
  readonly replies: Pick<PausedReplies, 'told' | 'forget'>;
  /** When the owner was told credits ran out. */
  readonly credits: Pick<CreditsTold, 'read' | 'clear'>;
  readonly cursor: Pick<RestoredCursor, 'write'>;
  readonly chat: Pick<Chat, 'send' | 'reply' | 'dm'>;
};

/** US cents as the owner reads them; spend is only ever in US dollars. */
const usd = new Intl.NumberFormat('en-US', {
  style: 'currency',
  currency: 'USD',
});

/**
 * The owner's line: why it's back and what's left. It names no count of
 * jobs, so a line said again on a retry is still true.
 */
export const restoredLine = ({
  reason,
  remaining,
}: Pick<UsageRestored, 'reason' | 'remaining'>): string => {
  const why = match(reason)
    .with('credits_added', () => 'AI credits were added')
    .with('allowance_reset', () => 'My AI allowance reset for the new period')
    .with('month_rolled_over', () => "A new month's AI allowance started")
    .exhaustive();
  const left =
    remaining === null ? '' : ` ${usd.format(remaining.minor / 100)} left.`;
  return `${why}, so I'm working again and picking up what I paused.${left}`;
};

/** The conversation's line that it's back, threaded where the paused line went. */
const tellBack = async (
  chat: Restoring['chat'],
  heard: Heard
): Promise<void> => {
  if (heard.root === undefined) await chat.send(heard.channelId, backLine);
  else await chat.reply(heard.channelId, heard.root, backLine);
};

/** How handling one `usage.restored` went. */
export type RestoredOutcome = {
  readonly resumed: number;
  readonly told: number;
  readonly owner: 'told' | 'not_told_of_pause' | 'failed';
  /** Whether everything was done, so the cursor moved past it. */
  readonly done: boolean;
};

/** Handles one `usage.restored`. Never throws: what failed is logged and tried again. */
export const restore = (
  event: UsageRestored,
  context: Running & {
    readonly restoring: Restoring;
    readonly config: { readonly owner: string };
  }
): Promise<RestoredOutcome> =>
  context.trace('agent.usage_restored', async (span) => {
    const { jobs, clock, log, restoring, config } = context;
    span.set('agent.usage_restored.id', event.id);
    span.set('agent.usage_restored.reason', event.reason);
    let done = true;
    const failed = async (step: string, error: unknown): Promise<void> => {
      done = false;
      await log.event(restoredLog, {
        usage_restored: event.id,
        step,
        error: error instanceof Error ? error.message : String(error),
      });
    };

    // A run refused for credits from here on is requeued, not paused (`hold`).
    context.restores.count += 1;

    let resumed = 0;
    try {
      const { digests } = await jobs.list();
      for (const { id } of digests.filter(
        ({ status }) => status === 'paused'
      )) {
        const after = await jobs.change(id, (now) =>
          now === undefined ? undefined : unpaused(now, clock.now())
        );
        if (after?.status === 'queued') resumed += 1;
      }
    } catch (error) {
      await failed('jobs', error);
    }
    span.set('agent.usage_restored.resumed', resumed);
    if (resumed > 0) kick(context);

    let told = 0;
    try {
      // Everyone told: a stale replay costs at most a line and one refused
      // call, where a filter could leave someone waiting for good.
      const waiting = await restoring.replies.told();
      for (const heard of waiting) {
        try {
          await tellBack(restoring.chat, heard);
          await restoring.replies.forget(heard);
          told += 1;
        } catch (error) {
          await failed('conversation', error);
        }
      }
    } catch (error) {
      await failed('conversations', error);
    }
    span.set('agent.usage_restored.told', told);

    let owner: RestoredOutcome['owner'] = 'not_told_of_pause';
    try {
      // The owner hears it's back only if they heard credits ran out before
      // it came back; told after, a newer pause holds.
      const told = await restoring.credits.read();
      const restoredAt = Temporal.Instant.from(event.restoredAt);
      if (
        told !== undefined &&
        Temporal.Instant.compare(told, restoredAt) <= 0
      ) {
        await restoring.chat.dm(config.owner, restoredLine(event));
        await restoring.credits.clear();
        owner = 'told';
      }
    } catch (error) {
      owner = 'failed';
      await failed('owner', error);
    }
    span.set('agent.usage_restored.owner', owner);

    if (done) await restoring.cursor.write(event.id);
    span.set('agent.usage_restored.done', done);
    return { resumed, told, owner, done };
  });

export const restoredHandlers = (restored: Source<UsageRestored>) =>
  behavior<
    Runner & {
      readonly restores: Restores;
      readonly restoring: Restoring;
      readonly config: { readonly owner: string };
    }
  >()
    .source({ restored })
    .on(
      (sources) => sources.restored,
      async (event, context) => {
        await restore(event, context);
      }
    );
