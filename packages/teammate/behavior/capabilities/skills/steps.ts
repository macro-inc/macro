/**
 * The real step kit: each step through the agent's own areas. Browser steps
 * go through the browser's guarded `step`; a paste copies from the vault to
 * the clipboard and pastes it, so the value stays in the agent's process;
 * mail is read from the agent's own mailbox. Nothing here reads the clock,
 * a page or the network on its own: the ports do.
 */
import type { Clock } from '@macro-inc/muppet/utilities/time';
import { z } from 'zod';
import type { Step, Stepped } from '../browser/browse.ts';
import type { Mailbox } from '../mailbox/macro.ts';
import type { Ask } from '../people/appraise.ts';
import type { Kit, MailQuery, Secret, Subgoal, SubgoalResult } from './kit.ts';
import locateSystem from './locate.md' with { type: 'text' };
import { failed, needsOwner, stop } from './outcome.ts';
import { evidenceOf, unproven } from './proof.ts';
import { lineOf } from './subgoal.ts';

export type KitPorts = {
  /** One guarded browser step. */
  readonly step: (action: Step) => Promise<Stepped>;
  /** The subgoal engine: the Claude path now, the fast loop once it lands. */
  readonly subgoal: (request: Subgoal) => Promise<SubgoalResult>;
  /** Solves the human check on the current page; true when the page is clear of it. */
  readonly captcha: (reason: string) => Promise<boolean>;
  /** The model that finds a field by its description. */
  readonly ask: Ask;
  /** The vault, through the secrets area's functions. */
  readonly vault: Kit['vault'] & {
    /** Puts a field or a code on the clipboard for one paste. */
    readonly copy: (secret: Secret) => Promise<void>;
  };
  readonly mailbox: Mailbox;
  readonly clock: Clock;
};

/** How many times to look for mail that should come, and how far apart. */
export const mailLooks = 12;
export const mailEveryMs = 10_000;
/** Newest messages to look through each time. */
const mailListed = 10;
/** How long finding a field may take. */
const locateTimeoutMs = 30_000;

const Located = z.union([
  z.object({ ref: z.string().regex(/^e\d+$/) }),
  z.object({ none: z.literal(true) }),
]);

/** The ref the model's answer names, if it named one on the page. */
export const locatedRef = (
  answer: string,
  snapshot: string
): string | undefined => {
  const start = answer.indexOf('{');
  const end = answer.lastIndexOf('}');
  if (start === -1 || end < start) return undefined;
  try {
    const parsed = Located.safeParse(JSON.parse(answer.slice(start, end + 1)));
    if (!parsed.success || !('ref' in parsed.data)) return undefined;
    return lineOf(snapshot, parsed.data.ref) === undefined
      ? undefined
      : parsed.data.ref;
  } catch {
    return undefined;
  }
};

/** A verification code in a message: a 4 to 8 digit number, or a 6 to 8 character code, near the word "code". */
export const codeIn = (text: string): string | undefined => {
  const near = text
    .split('\n')
    .filter((line) => /code|verif|one-time|otp|passcode/i.test(line));
  const candidates = [...near, text];
  for (const block of candidates) {
    const digits = /\b(\d{4,8})\b/.exec(block);
    if (digits?.[1] !== undefined) return digits[1];
  }
  const mixed = near
    .map((line) => /\b([A-Z0-9]{6,8})\b/.exec(line)?.[1])
    .find((code) => code !== undefined && /\d/.test(code));
  return mixed;
};

/** The confirmation or sign-in link in a message: the first one that says so, else the first link. */
export const linkIn = (text: string): string | undefined => {
  const links = text.match(/https?:\/\/[^\s<>()"']+/g) ?? [];
  return (
    links.find((link) =>
      /confirm|verif|activat|magic|login|log-in|signin|sign-in|token|invite/i.test(
        link
      )
    ) ?? links[0]
  );
};

const fromMatches = (from: string, query: MailQuery): boolean =>
  query.from === undefined ||
  from.toLowerCase().includes(query.from.toLowerCase());

const atOrAfter = (at: string | undefined, since: string): boolean =>
  at !== undefined &&
  Temporal.Instant.compare(
    Temporal.Instant.from(at),
    Temporal.Instant.from(since)
  ) >= 0;

export const realKit = (ports: KitPorts): Kit => {
  const { step, mailbox, clock } = ports;

  /** The ref of the field `where` describes on the current page; the run fails when there is none. */
  const locate = async (where: string): Promise<string> => {
    const page = await step({ kind: 'snapshot' });
    const snapshot = page.snapshot ?? '';
    const answer = await ports.ask(`Find: ${where}\n\n${snapshot}`, {
      system: locateSystem,
      timeoutMs: locateTimeoutMs,
    });
    const found = locatedRef(answer, snapshot);
    if (found === undefined)
      throw stop(
        failed(`nothing on the page fits "${where}"`, evidenceOf(page))
      );
    return found;
  };

  /** The newest matching inbound mail since the query's time that `read` finds something in, looking a while. */
  const lookFor = async (
    query: MailQuery,
    read: (text: string) => string | undefined
  ): Promise<string | undefined> => {
    for (let look = 0; look < mailLooks; look += 1) {
      if (look > 0) await clock.sleep(mailEveryMs);
      const { messages } = await mailbox.list({ limit: mailListed });
      for (const message of messages) {
        if (message.direction !== 'inbound') continue;
        if (!fromMatches(message.untrusted.from, query)) continue;
        const full = await mailbox.read(message.id);
        if (!atOrAfter(full.at, query.since)) continue;
        const found = read(`${full.untrusted.subject}\n${full.untrusted.text}`);
        if (found !== undefined) return found;
      }
    }
    return undefined;
  };

  return {
    subgoal: ports.subgoal,
    open: (url) => step({ kind: 'open', url }),
    page: () => step({ kind: 'snapshot' }),
    captcha: ports.captcha,
    paste: async (secret, where) => {
      const ref = await locate(where);
      await ports.vault.copy(secret);
      return step({ kind: 'paste', target: { ref } });
    },
    enter: async (value, where) => {
      const ref = await locate(where);
      return step({ kind: 'fill', target: { ref }, text: value });
    },
    vault: { find: ports.vault.find, newLogin: ports.vault.newLogin },
    mailbox: {
      address: async () => (await mailbox.info()).address,
      code: (query) => lookFor(query, codeIn),
      link: (query) => lookFor(query, linkIn),
    },
    chat: {
      ask: async (question) => {
        throw stop(needsOwner(question));
      },
    },
    verify: async (claim, proof, output) => {
      const page = await step({ kind: 'snapshot' });
      const missing = unproven(proof, page);
      if (missing.length > 0)
        throw stop(
          failed(`not ${claim}: ${missing.join('; ')}`, evidenceOf(page))
        );
      return output;
    },
    now: () => clock.now().toString(),
  };
};
