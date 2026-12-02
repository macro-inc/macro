/**
 * The fast loop's use of the agent's own mailbox: its address for an email
 * field on a form, and a one-time code from mail that arrived after the
 * subgoal started. The code is read off the email here, by its shape and the
 * words around it: it never goes to a model.
 */
import type { Mailbox } from '../../mailbox/macro.ts';

/** What the loop asks of the mailbox during one subgoal. */
export type SubgoalMail = {
  /** The agent's own address. */
  readonly address: () => Promise<string>;
  /** A code from mail that arrived since the subgoal started, or undefined when none came in time. */
  readonly code: () => Promise<string | undefined>;
};

/** How long the loop waits for a code's email, at most. */
export const codeWithinMs = 120_000;
const pollEveryMs = 3_000;
/** The mail the code is read from, at most. */
const mostMailText = 4_000;
/** A one-time code's shape: 4 to 8 digits, or two groups of 3 or 4 capitals and digits around a dash (Slack's `TVA-DEW`). */
const codeShape = /\b(?:\d{4,8}|[A-Z0-9]{3,4}-[A-Z0-9]{3,4})\b/g;
/** How far before a code its label may be: "your code is", "confirmation code:". */
const labelWithin = 80;
const label = /code|verif|confirm|one[- ]time|otp|pin/i;

/**
 * The code in a mail's text: the first code-shaped token a code label comes
 * shortly before, or the only code-shaped token there is.
 */
export const codeIn = (text: string): string | undefined => {
  const found = [...text.matchAll(codeShape)];
  const labelled = found.find((match) =>
    label.test(
      text.slice(Math.max(0, (match.index ?? 0) - labelWithin), match.index)
    )
  );
  if (labelled !== undefined) return labelled[0];
  const distinct = [...new Set(found.map((match) => match[0]))];
  return distinct.length === 1 ? distinct[0] : undefined;
};

export type MailPorts = {
  readonly mailbox: Mailbox;
  readonly sleep: (milliseconds: number) => Promise<void>;
  readonly now: () => number;
};

/** Starts a subgoal's mail: what is already in the mailbox doesn't count as the code's email. */
export const beginMail = async ({
  mailbox,
  sleep,
  now,
}: MailPorts): Promise<SubgoalMail> => {
  const before = new Set(
    (await mailbox.list({ limit: 20 })).messages.map((message) => message.id)
  );
  return {
    address: async () => (await mailbox.info()).address,
    code: async () => {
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
          const code = codeIn(
            `${mail.untrusted.subject}\n${mail.untrusted.text.slice(0, mostMailText)}`
          );
          if (code !== undefined) return code;
        }
        await sleep(pollEveryMs);
      }
      return undefined;
    },
  };
};
