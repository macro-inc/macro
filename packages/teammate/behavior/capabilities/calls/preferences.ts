/**
 * How the agent behaves on calls, as it chose or was asked: its repository's
 * `config/calls.json`, which it changes with `callPreferences`. A missing
 * file is every default; a file that isn't preferences is said in the call's
 * log and read as the defaults, so a bad edit never keeps the agent off a
 * call.
 */
import { z } from 'zod';

/** In the agent's repository, beside `config/voice.json`. */
export const preferencesFile = 'config/calls.json';

export const CallPreferences = z.object({
  /** Says "Hi, it's <name>." when it joins a call it didn't place. Off: it joins and listens. */
  greetOnJoin: z.boolean().default(true),
});
export type CallPreferences = z.infer<typeof CallPreferences>;

export const defaultPreferences: CallPreferences = CallPreferences.parse({});

/** The file's preferences, or why it isn't any. */
export const parsePreferences = (
  text: string | undefined
):
  | { readonly ok: true; readonly preferences: CallPreferences }
  | { readonly ok: false; readonly why: string } => {
  if (text === undefined) return { ok: true, preferences: defaultPreferences };
  try {
    const parsed = CallPreferences.safeParse(JSON.parse(text));
    return parsed.success
      ? { ok: true, preferences: parsed.data }
      : { ok: false, why: parsed.error.message };
  } catch (error) {
    return { ok: false, why: String(error) };
  }
};

/** The file's text for these preferences. */
export const preferencesText = (preferences: CallPreferences): string =>
  `${JSON.stringify(preferences, null, 2)}\n`;
