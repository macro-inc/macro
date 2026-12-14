/**
 * The real step kit: each step through the agent's own areas. Browser steps
 * go through the browser's guarded `step`; a paste copies from the vault to
 * the clipboard and pastes it, so the value stays in the agent's process;
 * mail is read from the agent's own mailbox. Nothing here reads the clock,
 * a page or the network on its own: the ports do.
 */
import type { Clock } from '@macro-inc/muppet/utilities/time';
import { z } from 'zod';
import { isNothingPasted, type Step, type Stepped } from '../browser/browse.ts';
import type { FillSecret } from '../browser/context.ts';
import type { Mailbox } from '../mailbox/macro.ts';
import type { Ask } from '../people/appraise.ts';
import type { Kit, MailQuery, Secret, Subgoal, SubgoalResult } from './kit.ts';
import locateSystem from './locate.md' with { type: 'text' };
import { failed, needsOwner, stop } from './outcome.ts';
import { evidenceOf, unproven } from './proof.ts';
import { lineOf, refPattern } from './subgoal.ts';

export type KitPorts = {
  /** One guarded browser step. */
  readonly step: (action: Step) => Promise<Stepped>;
  /** Direct in-process vault injection into a browser field; falls back to vault.copy + paste when absent in test fakes. */
  readonly fillSecret?: (input: FillSecret) => Promise<Stepped>;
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
  /** The teammate itself, built in the area's context. */
  readonly self: Kit['self'];
  /** The teammate's own profile facts (name, and any Profile entries from identity.md). */
  readonly profile?: () => Promise<Readonly<Record<string, string>>>;
};

/** How many times to look for mail that should come, and how far apart. */
export const mailLooks = 12;
export const mailEveryMs = 10_000;
/** Messages listed per page, and the most pages looked through each time. */
const mailListed = 20;
const mostMailPages = 5;
/** How long finding a field may take. */
const locateTimeoutMs = 30_000;

const Located = z.union([
  z.object({ ref: z.string().regex(refPattern) }),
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

/** Lines that name a code: where a code is looked for first. */
const codeLine = /code|verif|one-time|otp|passcode/i;
const digitsCode = /\b(\d{4,8})\b/;
const mixedCode = /\b([A-Z0-9]{6,8})\b/;

/** A code on one line: a 4 to 8 digit number, or a 6 to 8 character code with a digit in it. */
const codeOn = (line: string): string | undefined => {
  const digits = digitsCode.exec(line)?.[1];
  if (digits !== undefined) return digits;
  const mixed = mixedCode.exec(line)?.[1];
  return mixed !== undefined && /\d/.test(mixed) ? mixed : undefined;
};

/**
 * A verification code in a message: on a line that names a code first,
 * in either form, and only then a 4 to 8 digit number anywhere (a footer's
 * year must not win over a labelled code).
 */
export const codeIn = (text: string): string | undefined => {
  const labelled = text
    .split('\n')
    .filter((line) => codeLine.test(line))
    .map(codeOn)
    .find((code) => code !== undefined);
  return labelled ?? digitsCode.exec(text)?.[1];
};

/** Words in a link that make it a confirmation or sign-in link. */
const confirmation =
  /confirm|verif|activat|magic|login|log-in|signin|sign-in|token|invite/i;

/**
 * The confirmation or sign-in link in a message, without the sentence's
 * closing punctuation; none when no link says it is one (a footer's link
 * is never taken for it).
 */
export const linkIn = (text: string): string | undefined =>
  (text.match(/https?:\/\/[^\s<>()"']+/g) ?? [])
    .map((link) => link.replace(/[.,;:!?]+$/, ''))
    .find((link) => confirmation.test(link));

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

  /** The ref of the field `where` describes on the current page, with its line; the run fails when there is none. */
  const locate = async (
    where: string
  ): Promise<{
    readonly ref: string;
    readonly line: string;
    readonly url: string;
  }> => {
    const page = await step({ kind: 'snapshot' });
    const snapshot = page.snapshot ?? '';
    const answer = await ports.ask(`Find: ${where}\n\n${snapshot}`, {
      system: locateSystem,
      timeoutMs: locateTimeoutMs,
    });
    const found = locatedRef(answer, snapshot);
    const line = found === undefined ? undefined : lineOf(snapshot, found);
    if (found === undefined || line === undefined)
      throw stop(
        failed(`nothing on the page fits "${where}"`, evidenceOf(page))
      );
    return { ref: found, line, url: page.url };
  };

  /**
   * The ref, once the page is checked to be the one it was found on: a
   * secret is never pasted into whatever a ref means after the page moved.
   */
  const still = async (
    found: Awaited<ReturnType<typeof locate>>
  ): Promise<string> => {
    const page = await step({ kind: 'snapshot' });
    if (
      page.url !== found.url ||
      lineOf(page.snapshot ?? '', found.ref) !== found.line
    )
      throw stop(
        failed(
          'the page changed before the field could be filled',
          evidenceOf(page)
        )
      );
    return found.ref;
  };

  /**
   * The newest matching inbound mail since the query's time that `read`
   * finds something in, looking a while. Each look pages back, newest first,
   * until it reaches mail older than the query's time.
   */
  const lookFor = async (
    query: MailQuery,
    read: (text: string) => string | undefined
  ): Promise<string | undefined> => {
    for (let look = 0; look < mailLooks; look += 1) {
      if (look > 0) await clock.sleep(mailEveryMs);
      let cursor: string | undefined;
      for (let page = 0; page < mostMailPages; page += 1) {
        const listed = await mailbox.list({
          limit: mailListed,
          ...(cursor === undefined ? {} : { cursor }),
        });
        let older = false;
        for (const message of listed.messages) {
          if (message.direction !== 'inbound') continue;
          if (!fromMatches(message.untrusted.from, query)) continue;
          const full = await mailbox.read(message.id);
          if (!atOrAfter(full.at, query.since)) {
            older = true;
            break;
          }
          const found = read(
            `${full.untrusted.subject}\n${full.untrusted.text}`
          );
          if (found !== undefined) return found;
        }
        if (older || listed.nextCursor === undefined) break;
        cursor = listed.nextCursor;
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
      const found = await locate(where);
      if (ports.fillSecret !== undefined) {
        const ref = await still(found);
        return ports.fillSecret(
          'code' in secret
            ? { target: { ref }, item: secret.item, code: true }
            : { target: { ref }, item: secret.item, field: secret.field }
        );
      }
      // Fallback for test fakes without fillSecret: clipboard copy + paste.
      // A clipboard emptied between the copy and the paste (its time ran
      // out) pastes nothing, which the paste refuses: copy once more.
      for (let copies = 1; ; copies += 1) {
        await ports.vault.copy(secret);
        const ref = await still(found);
        try {
          return await step({ kind: 'paste', target: { ref } });
        } catch (error) {
          if (copies >= 2 || !isNothingPasted(error)) throw error;
        }
      }
    },
    enter: async (value, where) => {
      const ref = (await locate(where)).ref;
      return step({ kind: 'fill', target: { ref }, text: value });
    },
    vault: { usable: ports.vault.usable, newLogin: ports.vault.newLogin },
    mailbox: {
      address: async () => (await mailbox.info()).address,
      expect: ({ fromDomain, until }) => mailbox.expect(fromDomain, until),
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
    self: ports.self,
    profile: ports.profile ?? (async () => ({})),
    now: () => clock.now().toString(),
  };
};
