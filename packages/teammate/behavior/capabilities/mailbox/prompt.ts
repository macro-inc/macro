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
 * never what it says, and no id of ours. No model reads the mail first.
 */
export const screenedNotice = (): string => fill(screenedText);

/** The message id in the agent's words, with the word that names it: owners never see our ids. */
const named = (messageId: string): RegExp =>
  new RegExp(
    `(?:\\b(?:message|email|mail)(?: id)?:?\\s+)?\`?${messageId.replace(/[.*+?^${}()|[\]\\]/g, '\\$&')}\`?`,
    'gi'
  );

/**
 * What the owner is told of mail whose turn sent no email and said nothing
 * to them: the agent's own last words on it, with the message id the wake
 * was given taken out of them.
 */
export const unansweredNotice = (
  { messageId }: Pick<Arrival, 'messageId'>,
  said: string
): string => {
  const words = said
    .replace(named(messageId), (_, at: number) =>
      at === 0 ? 'This email' : 'this email'
    )
    .trim();
  return fill(unansweredText, {
    said: words === '' ? 'I had nothing to add.' : words,
  });
};

/**
 * What the owner is told of mail whose turn failed: never the error, which
 * can quote what the mail said, and no id of ours.
 */
export const failedNotice = (): string => fill(failedText);
