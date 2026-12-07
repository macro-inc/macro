import type { Woke } from '@macro-inc/muppet/core/agent';
import { behavior } from '@macro-inc/muppet/core/behavior';
import type { Source } from '@macro-inc/muppet/core/event';
import type { Fired, Schedules } from '@macro-inc/muppet/utilities/schedules';
import { isoText } from '@macro-inc/muppet/utilities/time';
import { match } from 'ts-pattern';
import type { Wakes } from '../../agent/wakes.ts';
import type { ChatContext } from '../../capabilities/chat/context.ts';
import {
  type Conversation,
  type Incoming,
  type Queued,
  sampled,
} from '../../capabilities/chat/entry.ts';
import { judge, screenAttributes } from '../../capabilities/chat/listen.ts';
import {
  passedOnNote,
  replyPrompt,
  threadOf,
} from '../../capabilities/chat/prompt.ts';
import { deliveryIn } from '../../capabilities/chat/receipts.ts';
import type { BehaviorSettingsPorts } from '../../capabilities/settings/context.ts';
import {
  FallbackCheck,
  fallbackAfter,
  fallbackPrefix,
  spans,
} from '../../capabilities/steer/config.ts';
import type { SteerPorts } from '../../capabilities/steer/context.ts';
import type { Job } from '../../capabilities/steer/running.ts';
import { trackMaintenanceTask } from '../../context/runtime-maintenance.ts';
import type { chatSources } from '../sources/chat.ts';
import { millisecondsSince, recordOutcome } from './outcome.ts';
import { type Paused, replyPaused } from './paused.ts';

const listenLog = 'listen';
const screenSpan = 'chat.screen';
/** A reply run: from its start to its end, in the trace of the screen that queued it. */
const turnSpan = 'chat.turn';
const replyLog = 'replies';
const handledLog = 'handled';
const screenHistory = 6;
const promptHistory = 20;

/** What the listener uses of the chat context. */
export type Listening = {
  readonly chat: Pick<ChatContext['chat'], 'me' | 'decide'>;
  readonly history: Pick<
    ChatContext['history'],
    'recorded' | 'recent' | 'record' | 'wait' | 'answered' | 'waiting'
  >;
  readonly waiting: Pick<ChatContext['waiting'], 'push'>;
  readonly log: Pick<ChatContext['log'], 'event'>;
  readonly relevanceScreen: ChatContext['relevanceScreen'];
  readonly config: { readonly identity: { readonly name: string } };
  readonly trace: ChatContext['trace'];
  /** Running tasks, and the notes they are left. */
  readonly steer: {
    readonly running: Pick<SteerPorts['running'], 'all'>;
    readonly notes: Pick<SteerPorts['notes'], 'add' | 'status' | 'claimOrphan'>;
  };
  readonly clock: Pick<ChatContext['clock'], 'now'>;
  /** The check on a message passed on to a task (`fallBack`). */
  readonly schedules: Pick<Schedules, 'set' | 'remove'>;
};

/** The running task whose thread a message was posted in, if any: a reply in a thread, never a DM or a new root. */
const taskOfThread = async (
  message: Queued,
  steer: Listening['steer']
): Promise<{ readonly wakeId: string; readonly job: Job } | undefined> => {
  if (message.dm || message.thread === null) return undefined;
  const root = threadOf(message);
  for (const { wakeId, job } of await steer.running.all())
    if (
      job !== undefined &&
      job.channelId === message.channel_id &&
      job.root !== undefined &&
      job.root === root
    )
      return { wakeId, job };
  return undefined;
};

/**
 * Leaves a message for the running task whose thread it was posted in. The
 * message also waits in the chat queue, so a restart answers it, and a
 * one-shot schedule checks on it after `fallbackAfter` (a schedule, so a
 * restart keeps it too): see `fallBack`.
 */
const passOn = async (
  message: Queued,
  { wakeId, job }: { readonly wakeId: string; readonly job: Job },
  { steer, trace, clock, history, schedules }: Listening
): Promise<void> => {
  await trace(
    spans.add,
    async (span) => {
      span.set('chat.channel_id', message.channel_id);
      span.set('chat.message_id', message.id);
      span.set('agent.task_id', job.taskId);
      span.set('agent.wake_id', wakeId);
      span.set('agent.note.kind', 'message');
      span.set('agent.note.via', 'thread');
      // Waiting already: a replay of one passed on before. The task has it.
      const fresh = await history.wait(message);
      span.set('agent.note.replayed', !fresh);
      if (!fresh) return;
      const traceparent = span.traceparent();
      const note = await steer.notes.add(job.taskId, {
        kind: 'message',
        text: passedOnNote(message),
        ...(traceparent === undefined ? {} : { traceparent }),
      });
      span.set('agent.note.id', note.id);
      const check: FallbackCheck = {
        jobId: job.taskId,
        noteId: note.id,
        channelId: message.channel_id,
        messageId: message.id,
      };
      const set = await schedules.set(`${fallbackPrefix}${note.id}`, {
        at: isoText(clock.now().add(fallbackAfter)),
        internal: true,
        why: `whether task ${job.taskId} read message ${message.id}`,
        data: check,
      });
      if (set.kind === 'invalid') throw new Error(set.error);
    },
    message.traceparent
  );
};

/**
 * A message passed on to a task, `fallbackAfter` later: read by the task (or
 * by the run that answers what it left), it leaves the queue; the task
 * finished without it, a reply run answers it, and nobody else; still
 * unread (the task is inside one long step), a reply run answers too, the
 * message marked `passed_to`. A message no longer waiting was answered
 * already.
 */
export const fallBack = async (
  fired: Fired,
  {
    steer,
    trace,
    history,
    waiting,
    schedules,
  }: Pick<Listening, 'steer' | 'trace' | 'history' | 'waiting' | 'schedules'>
): Promise<void> => {
  if (!fired.name.startsWith(fallbackPrefix)) return;
  await schedules.remove(fired.name);
  const check = FallbackCheck.safeParse(fired.data);
  if (!check.success) throw new Error(`${fired.name}: unreadable data`);
  const { jobId, noteId, channelId, messageId } = check.data;
  const message = (await history.waiting()).find(
    ({ id, channel_id }) => id === messageId && channel_id === channelId
  );
  await trace(
    spans.fallback,
    async (span) => {
      span.set('chat.channel_id', channelId);
      span.set('chat.message_id', messageId);
      span.set('agent.task_id', jobId);
      span.set('agent.note.id', noteId);
      span.set('agent.note.queued', message !== undefined);
      if (message === undefined) return;
      const status = await steer.notes.status(jobId, noteId);
      span.set('agent.note.status', status);
      await match(status)
        .with('taken', () => history.answered(channelId, [messageId]))
        .with('orphaned', async () => {
          if (!(await steer.notes.claimOrphan(jobId, noteId)))
            return history.answered(channelId, [messageId]);
          waiting.push(channelId, message);
        })
        .with('waiting', async () => {
          waiting.push(channelId, { ...message, passed_to: jobId });
        })
        .exhaustive();
    },
    message?.traceparent
  );
};

/** The listener: records every message, and queues the ones that are for the agent. */
export const listen = async (
  incoming: Incoming,
  context: Listening
): Promise<void> => {
  const { chat, history, waiting, log, relevanceScreen, config, trace, steer } =
    context;
  const { channelId, channel, entry, traceparent } = incoming;
  // An unsampled trace was never recorded: a child of it would point at a
  // parent no one has, so the screen starts its own.
  const parent =
    traceparent !== undefined && sampled(traceparent) ? traceparent : undefined;
  // A replayed or caught-up message the agent already judged.
  if (await history.recorded(channelId, entry.id)) return;
  // One span per message: how long the screen took and what it decided,
  // continuing the trace of the request that posted it when the stream
  // handed a sampled one on. A message it queues is answered in this trace.
  let screened: string | undefined;
  const verdict = await trace(
    screenSpan,
    async (span) => {
      screened = span.traceparent();
      span.set('chat.channel_id', channelId);
      span.set('chat.message_id', entry.id);
      const recent = await history.recent(channelId, screenHistory);
      span.set('chat.screen.history', recent.length);
      const judged = await judge(incoming, {
        me: await chat.me(),
        name: config.identity.name,
        history: recent,
        screen: relevanceScreen,
        decide: chat.decide,
        failed: (error) => {
          span.set('chat.screen.retried', true);
          return log.event(listenLog, {
            channel,
            message_id: entry.id,
            decide_error: String(error),
          });
        },
      });
      for (const [key, value] of Object.entries(screenAttributes(judged)))
        span.set(key, value);
      return judged;
    },
    parent
  );
  // Recorded, so a restart from here needn't judge it again. A message
  // for the agent is queued first: recorded but not queued, it would
  // never be answered.
  const done = () => history.record(channelId, entry);
  if (verdict.kind === 'ignored') return done();
  await log.event(listenLog, {
    channel,
    message_id: entry.id,
    relevant: verdict.kind === 'relevant',
    p: verdict.p,
  });
  if (verdict.kind !== 'relevant') return done();
  const message = {
    channel_id: channelId,
    channel,
    ...entry,
    mentioned: verdict.mentioned,
    p: { ...verdict.p },
    ...(screened === undefined ? {} : { traceparent: screened }),
  };
  // Posted in a running task's thread: the task is told, and answers itself.
  const task = await taskOfThread(message, steer);
  if (task !== undefined) {
    await passOn(message, task, context);
    return done();
  }
  // Already waiting when a restart restored it from the queue.
  const queued = await history.wait(message);
  await done();
  if (queued) waiting.push(channelId, message);
};

/**
 * Shows the agent typing in the conversation while it composes its reply,
 * unless its `showTyping` setting is off.
 */
export const startTyping = async (
  channelId: string,
  root: string | undefined,
  {
    typing,
    behaviorSettings,
  }: {
    readonly typing: Pick<ChatContext['typing'], 'start'>;
    readonly behaviorSettings: Pick<BehaviorSettingsPorts, 'read'>;
  }
): Promise<void> => {
  const { settings } = await behaviorSettings.read();
  if (settings.showTyping) typing.start(channelId, root);
};

/** What a reply run uses of the context. */
export type Replying = {
  readonly typing: Pick<ChatContext['typing'], 'stop'>;
  readonly history: Pick<ChatContext['history'], 'answered'>;
  readonly unanswered: Pick<ChatContext['unanswered'], 'push'>;
  readonly receipts: Pick<ChatContext['receipts'], 'of' | 'clear' | 'sweep'>;
  readonly wakes: Pick<Wakes, 'of'>;
  readonly log: Pick<ChatContext['log'], 'event'>;
  readonly clock: ChatContext['clock'];
  readonly trace: ChatContext['trace'];
  readonly wake: (request: string) => Promise<Woke>;
  /** The paused line, for a reply run that ended out of AI credits. */
  readonly paused: Paused;
};

/**
 * Whether a run that ended with nothing sent in its conversation leaves
 * someone waiting: it failed, or a message in it was a DM or an @mention,
 * which always get an answer.
 */
export const leftWaiting = (
  woke: Woke,
  messages: readonly Pick<Queued, 'dm' | 'mentioned'>[]
): boolean =>
  woke.kind === 'failed' ||
  messages.some(({ dm, mentioned }) => dm || mentioned);

/**
 * One reply run: wakes the agent for a conversation, then reads its wake's
 * own send receipts to learn whether anything reached the conversation. A
 * run that left someone waiting with nothing sent is handed to a run of its
 * own (`unanswered`), so a message for the agent never goes unanswered.
 */
export const replyTurn = (
  conversation: Conversation,
  request: string,
  context: Replying
): Promise<void> => {
  const { channelId, messages } = conversation;
  const { typing, history, unanswered, receipts, wakes, log, clock, trace } =
    context;
  const last = messages.at(-1);
  const started = clock.now();
  // One span from the reply run's start to its end, in the trace of the
  // screen that queued the conversation's last message; the wake (and every
  // script and Macro call it makes) is its child.
  return trace(
    turnSpan,
    async (span) => {
      span.set('chat.channel_id', channelId);
      if (last !== undefined) {
        span.set('chat.message_id', last.id);
        span.set('chat.turn.dm', last.dm);
        span.set('chat.turn.in_thread', last.thread !== null);
      }
      span.set('chat.turn.messages', messages.length);
      const queued = millisecondsSince(messages[0]?.at, started);
      if (queued !== undefined) span.set('chat.turn.queued_ms', queued);
      const woke = await context.wake(request).catch(
        (error: unknown): Woke => ({
          kind: 'failed',
          error: String(error),
        })
      );
      recordOutcome(span, 'chat.turn', woke);
      await typing.stop(channelId);
      // The wake's id joins it to what its scripts sent; a wake that never
      // started (refused before it ran) sent nothing.
      const wakeId = wakes.of(conversation);
      const sent = wakeId === undefined ? [] : await receipts.of(wakeId);
      const delivery = deliveryIn(sent, channelId);
      await replyPaused(conversation, woke, delivery, context.paused, span);
      const first = sent.find((receipt) => receipt.channelId === channelId);
      span.set('chat.turn.answered', delivery !== 'none');
      // Whether anything reached the conversation: what a person sees.
      span.set(
        'chat.turn.result',
        delivery === 'none' ? 'not_posted' : 'posted'
      );
      span.set('chat.turn.delivery', delivery);
      span.set(
        'chat.turn.duration_ms',
        Math.round(clock.now().since(started).total('milliseconds'))
      );
      // From the run's start to the first receipt.
      const firstReply =
        first === undefined
          ? undefined
          : Math.max(
              0,
              Math.round(
                Temporal.Instant.from(first.at)
                  .since(started)
                  .total('milliseconds')
              )
            );
      if (firstReply !== undefined)
        span.set('chat.turn.first_reply_ms', firstReply);
      const rescued = delivery === 'none' && leftWaiting(woke, messages);
      span.set('chat.turn.rescued', rescued);
      await log.event(replyLog, {
        channel: conversation.channel,
        messages: messages.length,
        result: woke.kind,
        ...(woke.kind === 'failed' ? { error: woke.error } : {}),
        delivery,
        first_reply:
          firstReply === undefined
            ? 'none'
            : `${(firstReply / 1000).toFixed(1)}s`,
      });
      // Nobody is left waiting on a run that sent nothing: its messages
      // stay waiting until the rescue that answers them is saved.
      if (rescued) await unanswered.push(conversation);
      for (const message of messages)
        await log.event(handledLog, {
          ...message,
          handled: isoText(clock.now()),
        });
      if (!rescued)
        await history.answered(
          channelId,
          messages.map(({ id }) => id)
        );
      if (wakeId !== undefined) await receipts.clear(wakeId);
      // Other wakes' receipts nobody reads back go once they are a day old.
      await receipts.sweep(clock.now().subtract({ hours: 24 }));
    },
    last?.traceparent
  );
};

export const chatHandlers = (
  sources: ReturnType<typeof chatSources>,
  clock: { readonly sources: { readonly schedules: Source<Fired> } }
) =>
  behavior<
    ChatContext & {
      readonly behaviorSettings: BehaviorSettingsPorts;
      readonly wakes: Wakes;
      readonly steer: SteerPorts;
      readonly schedules: Pick<Schedules, 'set' | 'remove'>;
      readonly paused: Paused;
      /** Summaries of a conversation's calls in the last day. */
      readonly callNotes: (channelId: string) => Promise<readonly string[]>;
    }
  >()
    .use(sources)
    .source({ schedules: clock.sources.schedules })
    // A message passed on to a running task, checked on once its wait is up.
    .on((sources) => sources.schedules, fallBack)
    // The listener: records every message, and queues the ones that are for the agent.
    .on(
      (sources) => sources.messages,
      async (incoming, context) => {
        // Handled however it ends: one that fails here would otherwise hold
        // the stream's cursor back for the rest of the process. The runner
        // logs the failure.
        try {
          await listen(incoming, context);
        } finally {
          context.chat.handled(incoming.entry.id);
        }
      }
    )
    // The responder: wakes the agent to answer one conversation. It doesn't
    // wait for the run, so a burst in one conversation never holds up another; the
    // conversation's next batch waits until this one is released.
    .on(
      (sources) => sources.conversations,
      async (conversation, context) => {
        const last = conversation.messages.at(-1);
        if (last === undefined)
          return context.waiting.release(conversation.channelId);
        await startTyping(conversation.channelId, threadOf(last), context);
        const request = replyPrompt(
          conversation,
          await context.history.recent(conversation.channelId, promptHistory),
          await context.callNotes(conversation.channelId).catch(() => [])
        );
        void trackMaintenanceTask(() =>
          replyTurn(conversation, request, context)
            // The run is detached: its bookkeeping failing must not become an
            // unhandled rejection. Logged (log.event never throws), and the
            // conversation is released either way.
            .catch((error: unknown) =>
              context.log.event(replyLog, {
                channel: conversation.channel,
                failed: 'bookkeeping',
                error: String(error),
              })
            )
            .finally(() => context.waiting.release(conversation.channelId))
        );
      }
    );
