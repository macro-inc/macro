import {
  type Audio,
  type Chat,
  type EmailLine,
  type Line,
  type Picture,
  type Posted,
  textOf,
} from '../behavior/capabilities/chat/macro.ts';

/** A message's pictures in `said`, only when it showed some, so a plain message reads as before. */
const shows = (pictures: readonly Picture[]) =>
  pictures.length === 0 ? {} : { pictures };

/** A message's audio clips in `said`, only when it carried some, so a plain message reads as before. */
const carries = (audio: readonly Audio[]) =>
  audio.length === 0 ? {} : { audio };

export type FakeChat = Chat & {
  /** What the agent said, in order: posts, DMs, replies and reactions. */
  readonly said: Said[];
  /** Messages a channel holds, for `context` and `since`; add to them to set a scene. */
  readonly lines: Map<string, Line[]>;
};

export type Said =
  | {
      readonly kind: 'send';
      readonly channelId: string;
      readonly text: string;
      /** The pictures it showed, when it showed any. */
      readonly pictures?: readonly Picture[];
      /** The audio clips it attached, when it attached any. */
      readonly audio?: readonly Audio[];
    }
  | {
      readonly kind: 'dm';
      readonly userId: string;
      readonly text: string;
      readonly pictures?: readonly Picture[];
    }
  | {
      readonly kind: 'reply';
      readonly channelId: string;
      readonly root: string;
      readonly text: string;
      readonly pictures?: readonly Picture[];
    }
  | {
      readonly kind: 'react';
      readonly channelId: string;
      readonly messageId: string;
      readonly emoji: string;
      readonly on: boolean;
    };

/**
 * Macro's chat port, in memory: it records what the agent says (`said`), serves
 * the lines a test puts in `lines`, and answers `decide` with `decided`
 * (probability 0 for any question it doesn't name).
 */
export const fakeChat = ({
  me = 'macro|agent@example.com',
  decided = {},
  over = {},
}: {
  readonly me?: string;
  readonly decided?: Readonly<Record<string, number>>;
  readonly over?: Partial<Chat>;
} = {}): FakeChat => {
  const said: Said[] = [];
  const lines = new Map<string, Line[]>();
  let next = 0;
  const posted = (channelId: string): Posted => {
    next += 1;
    return { channelId, messageId: `message-${next}` };
  };
  const held = (channelId: string): readonly Line[] =>
    lines.get(channelId) ?? [];
  const chat: Chat = {
    me: async () => me,
    channels: async () => [...lines.keys()].map((id) => ({ id, name: id })),
    join: async () => undefined,
    leave: async () => undefined,
    send: async (channelId, text, pictures = [], audio = []) => {
      said.push({
        kind: 'send',
        channelId,
        text: textOf(text),
        ...shows(pictures),
        ...carries(audio),
      });
      return posted(channelId);
    },
    dm: async (userId, text, pictures = []) => {
      said.push({ kind: 'dm', userId, text: textOf(text), ...shows(pictures) });
      return posted(`dm:${userId}`);
    },
    dmChannel: async (userId) => `dm:${userId}`,
    reply: async (channelId, root, text, pictures = []) => {
      said.push({
        kind: 'reply',
        channelId,
        root,
        text: textOf(text),
        ...shows(pictures),
      });
      return posted(channelId);
    },
    react: async (channelId, messageId, emoji, on) => {
      said.push({ kind: 'react', channelId, messageId, emoji, on });
    },
    context: async (channelId) => held(channelId),
    since: async (channelId, since) =>
      held(channelId).filter((line) => line.at > since),
    email: async (): Promise<readonly EmailLine[]> => [],
    typing: async () => undefined,
    decide: async (_input, questions) =>
      Object.fromEntries(
        Object.keys(questions).map((key) => [key, decided[key] ?? 0])
      ),
    incoming: (async function* () {})(),
    handled: () => undefined,
    listening: async () => undefined,
    attachment: async () => {
      throw new Error("this test didn't expect an attachment to be read");
    },
    ...over,
  };
  return Object.assign(chat, { said, lines });
};
