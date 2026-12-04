import { behavior } from '@macro-inc/muppet/core/behavior';
import type { Source } from '@macro-inc/muppet/core/event';
import type { Fired } from '@macro-inc/muppet/utilities/schedules';
import { instant } from '@macro-inc/muppet/utilities/time';
import { z } from 'zod';
import { budgetNotice, budgetRefused } from '../../agent/budget.ts';
import { longestWakeMs } from '../../agent/profile.ts';
import type { Wakes } from '../../agent/wakes.ts';
import type { Chat } from '../../capabilities/chat/macro.ts';
import { deliveryIn, type Receipts } from '../../capabilities/chat/receipts.ts';
import { logs, type Paths } from '../../capabilities/heartbeat/config.ts';
import { restartPass } from '../../capabilities/heartbeat/idle-restart.ts';
import {
  beatOf,
  type Needs,
  restartPassOf,
} from '../../capabilities/heartbeat/live.ts';
import { lateLine, lateRequest } from '../../capabilities/heartbeat/prompt.ts';
import {
  Act,
  actionOf,
  restartCheck,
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
/** The fixed DM to the owner, sent when every try of a wake that owed one sent none. */
const ownerFallbackSpan = 'agent.schedule.owner_fallback';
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
 * When the next try is set for as a wake that owes the owner a DM starts:
 * after any wake could have ended, so it fires only if this one's end was
 * never settled (the process restarted, or the check after it failed).
 */
const unsettledAfter = Temporal.Duration.from({
  milliseconds: longestWakeMs,
}).add(retryAfter);

type OwedDm = NonNullable<Act['owesOwnerDm']>;

/** Sets the schedule to fire again at `after` from now, as try `attempt`; past `tries`, that firing sends the fallback. */
const armTry = async (
  { schedules, clock }: Pick<HeartbeatNeeds, 'schedules' | 'clock'>,
  fired: Fired,
  owed: OwedDm,
  attempt: number,
  after: Temporal.Duration
): Promise<void> => {
  const { traceparent, ...act } = Act.parse(fired.data);
  // A try of the runtime's own wake (the introduction) stays its own.
  const current = (await schedules.list()).find(
    (each) => each.name === fired.name
  );
  const set = await schedules.set(fired.name, {
    at: clock.now().add(after).toString(),
    ...(current?.schedule.internal === true ? { internal: true } : {}),
    why:
      attempt > owed.tries
        ? 'every wake owed the owner a DM and sent none: send the fallback'
        : `try ${attempt} of ${owed.tries}: a wake that owes the owner a DM`,
    data: {
      ...act,
      ...(traceparent === undefined ? {} : { traceparent }),
      owesOwnerDm: { ...owed, attempt },
    },
  });
  if (set.kind === 'invalid') throw new Error(set.error);
};

/** Whether the wake that ran for `fired` posted in the owner's DM, by its own receipts. */
const postedToOwner = async (
  {
    chat,
    receipts,
    wakes,
    config,
  }: Pick<HeartbeatNeeds, 'chat' | 'receipts' | 'wakes' | 'config'>,
  fired: Fired
): Promise<boolean> => {
  const dm = await chat.dmChannel(config.owner);
  const wakeId = wakes.of(fired);
  if (wakeId === undefined) return false;
  const posted = deliveryIn(await receipts.of(wakeId), dm) === 'posted';
  await receipts.clear(wakeId);
  return posted;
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
        // Every minute: its decisions are in the heartbeat log, not a line per firing.
        if (fired.name === restartCheck) {
          const ports = restartPassOf(context);
          if (ports !== undefined)
            await restartPass(ports, heartbeat.restartSaid);
          return;
        }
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
        const owed = action.owesOwnerDm;
        const delivered = async (dm: OwedDm): Promise<void> => {
          if (dm.deliveredFile !== undefined)
            await disk.write(
              dm.deliveredFile,
              `${context.clock.now().toString()}\n`
            );
        };
        // The owner already has it (a stop between writing that and removing
        // the schedule): never a second one.
        if (
          owed?.deliveredFile !== undefined &&
          (await disk.exists(owed.deliveredFile))
        ) {
          await finish();
          return;
        }
        if (owed !== undefined && owed.attempt > owed.tries) {
          // Every try's wake ended without the DM: the fallback, with no
          // model. One that can't be sent fires again in a minute.
          await context.trace(ownerFallbackSpan, async (span) => {
            span.set('agent.schedule.attempt', owed.attempt);
            try {
              await chat.dm(config.owner, owed.fallback);
            } catch (error) {
              span.fail?.('owner_fallback_send');
              await armTry(context, fired, owed, owed.attempt, retryAfter);
              throw error;
            }
            await delivered(owed);
            await finish();
          });
          return;
        }
        // Before the wake runs, its next try is set for after any wake
        // could have ended: a restart, or a failed check, mid-wake still
        // leaves one.
        if (owed !== undefined)
          await armTry(context, fired, owed, owed.attempt + 1, unsettledAfter);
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
                if (owed === undefined) {
                  if (woke.kind === 'done') await finish();
                  return;
                }
                // Done only once the owner has their DM, whatever the wake
                // said of itself.
                span.set('agent.schedule.attempt', owed.attempt);
                // A check that fails leaves the try set before the wake.
                let posted: boolean;
                try {
                  posted = await postedToOwner(context, fired);
                } catch (error) {
                  span.fail?.('owner_dm_check');
                  throw error;
                }
                span.set('agent.schedule.owner_dm', posted ? 'posted' : 'none');
                if (posted) {
                  await delivered(owed);
                  await finish();
                  return;
                }
                // The next try, or after the last the fallback, in a minute.
                await armTry(
                  context,
                  fired,
                  owed,
                  owed.attempt + 1,
                  retryAfter
                );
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
