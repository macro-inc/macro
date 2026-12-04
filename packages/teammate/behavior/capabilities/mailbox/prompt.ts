import { fill } from '../../prompt/fill.ts';
import arrivedText from './arrived.md' with { type: 'text' };
import expectedText from './arrived-expected.md' with { type: 'text' };
import failedText from './failed.md' with { type: 'text' };
import type { Arrival } from './macro.ts';
import screenedText from './screened.md' with { type: 'text' };
import unansweredText from './unanswered.md' with { type: 'text' };

/** Mail Macro let through for an expectation of the agent's own: the domain it expected it from. */
export type Expected = { readonly fromDomain: string };

/**
 * The wake for mail that arrived: its id and risk, never what it says; and
 * for mail the agent expected (its own sign-up or sign-in), that it may
 * finish that on the expected domain (`agent/guards/mail-wake.ts`).
 */
export const arrivedWake = ({
  messageId,
  injectionRisk,
  expected,
}: Pick<Arrival, 'messageId' | 'injectionRisk'> & {
  readonly expected?: Expected;
}): string => {
  const wake = fill(arrivedText, { messageId, injectionRisk });
  return expected === undefined
    ? wake
    : `${wake}\n\n${fill(expectedText, { domain: expected.fromDomain })}`;
};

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
