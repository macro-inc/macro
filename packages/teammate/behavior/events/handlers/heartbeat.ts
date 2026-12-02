import { behavior } from '@macro-inc/muppet/core/behavior';
import type { Source } from '@macro-inc/muppet/core/event';
import type { Fired } from '@macro-inc/muppet/utilities/schedules';
import { instant } from '@macro-inc/muppet/utilities/time';
import { z } from 'zod';
import { budgetNotice, budgetRefused } from '../../agent/budget.ts';
import type { Wakes } from '../../agent/wakes.ts';
import type { Chat } from '../../capabilities/chat/macro.ts';
import { deliveryIn, type Receipts } from '../../capabilities/chat/receipts.ts';
import { logs, type Paths } from '../../capabilities/heartbeat/config.ts';
import { beatOf, type Needs } from '../../capabilities/heartbeat/live.ts';
import { lateLine, lateRequest } from '../../capabilities/heartbeat/prompt.ts';
import {
  Act,
  actionOf,
  tick,
  watched,
} from '../../capabilities/heartbeat/schedules.ts';
import {
  type StuckCheck,
  stuckLimits,
} from '../../capabilities/heartbeat/stuck.ts';
import {
  beat,
  type Checked,
  type Stale,
} from '../../capabilities/heartbeat/tick.ts';
import { ownedByJobs } from '../../capabilities/jobs/names.ts';
import type { TelemetryContext } from '../../capabilities/telemetry/context.ts';
import { withinLimits } from '../../capabilities/telemetry/diagnosis.ts';
import { readJson, writeJson } from '../../context/disk.ts';
import { trackMaintenanceTask } from '../../context/runtime-maintenance.ts';
import { millisecondsSince, recordOutcome } from './outcome.ts';

/** A schedule that wakes the agent. */
const scheduledWakeSpan = 'agent.scheduled_wake';
/** A heartbeat's decision on a check of stale work. */
const stuckCheckSpan = 'agent.heartbeat.stuck_check';
/** The check's own wake. */
const stuckWakeSpan = 'agent.stuck_check';
/** When each check was decided: kept two days, for the hourly and daily limits. */
const Decided = z.array(z.string());
const keptFor = Temporal.Duration.from({ hours: 48 });

type HeartbeatNeeds = Needs &
  Pick<TelemetryContext, 'budgetToday'> & {
    readonly stuckChecks: {
      readonly push: (check: StuckCheck) => Promise<void>;
    };
    /** For a wake that owes the owner a DM: where that DM is, and what the wake sent. */
    readonly chat: Pick<Chat, 'dm' | 'dmChannel'>;
    readonly receipts: Pick<Receipts, 'of' | 'clear'>;
    readonly wakes: Pick<Wakes, 'of'>;
  };

/** How long a wake that owed the owner a DM and sent none waits before its next try. */
const retryAfter = Temporal.Duration.from({ minutes: 1 });

/**
 * After a wake that owed the owner a DM: whether it posted one there, by its
 * own receipts. One that didn't is not done: it is set to wake again, or,
 * after its last try, the owner is sent the fallback with no model. Returns
 * what the span records as the delivery.
 */
const settleOwedDm = async (
  context: Pick<
    HeartbeatNeeds,
    'chat' | 'receipts' | 'wakes' | 'schedules' | 'config' | 'clock'
  >,
  fired: Fired,
  owed: NonNullable<Act['owesOwnerDm']>
): Promise<'posted' | 'retrying' | 'fallback'> => {
  const { chat, receipts, wakes, schedules, config, clock } = context;
  const wakeId = wakes.of(fired);
  const sent = wakeId === undefined ? [] : await receipts.of(wakeId);
  if (wakeId !== undefined) await receipts.clear(wakeId);
  const dm = await chat.dmChannel(config.owner);
  if (deliveryIn(sent, dm) === 'posted') return 'posted';
  if (owed.attempt < owed.tries) {
    // The same schedule again, one try on, as a one-shot a minute out.
    const { traceparent, ...act } = Act.parse(fired.data);
    const set = await schedules.set(fired.name, {
      at: clock.now().add(retryAfter).toString(),
      why: `try ${owed.attempt + 1} of ${owed.tries}: the last wake owed the owner a DM and sent none`,
      data: {
        ...act,
        ...(traceparent === undefined ? {} : { traceparent }),
        owesOwnerDm: { ...owed, attempt: owed.attempt + 1 },
      },
    });
    if (set.kind === 'invalid') throw new Error(set.error);
    return 'retrying';
  }
  await chat.dm(config.owner, owed.fallback);
  return 'fallback';
};

/**
 * Whether a check on stale work may wake the agent now, within the same
 * limits as a diagnosis; if so it is recorded and handed to its own source,
 * whose wake runs on the check's short profile. Each decision is a span.
 */
export const checkWithin =
  (
    context: Pick<
      HeartbeatNeeds,
      'trace' | 'clock' | 'disk' | 'log' | 'budgetToday' | 'stuckChecks'
    > & {
      readonly heartbeat: { readonly paths: Pick<Paths, 'checks'> };
    }
  ) =>
  (prompt: string, stale: Stale): Promise<Checked> =>
    context.trace(stuckCheckSpan, async (span) => {
      const { clock, disk, heartbeat, log } = context;
      span.set('agent.stuck.kinds', stale.kinds.join(','));
      span.set('agent.stuck.fresh', stale.fresh);
      const now = clock.now();
      const kept = (
        (await readJson(disk, heartbeat.paths.checks, Decided)) ?? []
      ).filter(
        (at) => Temporal.Instant.compare(instant(at), now.subtract(keptFor)) > 0
      );
      const decided = kept.map(instant);
      const budget = await context.budgetToday();
      const decision = withinLimits({
        limits: stuckLimits,
        same: decided,
        all: decided,
        now,
        dayBegan: budget.began,
        spent: budget.spent,
        perDayUsd: budget.perDayUsd,
      });
      span.set('agent.stuck.outcome', decision.kind);
      if (decision.kind === 'skip') {
        span.set('agent.stuck.held', decision.why);
        return { kind: 'held', why: decision.why };
      }
      await writeJson(disk, heartbeat.paths.checks, [...kept, now.toString()]);
      // Not awaited: the check runs as its own wake; the tick goes on.
      void context.stuckChecks
        .push({
          prompt,
          ...stale,
          ...(span.traceparent() === undefined
            ? {}
            : { traceparent: span.traceparent() }),
        })
        .catch((error: unknown) =>
          log.event(logs.heartbeat, {
            failed: 'stuck check',
            error: String(error),
          })
        );
      return { kind: 'started' };
    });
const reason = 'reason';

/**
 * What the heartbeat does when a schedule fires, and when a wake was refused
 * for the budget. It
 * needs the scheduler's `schedules` source, which the behavior that composes
 * it provides.
 */
export const heartbeatHandlers = (
  clock: {
    readonly sources: { readonly schedules: Source<Fired> };
  },
  checks: {
    readonly sources: { readonly stuckChecks: Source<StuckCheck> };
  }
) =>
  behavior<HeartbeatNeeds>()
    .source({
      schedules: clock.sources.schedules,
      stuckChecks: checks.sources.stuckChecks,
    })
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
            beatOf(context, context.wake, checkWithin(context))
          ).catch(async (error: unknown) => {
            await log.event(logs.heartbeat, {
              failed: 'tick',
              error: String(error),
            });
            throw error;
          });
          if (beaten.kind === 'asleep' || beaten.kind === 'checking') return;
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
                const owed = action.owesOwnerDm;
                if (owed === undefined) {
                  if (woke.kind === 'done') await finish();
                  return;
                }
                // Done only once the owner has their DM, whatever the wake
                // said of itself.
                span.set('agent.schedule.attempt', owed.attempt);
                const settled = await settleOwedDm(context, fired, owed);
                span.set('agent.schedule.owner_dm', settled);
                if (settled !== 'posted') {
                  span.set('agent.schedule.outcome', 'not_posted');
                  span.fail?.('not_posted');
                }
                if (settled !== 'retrying') await finish();
              },
              action.traceparent
            )
            .catch(() => undefined)
        );
      }
    )
    .on(
      (sources) => sources.stuckChecks,
      async (check, context) => {
        // A check's run: its own event, so its own short profile.
        // In the trace of the tick's decision.
        await context.trace(
          stuckWakeSpan,
          async (span) => {
            span.set('agent.stuck.kinds', check.kinds.join(','));
            const woke = await context.wake(check.prompt);
            recordOutcome(span, 'agent.stuck', woke);
          },
          check.traceparent
        );
      }
    )
    .on(
      (sources) => sources.hooks.failed,
      async (failure, context) => {
        if (failure.kind !== 'wake') return;
        // A wake the budget refused never ran: the owner is told the first
        // time each day.
        if (!budgetRefused(failure.error)) return;
        const notice = budgetNotice(failure.error);
        if (notice !== undefined)
          await context.chat.dm(context.config.owner, notice);
      }
    );
