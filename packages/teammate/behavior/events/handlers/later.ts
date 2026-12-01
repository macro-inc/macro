import type { Woke } from '@macro-inc/muppet/core/agent';
import { behavior } from '@macro-inc/muppet/core/behavior';
import type { Source } from '@macro-inc/muppet/core/event';
import type { Fired, Schedules } from '@macro-inc/muppet/utilities/schedules';
import { isoText } from '@macro-inc/muppet/utilities/time';
import type { Trace } from '../../agent/claude.ts';
import { chatOrigin, handedBy, type Principals } from '../../agent/origin.ts';
import type { Conversation } from '../../capabilities/chat/entry.ts';
import type { History } from '../../capabilities/chat/history.ts';
import {
  rescueTask,
  sendersOf,
  threadOf,
} from '../../capabilities/chat/prompt.ts';
import { actionOf } from '../../capabilities/heartbeat/schedules.ts';
import tasksText from '../../capabilities/later/handed.md' with {
  type: 'text',
};
import {
  deliver,
  type LaterContext,
  prefix,
  quietPrefix,
} from '../../capabilities/later/index.ts';
import {
  type Ending,
  fallbackText,
  finalOf,
  forTask,
  lastActivity,
  quietText,
  type Record,
  type Run,
} from '../../capabilities/later/tasks.ts';
import type { Log } from '../../context/log.ts';
import { trackMaintenanceTask } from '../../context/runtime-maintenance.ts';
import { fill } from '../../prompt/fill.ts';
import type { chatSources } from '../sources/chat.ts';
import { millisecondsSince, recordOutcome, wakeOutcome } from './outcome.ts';
import type { Section } from './prompt.ts';

/** What a rescue of an unanswered conversation is named. */
const rescueLabel = 'answer a conversation a reply run left unanswered';
/** A task's run, from its start to its end, in the trace of the hand-over that set it. */
const taskSpan = 'agent.task';
/** A check on a running task that may have gone quiet. */
const quietSpan = 'agent.task.quiet_check';
const laterLog = 'later';

/** How long a running task may go without a sign of life before whoever waits is told. */
export const quietAfter = Temporal.Duration.from({ minutes: 10 });
/** How often a task that stays quiet is mentioned again. */
export const quietAgain = Temporal.Duration.from({ minutes: 30 });
/** A quiet check missed while the agent was down still runs when it is back: that is how a run lost to a restart is found. */
const quietGrace = '7d';
/** How long a finished task's record is kept. */
const keepFinished = Temporal.Duration.from({ days: 7 });

/** What the task handlers use of the context. */
export type Running = Pick<LaterContext, 'tasks' | 'post' | 'clock'> & {
  readonly schedules: Pick<Schedules, 'set' | 'remove'>;
  readonly trace: Trace;
  readonly log: Pick<Log, 'event'>;
  /** The tasks whose runs are going in this process. A run on record as running, but not here, was lost to a restart. */
  readonly running: Set<string>;
  /** What the agent's process is doing for each task, so it does one thing at a time per task. */
  readonly locks: Map<string, Promise<unknown>>;
};

/** How a run ended, from what the agent reported. */
export const endingOf = (woke: Woke): Ending => {
  const { outcome, category } = wakeOutcome(woke);
  if (outcome === 'done') return 'done';
  return category === 'timed_out' ? 'timed_out' : 'failed';
};

/** A record of a task that ended longer ago than records are kept. */
const finishedLongAgo = (record: Record, now: Temporal.Instant): boolean =>
  record.run?.status === 'finished' &&
  record.run.endedAt !== undefined &&
  Temporal.Duration.compare(
    now.since(Temporal.Instant.from(record.run.endedAt)),
    keepFinished
  ) > 0;

const quietName = (taskId: string): string =>
  `${quietPrefix}${taskId.slice(prefix.length)}`;
const taskOfQuiet = (name: string): string =>
  `${prefix}${name.slice(quietPrefix.length)}`;

const scheduleQuietCheck = async (
  { schedules, clock }: Pick<Running, 'schedules' | 'clock'>,
  taskId: string,
  after: Temporal.Duration
): Promise<void> => {
  const set = await schedules.set(quietName(taskId), {
    at: isoText(clock.now().add(after)),
    why: `whether task ${taskId} has gone quiet`,
    grace: quietGrace,
  });
  if (set.kind === 'invalid') throw new Error(set.error);
};

/**
 * Ends a task's record: its final word is the run's own if it gave one that
 * got through; otherwise the agent's process says it for the run, so
 * whoever asked is never left waiting on a run that is over. Then the
 * task's schedules go, and old records with them.
 */
export const settle = async (
  context: Running,
  taskId: string,
  ending: Ending
): Promise<{
  readonly final:
    | 'reported'
    | 'unconfirmed'
    | 'fallback_posted'
    | 'fallback_failed'
    | 'none';
}> => {
  const { tasks, post, clock, schedules } = context;
  const unschedule = async (): Promise<void> => {
    await schedules.remove(taskId);
    await schedules.remove(quietName(taskId));
  };
  const record = await tasks.read(taskId);
  // Handed over before records were kept: nothing to say, but it never fires again.
  if (record === undefined) {
    await unschedule();
    return { final: 'none' };
  }
  const final = finalOf(record);
  const reported = final?.delivery.status === 'posted';
  // Posted with no record of Macro's answer: it may have got through, and a
  // second final word, or one saying it isn't done, would contradict it.
  const unconfirmed = final?.delivery.status === 'pending';
  // A final word that didn't get through is tried once more as it was
  // written; a run that gave none has one said for it.
  const fallback =
    reported || unconfirmed || record.task.channelId === undefined
      ? undefined
      : await deliver(
          post,
          record.task,
          final?.text ?? fallbackText(record.task.label, ending)
        );
  const run: Run = {
    status: 'finished',
    startedAt: record.run?.startedAt ?? isoText(clock.now()),
    endedAt: isoText(clock.now()),
    outcome: final?.outcome === 'failed' ? 'failed' : ending,
    ...(fallback === undefined ? {} : { fallback }),
  };
  // Recorded as finished before its schedules go: a restart in between
  // still finds it settled, never running with nothing left to check it.
  await tasks.saveRun(taskId, run);
  await unschedule();
  for (const old of await tasks.all())
    if (finishedLongAgo(old, clock.now())) await tasks.remove(old.task.id);
  if (reported) return { final: 'reported' };
  if (unconfirmed) return { final: 'unconfirmed' };
  if (fallback === undefined) return { final: 'none' };
  return {
    final: fallback.status === 'posted' ? 'fallback_posted' : 'fallback_failed',
  };
};

/**
 * A task's run: on record as running, watched for going quiet, and settled
 * however it ends.
 */
export const runTask = async (
  context: Running & { readonly wake: (request: string) => Promise<Woke> },
  fired: Fired,
  text: string,
  traceparent: string | undefined
): Promise<void> => {
  const { tasks, clock, trace, running } = context;
  const taskId = fired.name;
  const record = await tasks.read(taskId);
  // Already over (a firing that came again after a restart): nothing to run.
  if (record?.run?.status === 'finished') return;
  running.add(taskId);
  try {
    await trace(
      taskSpan,
      async (span) => {
        span.set('agent.task_id', taskId);
        const late = millisecondsSince(fired.due, clock.now());
        if (late !== undefined) span.set('agent.schedule.late_ms', late);
        if (record !== undefined) {
          await tasks.saveRun(taskId, {
            status: 'running',
            startedAt: isoText(clock.now()),
          });
          await scheduleQuietCheck(context, taskId, quietAfter);
        }
        const woke = await context
          .wake(text)
          .catch(
            (error: unknown): Woke => ({ kind: 'failed', error: String(error) })
          );
        recordOutcome(span, 'agent.schedule', woke);
        const { final } = await forTask(context.locks, taskId, () =>
          settle(context, taskId, endingOf(woke))
        );
        span.set('agent.task.final', final);
        if (final === 'fallback_failed') span.fail?.('final_not_delivered');
      },
      traceparent
    );
  } finally {
    running.delete(taskId);
  }
};

/**
 * A running task's quiet check: a run that is gone (lost to a restart) is
 * settled; one that has shown no sign of life for a while is reported as
 * quiet, so silence is never mistaken for work, and checked again later.
 */
export const checkQuiet = async (
  context: Running,
  name: string
): Promise<'gone' | 'lost' | 'quiet' | 'active'> => {
  const { tasks, post, clock, schedules, trace } = context;
  const taskId = taskOfQuiet(name);
  return trace(quietSpan, (span) =>
    forTask(context.locks, taskId, async () => {
      span.set('agent.task_id', taskId);
      const record = await tasks.read(taskId);
      const verdict = await (async () => {
        if (record?.run === undefined || record.run.status === 'finished') {
          await schedules.remove(name);
          return 'gone' as const;
        }
        if (!context.running.has(taskId)) {
          await settle(context, taskId, 'lost');
          return 'lost' as const;
        }
        const now = clock.now();
        const since = lastActivity(record);
        const quietFor = since === undefined ? undefined : now.since(since);
        if (
          quietFor === undefined ||
          Temporal.Duration.compare(quietFor, quietAfter) < 0
        ) {
          await scheduleQuietCheck(
            context,
            taskId,
            quietFor === undefined ? quietAfter : quietAfter.subtract(quietFor)
          );
          return 'active' as const;
        }
        const notice = await deliver(
          post,
          record.task,
          quietText(record.task.label, Math.round(quietFor.total('minutes')))
        );
        span.set('agent.task.quiet_notice', notice.status);
        await tasks.saveRun(taskId, {
          ...record.run,
          quietNoticeAt: isoText(now),
        });
        await scheduleQuietCheck(context, taskId, quietAgain);
        return 'quiet' as const;
      })();
      span.set('agent.task.quiet_verdict', verdict);
      return verdict;
    })
  );
};

/**
 * Answers a conversation a reply run left unanswered, in a run of its own.
 * Its messages stay waiting until the rescue is saved: one that fails to be
 * is asked again after a restart, not forgotten.
 */
export const rescue = async (
  conversation: Conversation,
  {
    work,
    history,
    principals,
  }: Pick<LaterContext, 'work'> & {
    readonly history: Pick<History, 'answered'>;
    readonly principals: Pick<Principals, 'of'>;
  }
): Promise<void> => {
  const last = conversation.messages.at(-1);
  if (last === undefined) return;
  // The rescue keeps who wrote: the run that answers is theirs, not the agent's.
  await work.start(
    {
      task: rescueTask(
        conversation,
        'failed',
        await sendersOf(conversation.messages, principals)
      ),
      label: rescueLabel,
      channelId: conversation.channelId,
      root: threadOf(last),
    },
    handedBy(await chatOrigin(conversation, principals))
  );
  await history.answered(
    conversation.channelId,
    conversation.messages.map(({ id }) => id)
  );
};

export const laterHandlers = (
  chat: ReturnType<typeof chatSources>,
  clock: { readonly sources: { readonly schedules: Source<Fired> } }
) =>
  behavior<
    LaterContext & {
      readonly schedules: Pick<Schedules, 'set' | 'remove'>;
      readonly trace: Trace;
      readonly log: Log;
      readonly history: Pick<History, 'answered'>;
      readonly principals: Pick<Principals, 'of'>;
    }
  >()
    .use(chat)
    .source({ schedules: clock.sources.schedules })
    // A reply run died before answering: a run of its own answers instead, so nobody is left waiting.
    .on((sources) => sources.unanswered, rescue)
    // A task's turn, or a check on one that may have gone quiet. Neither
    // waits for the run: other schedules fire while it works.
    .on(
      (sources) => sources.schedules,
      async (fired, context) => {
        const running: Running = context;
        if (fired.name.startsWith(quietPrefix)) {
          try {
            await checkQuiet(running, fired.name);
          } catch (error) {
            await context.log.event(laterLog, {
              quiet_check: fired.name,
              error: String(error),
            });
          }
          return;
        }
        if (!fired.name.startsWith(prefix)) return;
        const action = actionOf(fired, true);
        if (action.kind !== 'wake') return;
        void trackMaintenanceTask(async () => {
          try {
            await runTask(
              { ...running, wake: context.wake },
              fired,
              action.text,
              action.traceparent
            );
          } catch (error) {
            await context.log.event(laterLog, {
              task: fired.name,
              error: String(error),
            });
          }
        });
      }
    );

/**
 * Every wake knows what it has handed itself and where each stands, so it
 * can say what is going on, and doesn't hand over the same task twice.
 */
export const showTasks: Section<Pick<LaterContext, 'work'>> = async (
  { add },
  { work }
) => {
  add(fill(tasksText, { tasks: await work.inFlight() }));
};
