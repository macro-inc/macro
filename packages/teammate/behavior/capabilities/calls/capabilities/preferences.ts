import {
  type CallPreferences,
  defaultPreferences,
  parsePreferences,
  preferencesText,
} from '../preferences.ts';

/**
 * How you behave on calls; with input, changes it. `greetOnJoin` (default
 * true): say "Hi, it's <name>." when you join a call you didn't place; false
 * joins silently and listens. The opening of a call you place, and the line
 * saying who you are on a call nobody asked you onto, are always said.
 * Returns the preferences now in force. Change one when your owner asks; the
 * next call you join uses it.
 */
export const callPreferences = async (
  {
    calls: { preferences },
  }: {
    readonly calls: {
      readonly preferences: {
        readonly read: () => Promise<string | undefined>;
        readonly write: (text: string) => Promise<void>;
      };
    };
  },
  input?: Partial<CallPreferences>
): Promise<CallPreferences> => {
  const read = parsePreferences(await preferences.read());
  // A file that isn't preferences is replaced, not merged into.
  const current = read.ok ? read.preferences : defaultPreferences;
  if (input === undefined || Object.keys(input).length === 0) return current;
  if (input.greetOnJoin !== undefined && typeof input.greetOnJoin !== 'boolean')
    throw new Error('greetOnJoin must be true or false');
  const next = { ...current, ...input };
  await preferences.write(preferencesText(next));
  return next;
};
