import type { Effects } from '../../context/effects.ts';
import type { Log } from '../../context/log.ts';
import { type Body, type Chat, type Posted, textOf } from './macro.ts';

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

/** Why `text` reads as the agent's internals (an SDK call, a tool's name, a raw error), by category; none for plain prose. */
export const internalWordingIn = (
  text: string,
  /** The agent's own function names, from its capability catalog. */
  toolNames: Iterable<string>
): readonly string[] => {
  const found = internalWording
    .filter(({ pattern }) => pattern.test(text))
    .map(({ reason }) => reason);
  return !found.includes('tool-name') && namesTool(text, toolNames)
    ? [...found, 'tool-name']
    : found;
};

/** Observe internal wording without making delivery depend on the warning. */
export const observeOutgoing = (
  chat: Outgoing,
  log: Pick<Log, 'event'>,
  /** The agent's own function names, from its capability catalog. */
  toolNames: () => Iterable<string>
): Outgoing => {
  const warn = async (body: Body) => {
    const reasons = internalWordingIn(textOf(body), toolNames());
    if (reasons.length === 0) return;
    // Keep only categories: messages can contain private information. This
    // is advisory because a heuristic must not suppress someone's reply.
    await log
      .event('chat', { kind: 'internal-wording', reasons })
      .catch(() => undefined);
  };
  return {
    send: async (channelId, text, pictures, audio) => {
      await warn(text);
      return chat.send(channelId, text, pictures, audio);
    },
    reply: async (channelId, root, text, pictures) => {
      await warn(text);
      return chat.reply(channelId, root, text, pictures);
    },
    dm: async (userId, text, pictures) => {
      await warn(text);
      return chat.dm(userId, text, pictures);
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
 * Every send recorded in the session of the run that made it: started before
 * it goes out, committed with the message it made. A run resumed after a
 * crash is told from these what its cut-off sends came to.
 */
export const recordOutgoing = (chat: Outgoing, effects: Effects): Outgoing => {
  const recorded = (
    effect: string,
    target: string,
    send: () => Promise<Posted>
  ) =>
    effects.run({
      effect,
      target,
      act: async () => {
        const made = await send();
        return { made, ref: refOf(made) };
      },
      again: postedOf,
    });
  return {
    send: (channelId, text, pictures, audio) =>
      recorded('chat.send', channelId, () =>
        chat.send(channelId, text, pictures, audio)
      ),
    reply: (channelId, root, text, pictures) =>
      recorded('chat.reply', `${channelId}/${root}`, () =>
        chat.reply(channelId, root, text, pictures)
      ),
    dm: (userId, text, pictures) =>
      recorded('chat.dm', userId, () => chat.dm(userId, text, pictures)),
  };
};
