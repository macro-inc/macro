import { fill } from '../../prompt/fill.ts';
import type { Conversation, Entry, Queued } from './entry.ts';
import passedOnText from './passed-on.md' with { type: 'text' };
import replyText from './reply.md' with { type: 'text' };
import rescueText from './rescue.md' with { type: 'text' };
import rescueLabelText from './rescue-label.md' with { type: 'text' };

/** Where to show typing, and to reply: top level in a DM, else the message's thread. */
export const threadOf = (
  message: Pick<Queued, 'id' | 'root' | 'dm'>
): string | undefined =>
  message.dm ? undefined : (message.root ?? message.id) || undefined;

/** What the agent is asked when a conversation has messages for it. */
export const replyRequest = fill(replyText);

const section = (title: string, lines: readonly unknown[]): string =>
  [`## ${title}`, ...lines.map((line) => JSON.stringify(line))].join('\n');

/** A message as the model sees it: without its trace context, which is telemetry only. */
export const promptMessage = ({ traceparent: _, ...message }: Queued) =>
  message;

/** The note a running task is left for a message posted in the thread it reports back in. */
export const passedOnNote = (message: Queued): string =>
  fill(passedOnText, { message: JSON.stringify(promptMessage(message)) });

/** The request for one conversation: what to do, the messages, and the conversation's recent history. */
export const replyPrompt = (
  { messages }: Conversation,
  recent: readonly Entry[],
  /** Summaries of this conversation's calls in the last day. */
  calls: readonly string[] = []
): string =>
  [
    replyRequest,
    section('Messages to consider', messages.map(promptMessage)),
    section('Recent history of this conversation', recent),
    ...(calls.length === 0
      ? []
      : [
          [
            '## Calls in this conversation',
            ...calls.map((call) => `- ${call}`),
          ].join('\n'),
        ]),
  ].join('\n\n');

/**
 * What the job that answers in a dead reply run's place is called. It is said
 * to whoever wrote (a quiet run's notice, the fallback line), so it is in their
 * words, never the runtime's. It is internal and gets no Macro task.
 */
export const rescueLabel = rescueLabelText.trim();

/** The task the agent hands itself when a reply run died before answering. */
export const rescueTask = ({ messages }: Conversation, why: string): string =>
  [
    fill(rescueText, { why }),
    ...messages.map((message) => JSON.stringify(promptMessage(message))),
  ].join('\n');
