/**
 * The fast loop's use of the agent's own mailbox: its address for an email
 * field on a form, and a one-time code from mail that arrived after the
 * subgoal started. The code is read off the email by the text model, as a
 * value only: what the email says is data, and the answer must look like a
 * code to be typed.
 */
import type { Mailbox } from '../../mailbox/macro.ts';
import { parseText, type TextContext } from './text.ts';

/** What the loop asks of the mailbox during one subgoal. */
export type SubgoalMail = {
  /** The agent's own address. */
  readonly address: () => Promise<string>;
  /** A code from mail that arrived since the subgoal started, or undefined when none came in time. */
  readonly code: (goal: string) => Promise<string | undefined>;
};

/** How long the loop waits for a code's email, at most. */
export const codeWithinMs = 120_000;
const pollEveryMs = 3_000;
/** The mail the code is read from, at most. */
const mostMailText = 4_000;
/** What a one-time code looks like: 4 to 12 letters, digits and dashes, with a digit. */
const looksLikeCode = /^(?=.*[0-9])[A-Za-z0-9-]{4,12}$/;

export type MailPorts = {
  readonly mailbox: Mailbox;
  readonly write: (context: TextContext) => Promise<unknown>;
  readonly sleep: (milliseconds: number) => Promise<void>;
  readonly now: () => number;
};

/** Starts a subgoal's mail: what is already in the mailbox doesn't count as the code's email. */
export const beginMail = async ({
  mailbox,
  write,
  sleep,
  now,
}: MailPorts): Promise<SubgoalMail> => {
  const before = new Set(
    (await mailbox.list({ limit: 20 })).messages.map((message) => message.id)
  );
  return {
    address: async () => (await mailbox.info()).address,
    code: async (goal) => {
      const until = now() + codeWithinMs;
      const tried = new Set<string>();
      while (now() < until) {
        const fresh = (await mailbox.list({ limit: 10 })).messages.filter(
          (message) =>
            message.direction === 'inbound' &&
            !before.has(message.id) &&
            !tried.has(message.id)
        );
        for (const message of fresh) {
          tried.add(message.id);
          const mail = await mailbox.read(message.id);
          const answer = parseText(
            await write({
              goal: `Copy the one-time verification code this email gives, for: ${goal}`,
              field: { role: 'textbox', name: 'verification code', value: '' },
              page: {
                title: mail.untrusted.subject,
                text: mail.untrusted.text.slice(0, mostMailText),
              },
              recent: [],
            })
          );
          const code = answer?.replace(/\s+/g, '');
          if (code !== undefined && looksLikeCode.test(code)) return code;
        }
        await sleep(pollEveryMs);
      }
      return undefined;
    },
  };
};
