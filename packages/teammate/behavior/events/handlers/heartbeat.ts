import type { EventContext } from '@macro-inc/muppet/core/agent';
import { behavior } from '@macro-inc/muppet/core/behavior';
import type { Source } from '@macro-inc/muppet/core/event';
import type { Fired } from '@macro-inc/muppet/utilities/schedules';
import { z } from 'zod';
import { budgetNotice, budgetRefused } from '../../agent/budget.ts';
import { commit, wakeMessage } from '../../capabilities/heartbeat/commit.ts';
import { limits, logs } from '../../capabilities/heartbeat/config.ts';
import {
  beatOf,
  type Needs,
  repositoryOf,
} from '../../capabilities/heartbeat/live.ts';
import { lateLine, lateRequest } from '../../capabilities/heartbeat/prompt.ts';
import {
  actionOf,
  tick,
  watched,
} from '../../capabilities/heartbeat/schedules.ts';
import { beat } from '../../capabilities/heartbeat/tick.ts';
import { ownedByJobs } from '../../capabilities/jobs/names.ts';
import { trackMaintenanceTask } from '../../context/runtime-maintenance.ts';
import { millisecondsSince, recordOutcome } from './outcome.ts';

const schedulesSource = 'schedules';
/** A schedule that wakes the agent. */
const scheduledWakeSpan = 'agent.scheduled_wake';
/** A heartbeat's check on stale work. */
const stuckCheckSpan = 'agent.heartbeat.stuck_check';
const reason = 'reason';
const Firing = z.object({ name: z.string() });

/**
 * Every change the agent makes to its memory or its code is a commit: after each
 * wake, whatever is in the tree is committed, and pushed if there is a
 * remote. It never throws: a commit that can't happen now is retried by the
 * next one.
 */
const commitAfter = async (
  context: Needs,
  event: EventContext,
  ok: boolean
): Promise<void> => {
  const firing = Firing.safeParse(event.payload);
  const message = wakeMessage({
    source: event.name,
    schedule:
      event.name === schedulesSource && firing.success
        ? firing.data.name
        : undefined,
    tick,
    reason: context.heartbeat.awake.get(reason),
    ok,
  });
  const result = await commit(
    repositoryOf(context),
    message,
    limits.commitLockWait
  ).catch((error: unknown) => `threw: ${String(error)}`);
  if (result !== 'clean' && result !== 'committed' && result !== 'pushed')
    await context.log.event(logs.heartbeat, { commit: message, result });
};

/**
 * What the heartbeat does when a schedule fires, and after every wake. It
 * needs the scheduler's `schedules` source, which the behavior that composes
 * it provides.
 */
export const heartbeatHandlers = (clock: {
  readonly sources: { readonly schedules: Source<Fired> };
}) =>
  behavior<Needs>()
    .source({ schedules: clock.sources.schedules })
    .on(
      (sources) => sources.schedules,
      async (fired, context) => {
        const { heartbeat, log, schedules, chat, config, disk } = context;
        await log.event(logs.schedules, {
          name: fired.name,
          due: fired.due,
          ...(fired.late === undefined ? {} : { late: true }),
        });

        if (fired.name === tick) {
          // One tick at a time: a run can outlast the half hour to the next.
          if (heartbeat.awake.has(reason)) {
            await log.event(logs.heartbeat, { woke: false, held: true });
            return;
          }
          // A tick that can't finish is in the log, and the next one tries
          // again.
          const beaten = await beat(
            beatOf(context, context.wake, (prompt, stale) =>
              context.trace(stuckCheckSpan, async (span) => {
                span.set('agent.stuck.kinds', stale.kinds.join(','));
                span.set('agent.stuck.fresh', stale.fresh);
                const woke = await context.wake(prompt);
                recordOutcome(span, 'agent.stuck', woke);
                return woke;
              })
            )
          ).catch(async (error: unknown) => {
            await log.event(logs.heartbeat, {
              failed: 'tick',
              error: String(error),
            });
            throw error;
          });
          if (beaten.kind === 'asleep') return;
          // The tick doesn't wait for the agent: other schedules fire while it works.
          heartbeat.awake.set(reason, beaten.reason);
          void trackMaintenanceTask(() =>
            beaten.finished.finally(() => heartbeat.awake.delete(reason))
          );
          return;
        }

        // The job runner's scan and checks: the later area runs those.
        if (ownedByJobs(fired.name)) return;

        // A schedule that says in its data what it does. A send that fails
        // throws, so a watch stays for its next firing.
        const file = watched(fired);
        const action = actionOf(
          fired,
          file === undefined || (await disk.exists(file))
        );
        if (action.kind === 'none') return;
        // What is scheduled is what the schedules say; what happened is in
        // the log. So a watch that has acted, and a one-shot that has
        // fired, leave: neither will ever fire again.
        const once = (await schedules.list()).some(
          ({ name, schedule }) => name === fired.name && 'at' in schedule
        );
        const finish = async (): Promise<void> => {
          if (action.thenRemove || once) await schedules.remove(fired.name);
        };
        // Past its grace, e.g. slept through: it says so, and how late.
        const now = context.clock.now();
        const text =
          fired.late !== true
            ? action.text
            : action.kind === 'dm'
              ? lateLine({ text: action.text, due: fired.due, now })
              : lateRequest({ request: action.text, due: fired.due, now });
        if (action.kind === 'dm') {
          await chat.dm(config.owner, text);
          await finish();
          return;
        }
        // A wake's run is one span, in the trace of whatever set it.
        void trackMaintenanceTask(() =>
          context
            .trace(
              scheduledWakeSpan,
              async (span) => {
                const queued = millisecondsSince(
                  fired.due,
                  context.clock.now()
                );
                if (queued !== undefined)
                  span.set('agent.schedule.late_ms', queued);
                if (fired.late === true) span.set('agent.schedule.late', true);
                const woke = await context.wake(text);
                recordOutcome(span, 'agent.schedule', woke);
                return woke;
              },
              action.traceparent
            )
            .then((woke) => (woke.kind === 'done' ? finish() : undefined))
            .catch(() => undefined)
        );
      }
    )
    .on(
      (sources) => sources.hooks.postReply,
      ({ wake }, context) => commitAfter(context, wake.event, true)
    )
    .on(
      (sources) => sources.hooks.failed,
      async (failure, context) => {
        // A handler that threw changed nothing a wake would have: only a failed wake is committed.
        if (failure.kind !== 'wake') return;
        // A wake the budget refused never ran: nothing to commit, and the
        // owner is told the first time each day.
        if (budgetRefused(failure.error)) {
          const notice = budgetNotice(failure.error);
          if (notice !== undefined)
            await context.chat.dm(context.config.owner, notice);
          return;
        }
        await commitAfter(context, failure.wake.event, false);
      }
    );
