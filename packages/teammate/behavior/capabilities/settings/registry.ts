/**
 * The agent's settings: the code-driven parts of how it behaves that its
 * owner can change, as one typed registry. The behavior settings live in its
 * repository's `config/behavior.json`, read with `readBehavior` by the parts
 * named in `settingDocs`; its call `voice` lives in `config/voice.json`, which
 * Macro commits (the profile's `setVoice`). The agent reads and changes them
 * all with `mySettings` and `setMySetting`. Pure: the only IO is the read it
 * is handed.
 */
import { z } from 'zod';
import { voiceFile } from '../calls/config.ts';

/** In the agent's repository, beside `config/voice.json` and `config/persona.json`. */
export const behaviorFile = 'config/behavior.json';

/** Where `greetOnJoin` was kept before this registry (the `callPreferences` capability): read only when `behavior.json` doesn't set it. */
export const legacyCallsFile = 'config/calls.json';

/** The bounds of `typingKeyDelayMs`: from as fast as the page takes keys to a slow, visible typist. */
export const minKeyDelayMs = 0;
export const maxKeyDelayMs = 200;

export const BehaviorSettings = z.object({
  greetOnJoin: z.boolean().default(true),
  showTyping: z.boolean().default(true),
  reportUnansweredMail: z.boolean().default(true),
  typingKeyDelayMs: z
    .number()
    .int()
    .min(minKeyDelayMs)
    .max(maxKeyDelayMs)
    .default(30),
});
export type BehaviorSettings = z.infer<typeof BehaviorSettings>;

/** The settings kept in `config/behavior.json`. */
export const BehaviorSettingKey = BehaviorSettings.keyof();
export type BehaviorSettingKey = z.infer<typeof BehaviorSettingKey>;

/** The call voice: a setting, but kept in `config/voice.json` by Macro, never in `behavior.json`. */
export const voiceSettingKey = 'voice';

/** Every setting the agent can list and change. */
export const SettingKey = z.enum([
  ...BehaviorSettingKey.options,
  voiceSettingKey,
]);
export type SettingKey = z.infer<typeof SettingKey>;

/** For `P.when`: a setting kept in `config/behavior.json`. */
export const isBehaviorSettingKey = (
  key: SettingKey
): key is BehaviorSettingKey => BehaviorSettingKey.safeParse(key).success;

export const defaultSettings: BehaviorSettings = BehaviorSettings.parse({});

/** What each setting does, and which part of the agent reads it. */
export const settingDocs: Readonly<
  Record<SettingKey, { readonly description: string; readonly readBy: string }>
> = {
  greetOnJoin: {
    description:
      'Say "Hi, it\'s <name>." when you join a call you didn\'t place; off, you join and listen.',
    readBy: 'calls: joining a call',
  },
  showTyping: {
    description:
      'Show the typing indicator while you compose a chat reply; off, a reply arrives with no indicator first.',
    readBy: 'chat: the reply to a conversation',
  },
  reportUnansweredMail: {
    description:
      'DM your owner what you made of an email you neither answered nor told them about; off, such mail ends quietly (screened-out mail is always told).',
    readBy: 'mailbox: the end of a mail turn',
  },
  typingKeyDelayMs: {
    description: `Milliseconds between keys when you type into a field key by key in the browser, ${minKeyDelayMs} to ${maxKeyDelayMs}: lower types faster ("type faster"), higher slower. A code split over one box per character never goes under 40.`,
    readBy:
      'browser: typing key by key (the type step, and the fast loop on a split code)',
  },
  voice: {
    description: `The voice you speak with on calls: a \`model\` from \`listVoices\` (let someone hear a few first with \`sendVoiceSamples\`). Kept in ${voiceFile}, which Macro commits for you; your next call speaks with it.`,
    readBy: 'calls: joining a call',
  },
};

/** A setting's value: on or off, a number in its bounds, or a voice model. */
export type SettingValue = BehaviorSettings[BehaviorSettingKey] | string;

/** The settings in force, and why the file wasn't wholly used when it wasn't. */
export type BehaviorRead = {
  readonly settings: BehaviorSettings;
  /** Set when `config/behavior.json` couldn't be read or a value in it isn't valid: that value is its default. */
  readonly problem?: string;
};

/** What `readBehavior` reads with: a file's text, undefined when there is none. */
export type BehaviorFiles = {
  readonly read: (path: string) => Promise<string | undefined>;
  /** The agent's repository root. */
  readonly root: string;
};

type Parsed =
  | { readonly kind: 'none' }
  | {
      readonly kind: 'object';
      readonly value: Readonly<Record<string, unknown>>;
    }
  | { readonly kind: 'invalid'; readonly why: string };

const parseObject = async (
  read: BehaviorFiles['read'],
  path: string
): Promise<Parsed> => {
  try {
    const text = await read(path);
    if (text === undefined) return { kind: 'none' };
    const value: unknown = JSON.parse(text);
    const object = z.record(z.string(), z.unknown()).safeParse(value);
    return object.success
      ? { kind: 'object', value: object.data }
      : { kind: 'invalid', why: 'it is not a JSON object' };
  } catch (error) {
    return { kind: 'invalid', why: String(error) };
  }
};

/**
 * The settings in force: `config/behavior.json` with defaults filled in, and
 * `greetOnJoin` from the legacy `config/calls.json` when `behavior.json`
 * doesn't set it. Never throws: a file that can't be read or parsed, or a
 * value that isn't valid, is its default plus a `problem`, so a bad edit
 * never keeps the agent off a call or out of a chat.
 */
export const readBehavior = async ({
  read,
  root,
}: BehaviorFiles): Promise<BehaviorRead> => {
  const own = await parseObject(read, `${root}/${behaviorFile}`);
  const given = own.kind === 'object' ? own.value : {};
  const problems =
    own.kind === 'invalid' ? [`${behaviorFile}: ${own.why}`] : [];

  // Nothing the agent set with `callPreferences` is lost.
  const legacy =
    given.greetOnJoin === undefined
      ? await parseObject(read, `${root}/${legacyCallsFile}`)
      : undefined;
  const legacyGreet =
    legacy?.kind === 'object' && typeof legacy.value.greetOnJoin === 'boolean'
      ? { greetOnJoin: legacy.value.greetOnJoin }
      : {};
  const raw = { ...legacyGreet, ...given };

  const parsed = BehaviorSettings.safeParse(raw);
  if (parsed.success)
    return problems.length === 0
      ? { settings: parsed.data }
      : { settings: parsed.data, problem: problems.join('; ') };

  // Only the values that aren't valid fall back to their defaults.
  const invalid = new Set(parsed.error.issues.map(({ path }) => path[0]));
  const kept = BehaviorSettings.safeParse(
    Object.fromEntries(Object.entries(raw).filter(([key]) => !invalid.has(key)))
  );
  return {
    settings: kept.success ? kept.data : defaultSettings,
    problem: [
      ...problems,
      `${behaviorFile}: ${[...invalid].map(String).join(', ')} not valid, used the default`,
    ].join('; '),
  };
};

/** The file's text for these settings. */
export const behaviorText = (settings: BehaviorSettings): string =>
  `${JSON.stringify(settings, null, 2)}\n`;
