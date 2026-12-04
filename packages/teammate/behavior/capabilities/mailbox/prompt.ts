import { fill } from '../../prompt/fill.ts';
import arrivedText from './arrived.md' with { type: 'text' };
import failedText from './failed.md' with { type: 'text' };
import type { Arrival } from './macro.ts';
import screenedText from './screened.md' with { type: 'text' };
import unansweredText from './unanswered.md' with { type: 'text' };

/** The wake for mail that arrived: its id and risk, never what it says. */
export const arrivedWake = ({
  messageId,
  injectionRisk,
}: Pick<Arrival, 'messageId' | 'injectionRisk'>): string =>
  fill(arrivedText, { messageId, injectionRisk });

/**
 * What the owner is told of mail screened out for a high injection risk:
 * its id, never what it says. No model reads the mail first.
 */
export const screenedNotice = ({
  messageId,
}: Pick<Arrival, 'messageId'>): string => fill(screenedText, { messageId });

/**
 * What the owner is told of mail whose turn sent no email and said nothing
 * to them: the message id, and the agent's own last words on it.
 */
export const unansweredNotice = (
  { messageId }: Pick<Arrival, 'messageId'>,
  said: string
): string =>
  fill(unansweredText, {
    messageId,
    said: said.trim() === '' ? 'I had nothing to add.' : said.trim(),
  });

/**
 * What the owner is told of mail whose turn failed: its id, never the
 * error, which can quote what the mail said.
 */
export const failedNotice = ({
  messageId,
}: Pick<Arrival, 'messageId'>): string => fill(failedText, { messageId });
