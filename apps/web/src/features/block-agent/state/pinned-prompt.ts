/**
 * The prompt a long reply answers, for the banner pinned over the transcript
 * once that prompt scrolls out of view. Plain functions of the fold; the
 * transcript wraps them in memos.
 */

import { plainMessageLine } from '@core/util/plain-message-line';
import { stripAgentContext } from '@macro-inc/lexical-core/utils/parsers';
import type { FoldedMessage } from '@service-agent-fold/generated/types';
import { notificationMessageParts } from './notification-message';

/**
 * The newest prompt a person sent, flattened to one line. Event
 * notifications the harness wrote are skipped (nobody sent them). A prompt
 * that is only attachments (a photo sent from a phone) reads as their names;
 * a user message with neither text nor attachments is not a prompt.
 */
export function latestPrompt(
  messages: readonly FoldedMessage[]
): { message: FoldedMessage; text: string } | undefined {
  for (let index = messages.length - 1; index >= 0; index--) {
    const message = messages[index]!;
    if (message.author.kind !== 'user') continue;
    if (notificationMessageParts(message)) continue;
    const text = plainMessageLine(
      message.parts
        .map((part) =>
          part.kind === 'text' ? stripAgentContext(part.text) : ''
        )
        .join('\n')
    );
    if (text) return { message, text };
    const files = message.parts
      .map((part) => (part.kind === 'attachment' ? part.name : ''))
      .filter(Boolean)
      .join(', ');
    if (files) return { message, text: files };
  }
  return undefined;
}

/**
 * The prompt's row sits above the first visible row: the reader has
 * scrolled past it into the reply. Unknown rows (not yet laid out, or the
 * prompt below the view) never count.
 */
export function isAboveView(
  keys: readonly string[],
  key: string,
  firstVisible: string | undefined
): boolean {
  if (firstVisible === undefined) return false;
  const index = keys.indexOf(key);
  const first = keys.indexOf(firstVisible);
  return index >= 0 && first >= 0 && index < first;
}
