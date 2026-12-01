/**
 * The listener's decisions: is a Macro message for the agent? Pure; the
 * handler supplies the history and the relevance screen.
 */
import { z } from 'zod';
import type { Entry, Incoming } from './entry.ts';

export type Probabilities = Readonly<Record<string, number>>;

/**
 * The relevance screen: yes/no questions asked of a cheap model, and the bar
 * a yes must clear. Each question is one reason a message can be for the
 * agent: a message is for it when any of them clears the bar.
 */
export const Screen = z.object({
  threshold: z.number().min(0).max(1),
  questions: z.record(z.string(), z.string()),
});
export type Screen = Readonly<z.infer<typeof Screen>>;

/** Some mentions arrive with nothing recorded and only the tag in the text. */
export const textMentions = (text: string, ids: readonly string[]): boolean =>
  [...text.matchAll(/<m-user-mention>[^<]*"userId":"([^"]+)"/g)].some(
    ([, id]) => id !== undefined && ids.includes(id)
  );

/** Does any of the screen's questions clear its bar? A key the screen doesn't ask about counts for nothing. */
export const isRelevant = (p: Probabilities, screen: Screen): boolean =>
  Object.keys(screen.questions).some(
    (question) => (p[question] ?? 0) >= screen.threshold
  );

/** Has the agent posted in this thread (its root, or a reply in it)? */
export const inThread = (
  history: readonly Entry[],
  me: string,
  thread: string | null | undefined
): boolean =>
  thread !== null &&
  thread !== undefined &&
  thread !== '' &&
  history.some(
    (entry) =>
      entry.sender_id === me &&
      (entry.thread === thread || entry.root === thread || entry.id === thread)
  );

/** Why a message is never judged: the agent's own post, a bot's, or one with no sender. */
export type IgnoredBecause = 'own' | 'bot' | 'agent' | 'no_sender';

/**
 * How a judged message was decided: `dm` or `mention` (addressed, no screen
 * asked); `screen` (the screen judged it); `screen_failed` (the screen
 * failed, so a reply in a thread the agent is in counts as for it and
 * anything else doesn't). Set by `judge` itself, never read back from the
 * screen's question keys, which the agent may name anything.
 */
export type JudgedBy = 'dm' | 'mention' | 'screen' | 'screen_failed';

export type Verdict =
  | { readonly kind: 'ignored'; readonly because: IgnoredBecause }
  | {
      readonly kind: 'irrelevant';
      readonly p: Probabilities;
      readonly by: JudgedBy;
    }
  | {
      readonly kind: 'relevant';
      readonly mentioned: boolean;
      readonly p: Probabilities;
      readonly by: JudgedBy;
    };

/**
 * The most probabilities a `chat.screen` span records, and the shape of a
 * question key it records: the agent edits its screen, so its questions must
 * not grow the span's attribute set without bound.
 */
const screenQuestions = 8;
const screenQuestion = /^[a-z0-9_]{1,32}$/;

/** Why the verdict is what it is: why it was ignored, or how it was judged. */
export type VerdictReason = IgnoredBecause | JudgedBy;

export const verdictReason = (verdict: Verdict): VerdictReason =>
  verdict.kind === 'ignored' ? verdict.because : verdict.by;

/**
 * What a `chat.screen` span records of a verdict: its kind, its
 * reason ({@link verdictReason}), and each
 * probability by the screen's question key (`addressed` for a DM or a
 * mention, `fallback` when the screen failed), at most
 * {@link screenQuestions} well-formed ones. Never the message.
 */
export const screenAttributes = (
  verdict: Verdict
): Readonly<Record<string, string | number | boolean>> => ({
  'chat.screen.verdict': verdict.kind,
  'chat.screen.reason': verdictReason(verdict),
  ...(verdict.kind === 'relevant'
    ? { 'chat.screen.mentioned': verdict.mentioned }
    : {}),
  ...(verdict.kind === 'ignored'
    ? {}
    : Object.fromEntries(
        Object.entries(verdict.p)
          .filter(([question]) => screenQuestion.test(question))
          .slice(0, screenQuestions)
          .map(([question, p]) => [`chat.screen.p.${question}`, p])
      )),
});

/** What a DM or a mention is logged with: nobody asked the screen. */
const addressed: Probabilities = { addressed: 1 };

/**
 * Decides whether a message is for the agent. Never its own posts or a
 * bot's. A DM always is, and so is an @mention; another agent account's
 * post is for it only then. The screen only judges the rest. When the screen fails it is asked again with less history, and
 * failing that, a reply in a thread the agent is in is for it, so the
 * message isn't lost.
 */
export const judge = async (
  { channel, entry, mentions }: Incoming,
  {
    me,
    name,
    history,
    screen,
    decide,
    failed,
    isAgent,
  }: {
    /** The agent's Macro id. */
    readonly me: string;
    /** The name the agent answers to, so the screen can tell when it is addressed. */
    readonly name: string;
    /** The conversation's recent messages, before this one. */
    readonly history: readonly Entry[];
    /** The screen, read only for a message that isn't a DM or a mention: one that can't be read counts as a failed screen. */
    readonly screen: () => Promise<Screen>;
    readonly decide: (
      input: unknown,
      questions: Screen['questions']
    ) => Promise<Probabilities>;
    /** Told when the screen fails, for the log. */
    readonly failed: (error: unknown) => Promise<void>;
    /** Whether Macro says this sender is an agent account; asked only for a message that isn't a DM or a mention. */
    readonly isAgent: (senderId: string) => Promise<boolean>;
  }
): Promise<Verdict> => {
  const sender = entry.sender_id;
  if (sender === '') return { kind: 'ignored', because: 'no_sender' };
  if (sender === me) return { kind: 'ignored', because: 'own' };
  if (sender.startsWith('bot|')) return { kind: 'ignored', because: 'bot' };

  const mentioned = mentions.includes(me) || textMentions(entry.text, [me]);
  if (mentioned || entry.dm)
    return {
      kind: 'relevant',
      mentioned,
      p: addressed,
      by: mentioned ? 'mention' : 'dm',
    };
  // Another agent's post is only for the agent when it is addressed to it:
  // the screen never turns an agent's chatter into work.
  if (await isAgent(sender)) return { kind: 'ignored', because: 'agent' };
  const screenFailed = (): Verdict => {
    const fallback = { fallback: 1 };
    return inThread(history, me, entry.thread ?? entry.root)
      ? { kind: 'relevant', mentioned, p: fallback, by: 'screen_failed' }
      : { kind: 'irrelevant', p: fallback, by: 'screen_failed' };
  };
  const loaded = await screen().catch(async (error: unknown) => {
    await failed(error);
    return undefined;
  });
  if (loaded === undefined) return screenFailed();
  const ask = (recent: readonly Entry[]) =>
    decide(
      {
        assistant: { name, id: me },
        channel,
        recent_messages: recent,
        new_message: entry,
      },
      loaded.questions
    );
  const p = await ask(history).catch(async (error: unknown) => {
    await failed(error);
    return ask(history.slice(-2)).catch(() => undefined);
  });
  if (p === undefined) return screenFailed();
  return isRelevant(p, loaded)
    ? { kind: 'relevant', mentioned, p, by: 'screen' }
    : { kind: 'irrelevant', p, by: 'screen' };
};
