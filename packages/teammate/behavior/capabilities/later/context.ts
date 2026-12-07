import { mkdirSync, watch } from 'node:fs';
import { behavior, type ContextOf } from '@macro-inc/muppet/core/behavior';
import { source } from '@macro-inc/muppet/core/event';
import { BootRecord } from '@macro-inc/muppet/utilities/boot';
import { agentLedger, capHold } from '../../agent/budget.ts';
import { currentWake } from '../../agent/wakes.ts';
import { readJson } from '../../context/disk.ts';
import type { Base } from '../../context/index.ts';
import { keyHeader } from '../../context/relay.ts';
import { maintenanceSource } from '../../context/runtime-maintenance.ts';
import { pool } from '../../events/handlers/later.ts';
import { mentionLinks } from '../chat/links.ts';
import type { Chat } from '../chat/macro.ts';
import { answerOnce, type Receipts } from '../chat/receipts.ts';
import type { Digest } from '../jobs/digest.ts';
import type { Lock } from '../jobs/store.ts';
import { jobStore } from '../jobs/store.ts';
import type { JobTasks, Synced } from '../jobs/tasks.ts';
import type { SteerPorts } from '../steer/context.ts';
import { workLogPorts } from '../work-log/context.ts';
import { writeWorkLog } from '../work-log/wire.ts';
import {
  type CancelJob,
  cancelHandler,
  cancelHere,
  cancelledLine,
  relayedCancel,
  routeName,
} from './cancel.ts';
import { later, type Post } from './index.ts';

/**
 * A directory's changes as a stream, for the job runner: any file written,
 * renamed or removed in it says "look again". Changes that come while the
 * last one is being handled fold into one: the reader lists it anyway.
 */
const directoryChanges = (directory: string): AsyncIterable<void> => ({
  [Symbol.asyncIterator]: () => {
    let pending = false;
    let wake: (() => void) | undefined;
    let started = false;
    const start = (): void => {
      if (started) return;
      started = true;
      mkdirSync(directory, { recursive: true });
      // A watch that errors (the directory went, say) stops quietly: the
      // runner's one-minute scan still finds every change.
      watch(directory, { persistent: false }, () => {
        pending = true;
        wake?.();
      }).on('error', () => undefined);
    };
    return {
      next: async () => {
        start();
        while (!pending)
          await new Promise<void>((resolve) => {
            wake = resolve;
          });
        pending = false;
        return { done: false, value: undefined };
      },
    };
  },
});

/** The owner of the job locks, in the never-committed run bucket. */
const locksOwner = 'jobs';

/** The later area's context: `work`, which the chat and calls areas hand jobs to, and the job digests. */
/**
 * Posts where a job was asked: a thread's reply, or a top-level post. Its
 * receipt is the wake's like any other send, so a reply run whose only
 * answer was the acknowledgement counts as having answered; and in a reply
 * run that already answered there, nothing more is posted
 * (`AlreadyAnswered`): one answer per ask, the acknowledgement included.
 */
export const answeringPost =
  (
    chat: Pick<Chat, 'send' | 'reply'>,
    receipts: Pick<Receipts, 'record' | 'claim' | 'unclaim'>
  ): Post =>
  async ({ channelId, root }, text) => {
    const posted = await answerOnce(receipts, channelId, root, () =>
      root === undefined
        ? chat.send(channelId, text)
        : chat.reply(channelId, root, text)
    );
    await receipts.record({
      kind: root === undefined ? 'post' : 'reply',
      channelId,
      messageId: posted.messageId,
      ...(root === undefined ? {} : { root }),
    });
    return posted;
  };

export const laterContext = (
  {
    clock,
    trace,
    disk,
    join,
    state,
    macro,
    config,
    relay,
    log,
    side,
  }: Pick<
    Base,
    'clock' | 'trace' | 'disk' | 'join' | 'macro' | 'relay' | 'log' | 'side'
  > & {
    readonly config: Pick<Base['config'], 'jobPool' | 'budget' | 'timeZone'>;
    readonly state: Pick<Base['state'], 'run' | 'jobs' | 'jobFiles'>;
  },
  chat: Pick<Chat, 'send' | 'reply'>,
  receipts: Pick<Receipts, 'record' | 'claim' | 'unclaim'>,
  lock: Lock,
  /** The running agent's boot record, which a script's process reads to know whose runs are live. */
  bootRecord: string,
  /** Which wakes run which jobs, and the wake this process runs in: a cancel from a job's own wake doesn't wait for itself. */
  steer: Pick<SteerPorts, 'running' | 'wakeId' | 'stops'>
) => {
  const jobs = jobStore({
    disk,
    join,
    directory: state.jobFiles,
    locks: state.run(locksOwner),
    lock,
  });
  const post = answeringPost(chat, receipts);
  // Each job's Macro task, as the agent itself (through the relay in a
  // script's process).
  // (A Macro item the agent wrote as a link shows as a chip there too.)
  const tasks: JobTasks = {
    create: async (name, markdown) => {
      const client = await macro();
      return (
        await client.tasks.create({
          name,
          markdown: mentionLinks(markdown, client.webAppUrl),
        })
      ).id;
    },
    setStatus: async (taskId, status) =>
      (await macro()).tasks.byId(taskId).setStatus(status),
    setPriority: async (taskId, priority) =>
      (await macro()).tasks.byId(taskId).setPriority(priority),
    priority: async (taskId) => (await macro()).tasks.byId(taskId).priority(),
    comment: async (taskId, text) => {
      const client = await macro();
      await client.tasks
        .byId(taskId)
        .comment(mentionLinks(text, client.webAppUrl));
    },
    startTimer: async (taskId) => {
      await (await macro()).tasks.byId(taskId).startTimer();
    },
    stopTimer: async (taskId) => {
      const timer = await (await macro()).time.timer();
      if (timer === undefined) return 'none';
      if (taskId !== undefined && (await timer.task()).id !== taskId)
        return 'other';
      try {
        await timer.stop();
        return 'stopped';
      } catch (error) {
        // By name: the error may cross the relay from a script's process.
        if (!(error instanceof Error && error.name === 'TimerOverLimitError'))
          throw error;
        await timer.discard();
        return 'discarded';
      }
    },
  };
  const startup: { pending?: { readonly bootId: string } } = {};
  const jobPool = pool(config.jobPool);
  // The work log's line for a job called off, with no wake of its own: the
  // cancel's, or the run's end. A write that fails is logged by the wire.
  const logCancelled = async (job: Digest): Promise<void> => {
    if (job.cancel === undefined) return;
    const ports = workLogPorts({ relay, trace, log });
    await writeWorkLog(
      ports,
      {
        id: ports.id(),
        kind: 'note',
        summary: cancelledLine(job.label, job.cancel),
        ...(job.macroTaskId === undefined ? {} : { taskId: job.macroTaskId }),
        entities: [],
      },
      undefined
    ).catch(() => undefined);
  };
  const cancelPorts = {
    jobs,
    running: jobPool.running,
    clock,
    trace,
    wakes: steer.running,
    stops: steer.stops,
    logCancelled,
  };
  // The agent's process owns every job's run and cancels it; any other
  // sends its cancel there.
  const cancels: CancelJob =
    side.kind === 'agent'
      ? (ask) => {
          const wakeId = currentWake();
          return cancelHere(cancelPorts, {
            ...ask,
            ...(wakeId === undefined ? {} : { wakeId }),
          });
        }
      : relayedCancel({
          relay,
          keyHeader,
          send: (request) => fetch(request),
          trace,
          wakeId: steer.wakeId,
        });
  if (side.kind === 'agent')
    side.serve(
      routeName,
      cancelHandler((ask, parent) => cancelHere(cancelPorts, ask, parent))
    );
  return (
    behavior()
      .decorate({
        jobs,
        post,
        agentBoot: async () =>
          (await readJson(disk, bootRecord, BootRecord))?.bootId,
        tasks,
        /** What was done to each job's Macro task, so it follows the job once per change. */
        synced: new Map<string, Synced>(),
        /** The running jobs whose Macro task is timed, oldest start first: job id to task id. */
        timing: new Map<string, string>(),
        pool: jobPool,
        cancels,
        logCancelled,
        /** Why no new job may start: the day's spending cap. Running jobs go on. */
        holds: () =>
          capHold({
            ledger: agentLedger({ disk, join, state }),
            caps: config.budget,
            clock,
            timeZone: config.timeZone,
          }),
        /** A boot whose start-up work hasn't all worked yet: the scan tries again. */
        startup,
        /** Each digest's last change as the runner saw it, to tell what changed. */
        seen: new Map<string, string>(),
        work: later({
          jobs,
          clock,
          id: () => crypto.randomUUID(),
          post,
          trace,
          tasks,
        }),
      })
      // Read only by the agent's own process (sources are lazy): a script's
      // never watches anything.
      .source({
        digests: maintenanceSource(
          source(directoryChanges(state.jobFiles)),
          'dependent'
        ),
      })
  );
};

export type LaterArea = ContextOf<ReturnType<typeof laterContext>>;
