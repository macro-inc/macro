import { asData, type DataKind } from '../../agent/data.ts';
import type { Principal } from '../../agent/origin.ts';
import { fill } from '../../prompt/fill.ts';
import type { Conversation, Entry, Queued } from './entry.ts';
import replyText from './reply.md' with { type: 'text' };
import rescueText from './rescue.md' with { type: 'text' };

/** Where to show typing, and to reply: top level in a DM, else the message's thread. */
export const threadOf = (
  message: Pick<Queued, 'id' | 'root' | 'dm'>
): string | undefined =>
  message.dm ? undefined : (message.root ?? message.id) || undefined;

/** What the agent is asked when a conversation has messages for it. */
export const replyRequest = fill(replyText);

/** Who sent each message, by sender id, as Macro verified them: see `Principals`. */
export type Senders = ReadonlyMap<string, Principal['kind']>;

/**
 * One message as the model sees it: what Macro recorded of it as a JSON line
 * (without its trace context, which is telemetry only), then its text as a
 * data block saying who sent it and the name they go by. A sender nobody
 * looked up is unverified.
 */
const shown = (
  kind: DataKind,
  {
    text,
    ...facts
  }: Entry & { readonly traceparent?: string; readonly channel?: string },
  senders: Senders
): string => {
  // The display name and the channel's name are people's own words, so they
  // ride in the block's tag, quoted, beside what Macro verified: never proof
  // of anything.
  const { traceparent: _, from, channel, ...recorded } = facts;
  return [
    JSON.stringify(recorded),
    asData(kind, text, {
      sender: senders.get(facts.sender_id) ?? 'unverified',
      name: from,
      ...(channel === undefined ? {} : { channel }),
    }).block,
  ].join('\n');
};

const section = (title: string, shownLines: readonly string[]): string =>
  [`## ${title}`, ...shownLines].join('\n');

/** The request for one conversation: what to do, the messages, and the conversation's recent history. */
export const replyPrompt = (
  { messages }: Conversation,
  recent: readonly Entry[],
  senders: Senders
): string =>
  [
    replyRequest,
    section(
      'Messages to consider',
      messages.map((message) => shown('message', message, senders))
    ),
    section(
      'Recent history of this conversation',
      recent.map((entry) => shown('history', entry, senders))
    ),
  ].join('\n\n');

/** The task the agent hands itself when a reply run died before answering. */
export const rescueTask = (
  { messages }: Conversation,
  why: string,
  senders: Senders
): string =>
  [
    fill(rescueText, { why }),
    ...messages.map((message) => shown('message', message, senders)),
  ].join('\n');

/** Who sent these messages, looked up once per sender. */
export const sendersOf = async (
  entries: readonly Entry[],
  principals: {
    readonly of: (senderId: string, triggeredBy?: string) => Promise<Principal>;
  }
): Promise<Senders> => {
  const ids = [...new Set(entries.map(({ sender_id }) => sender_id))];
  const kinds = await Promise.all(
    ids.map(async (id) => [id, (await principals.of(id)).kind] as const)
  );
  return new Map(kinds);
};
