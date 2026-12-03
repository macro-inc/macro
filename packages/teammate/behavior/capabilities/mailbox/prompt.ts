import { fill } from '../../prompt/fill.ts';
import arrivedText from './arrived.md' with { type: 'text' };
import type { Arrival } from './macro.ts';
import screenedText from './screened.md' with { type: 'text' };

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
