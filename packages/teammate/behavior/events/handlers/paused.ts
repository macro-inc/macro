/**
 * The paused line (`agent/paused.ts`): a person whose DM or mention woke the
 * teammate while its payer is out of AI credits, and who got no reply, hears
 * it once per conversation each day, posted by this code, never the model.
 * Not in the owner's own DM: the owner's line (`budget.ts`) already says so
 * there.
 */
import type { Woke } from '@macro-inc/muppet/core/agent';
import type { Clock } from '@macro-inc/muppet/utilities/time';
import { creditsRefused, dayAt } from '../../agent/budget.ts';
import { type PausedReplies, pausedLine } from '../../agent/paused.ts';
import type { TraceSpan } from '../../agent/trace.ts';
import type { Conversation } from '../../capabilities/chat/entry.ts';
import type { Chat } from '../../capabilities/chat/macro.ts';
import { threadOf } from '../../capabilities/chat/prompt.ts';
import type { Delivery } from '../../capabilities/chat/receipts.ts';
import type { Log } from '../../context/log.ts';

/** What the paused line needs: who heard it, the owner, the owner's day, and the chat to post in. */
export type Paused = PausedReplies & {
  readonly chat: Pick<Chat, 'send' | 'reply'>;
  readonly log: Pick<Log, 'event'>;
  readonly clock: Pick<Clock, 'now'>;
  readonly timeZone: string;
  /** The owner's user id, as a message's `sender_id` names them. */
  readonly owner: string;
};

/** How the paused line went for a reply run. */
export type PausedOutcome =
  | 'not_paused'
  | 'answered'
  | 'no_person'
  | 'owner'
  | 'already'
  | 'sent'
  | 'failed';

/**
 * After a reply run: when its wake ended out of AI credits, nothing reached
 * the conversation, and a person other than the owner asked in a DM or a
 * mention, post the paused line once that day. Records its outcome on
 * `span`; a failed send is logged and tried again next time.
 */
export const replyPaused = async (
  conversation: Conversation,
  woke: Woke,
  delivery: Delivery,
  paused: Paused,
  span: TraceSpan
): Promise<PausedOutcome> => {
  const outcome = await decide(conversation, woke, delivery, paused);
  span.set('chat.turn.paused', outcome);
  return outcome;
};

const decide = async (
  { channelId, channel, messages }: Conversation,
  woke: Woke,
  delivery: Delivery,
  paused: Paused
): Promise<PausedOutcome> => {
  if (woke.kind !== 'failed' || !creditsRefused(woke.error))
    return 'not_paused';
  // The wake replied before its credits ran out: the person heard from it.
  if (delivery !== 'none') return 'answered';
  const asked = messages.findLast(({ dm, mentioned }) => dm || mentioned);
  if (asked === undefined) return 'no_person';
  if (asked.dm && asked.sender_id === paused.owner) return 'owner';
  const day = dayAt(paused.clock.now(), paused.timeZone);
  if (await paused.heard(channelId, day)) return 'already';
  const thread = threadOf(asked);
  try {
    if (thread === undefined) await paused.chat.send(channelId, pausedLine);
    else await paused.chat.reply(channelId, thread, pausedLine);
  } catch (error) {
    await paused.log.event('replies', {
      channel,
      paused_line: 'credits',
      outcome: 'failed',
      error:
        error instanceof Error ? `${error.name}: ${error.message}` : 'unknown',
    });
    return 'failed';
  }
  await paused.record(channelId, day, thread);
  return 'sent';
};
