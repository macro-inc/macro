import type { Wake } from '@macro-inc/muppet/core/behavior';
import { behavior } from '@macro-inc/muppet/core/behavior';
import type { Source } from '@macro-inc/muppet/core/event';
import type { Fired } from '@macro-inc/muppet/utilities/schedules';
import { logStream, watchSchedule } from '../../capabilities/workers/config.ts';
import type { WorkersContext } from '../../capabilities/workers/index.ts';
import { told, updateWake, watch } from '../../capabilities/workers/watch.ts';
import { trackMaintenanceTask } from '../../context/runtime-maintenance.ts';
import { recordOutcome, wakeOutcome } from './outcome.ts';

/** The watch's look at the workers; the wake it leads to is its child. */
const watchSpan = 'teammate.worker.watch';
const updateSpan = 'teammate.worker.update';

/**
 * The watch schedule fired: one look at every worker, and one wake for all
 * the news, if there is any. A look that fails is logged, never thrown: the
 * next firing looks again.
 */
export const watchWorkers = async (
  fired: Fired,
  context: WorkersContext & { readonly wake: Wake }
): Promise<void> => {
  if (fired.name !== watchSchedule) return;
  await context.trace(watchSpan, async (span) => {
    const looked = await watch(context).catch(async (error: unknown) => {
      span.fail?.('watch');
      await context.log.event(logStream, {
        op: 'watch',
        outcome: 'failed',
        error: error instanceof Error ? error.name : 'unknown',
      });
      return undefined;
    });
    if (looked === undefined) return;
    const { news, unreadable, adopted } = looked;
    span.set('worker.news', news.length);
    span.set('worker.unreadable', unreadable);
    span.set('worker.adopted', adopted);
    if (news.length === 0) return;
    for (const { record, status } of news)
      await context.log.event(logStream, {
        op: 'watch',
        outcome: status.kind,
        sessionId: record.sessionId,
      });
    // The firing doesn't wait on the agent's work. The news counts as told
    // only once a wake has run with it: a refused or failed wake leaves it
    // for the next firing.
    void trackMaintenanceTask(() =>
      context
        .trace(updateSpan, async (update) => {
          update.set('worker.news', news.length);
          const woke = await context.wake(updateWake(news));
          recordOutcome(update, 'worker.update', woke);
          if (woke.kind === 'done') await told(context, news);
          else
            await context.log.event(logStream, {
              op: 'update',
              outcome: 'wake_failed',
              category: wakeOutcome(woke).category ?? 'error',
            });
          return woke;
        })
        .catch(async (error: unknown) => {
          await context.log.event(logStream, {
            op: 'update',
            outcome: 'failed',
            error: error instanceof Error ? error.name : 'unknown',
          });
        })
    );
  });
};

/**
 * Following the workers: on the `workers-watch` schedule, which is set while
 * any worker runs. It needs the scheduler's `schedules` source.
 */
export const workersHandlers = (clock: {
  readonly sources: { readonly schedules: Source<Fired> };
}) =>
  behavior<WorkersContext>()
    .source({ schedules: clock.sources.schedules })
    .on((sources) => sources.schedules, watchWorkers);
