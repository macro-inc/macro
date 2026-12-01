import type { Woke } from '@macro-inc/muppet/core/agent';
import { behavior } from '@macro-inc/muppet/core/behavior';
import { isoText } from '@macro-inc/muppet/utilities/time';
import type { Principals } from '../../agent/origin.ts';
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
  replyPrompt,
  sendersOf,
  threadOf,
} from '../../capabilities/chat/prompt.ts';
import { deliveryIn } from '../../capabilities/chat/receipts.ts';
import { trackMaintenanceTask } from '../../context/runtime-maintenance.ts';
import type { chatSources } from '../sources/chat.ts';
import { millisecondsSince, recordOutcome } from './outcome.ts';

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
    'recorded' | 'recent' | 'record' | 'wait'
  >;
  readonly waiting: Pick<ChatContext['waiting'], 'push'>;
  readonly log: Pick<ChatContext['log'], 'event'>;
  readonly relevanceScreen: ChatContext['relevanceScreen'];
  readonly config: { readonly identity: { readonly name: string } };
  readonly trace: ChatContext['trace'];
  readonly principals: Pick<Principals, 'of'>;
};

/** The listener: records every message, and queues the ones that are for the agent. */
export const listen = async (
  incoming: Incoming,
  {
    chat,
    history,
    waiting,
    log,
    relevanceScreen,
    config,
    trace,
    principals,
  }: Listening
): Promise<void> => {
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
        isAgent: async (sender) =>
          (await principals.of(sender)).kind === 'agent',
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
  // Already waiting when a restart restored it from the queue.
  const queued = await history.wait(message);
  await done();
  if (queued) waiting.push(channelId, message);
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

export const chatHandlers = (sources: ReturnType<typeof chatSources>) =>
  behavior<ChatContext & { readonly wakes: Wakes }>()
    .use(sources)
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
        context.typing.start(conversation.channelId, threadOf(last));
        const recent = await context.history.recent(
          conversation.channelId,
          promptHistory
        );
        const request = replyPrompt(
          conversation,
          recent,
          await sendersOf(
            [...conversation.messages, ...recent],
            context.principals
          )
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
