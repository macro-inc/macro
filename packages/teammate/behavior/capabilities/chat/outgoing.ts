import type { Effects } from '../../context/effects.ts';
import type { Log } from '../../context/log.ts';
import type { Chat, Posted } from './macro.ts';

type Outgoing = Pick<Chat, 'send' | 'reply' | 'dm'>;

// Each pattern is narrow on purpose: a false warning on ordinary prose makes
// the warning meaningless. Case-sensitive where the real thing always is.
const internalWording = [
  {
    // `macro.email.inbox()`, never "Macro.", a macro.com URL or an email.
    reason: 'sdk-call',
    pattern: /(?<![@/.\w])macro\.(?!com\b)[a-z_$][\w$]*(?:\.[a-z_$][\w$]*)*/,
  },
  { reason: 'agent-command', pattern: /\bbin\/agent\b/ },
  {
    // The code-mode tools, which aren't in the agent's catalog.
    reason: 'tool-name',
    pattern:
      /\b(?:RunCapabilityScript|DescribeCapabilities|ExecuteCode|DescribeCodeTools|ReadCodeDocs)\b/,
  },
  {
    reason: 'execution-details',
    pattern:
      /\b(?:code[ -]mode|capability scripts?)\b|@macro-inc\/muppet\b|\bmuppet\//i,
  },
  {
    reason: 'raw-error',
    pattern:
      /\bHTTP\s*[45]\d\d\b|\bstatus(?: code)? [45]\d\d\b|\bat \S+ \(.*:\d+:\d+\)|^Error: /im,
  },
];

/** Whether `text` names one of the catalog's functions (camelCase, so never an everyday word). */
const namesTool = (text: string, names: Iterable<string>): boolean => {
  for (const name of names)
    if (
      /^[a-z]+[A-Z]\w*$/.test(name) &&
      new RegExp(`(?<![\\w.])${name}(?![\\w])`).test(text)
    )
      return true;
  return false;
};

/** Observe internal wording without making delivery depend on the warning. */
export const observeOutgoing = (
  chat: Outgoing,
  log: Pick<Log, 'event'>,
  /** The agent's own function names, from its capability catalog. */
  toolNames: () => Iterable<string>
): Outgoing => {
  const warn = async (text: string) => {
    const found = internalWording
      .filter(({ pattern }) => pattern.test(text))
      .map(({ reason }) => reason);
    const reasons =
      !found.includes('tool-name') && namesTool(text, toolNames())
        ? [...found, 'tool-name']
        : found;
    if (reasons.length === 0) return;
    // Keep only categories: messages can contain private information. This
    // is advisory because a heuristic must not suppress someone's reply.
    await log
      .event('chat', { kind: 'internal-wording', reasons })
      .catch(() => undefined);
  };
  return {
    send: async (channelId, text) => {
      await warn(text);
      return chat.send(channelId, text);
    },
    reply: async (channelId, root, text) => {
      await warn(text);
      return chat.reply(channelId, root, text);
    },
    dm: async (userId, text) => {
      await warn(text);
      return chat.dm(userId, text);
    },
  };
};

/** A message's reference in a session's effects: its channel and id. */
const refOf = ({ channelId, messageId }: Posted): string =>
  `${channelId}/${messageId}`;

const postedOf = (ref: string): Posted => {
  const [channelId = '', messageId = ''] = ref.split('/');
  return { channelId, messageId };
};

/**
 * Every send recorded in the session of the run that made it, so a run
 * resumed after a crash that sends the same text to the same place again
 * gets the message it already sent instead of a second one.
 */
export const recordOutgoing = (chat: Outgoing, effects: Effects): Outgoing => {
  const recorded = (
    effect: string,
    target: string,
    text: string,
    send: () => Promise<Posted>
  ) =>
    effects.run({
      effect,
      target,
      content: text,
      act: async () => {
        const made = await send();
        return { made, ref: refOf(made) };
      },
      again: postedOf,
    });
  return {
    send: (channelId, text) =>
      recorded('chat.send', channelId, text, () => chat.send(channelId, text)),
    reply: (channelId, root, text) =>
      recorded('chat.reply', `${channelId}/${root}`, text, () =>
        chat.reply(channelId, root, text)
      ),
    dm: (userId, text) =>
      recorded('chat.dm', userId, text, () => chat.dm(userId, text)),
  };
};
