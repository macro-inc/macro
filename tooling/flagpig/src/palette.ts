// The dashboard's logic, without the DOM: what `GET /api/flags?detail=1`
// says, turned into what the page shows and the requests it sends.
// `dashboard.ts` inlines this file (transpiled) into `dashboard.html`, so it
// imports nothing and touches no browser API.

/** One flag as `GET /api/flags?detail=1` returns it. */
export type Flag = {
  enabled: boolean;
  /** `override` when the served value is an override, saved or not. */
  source: string;
  /** Its value in feature-flags.json. */
  local: boolean;
  description?: string;
  /** The override saved in the overrides file, if any. */
  saved?: boolean;
};

/** `GET /api/flags?detail=1`. */
export type State = {
  flags: Record<string, Flag>;
  /** The overrides file's path. */
  file: string;
  /** Whether the served overrides differ from the overrides file. */
  unsaved: boolean;
  /** Why the overrides file was refused on its last change, if it was. */
  error?: string;
  /** Undeclared keys flagPig is ignoring (a stale overrides file, FLAGPIG_ON/OFF), if any. */
  warning?: string;
};

export const DEFAULTS_FILE = 'feature-flags.json';

const basename = (path: string) => path.split(/[\\/]/).pop() || path;

/** The file the served values come from: the overrides file when it holds any, else feature-flags.json. */
export function loadedFrom(state: State): string {
  const anySaved = Object.values(state.flags).some((flag) => flag.saved !== undefined);
  return anySaved ? basename(state.file) : DEFAULTS_FILE;
}

/** "Save overrides" shows when the served overrides aren't in the file yet. */
export const canSave = (state: State): boolean => state.unsaved;

/** "Reset to default" shows when any flag differs from feature-flags.json. */
export const canReset = (state: State): boolean =>
  Object.values(state.flags).some((flag) => flag.source === 'override');

export const isChanged = (flag: Flag): boolean => flag.source === 'override';

export type Query = { words: string[]; filters: string[] };

export const FILTERS = ['is:on', 'is:off', 'is:changed'] as const;

/** Words to match, and `is:` filters; an unknown `is:` term is a plain word. */
export function parseQuery(text: string): Query {
  const words: string[] = [];
  const filters: string[] = [];
  for (const term of text.trim().toLowerCase().split(/\s+/).filter(Boolean)) {
    if ((FILTERS as readonly string[]).includes(term)) filters.push(term);
    else words.push(term);
  }
  return { words, filters };
}

function passes(flag: Flag, filter: string): boolean {
  if (filter === 'is:on') return flag.enabled;
  if (filter === 'is:off') return !flag.enabled;
  return isChanged(flag);
}

export type Matches = {
  /** Matching keys, best first; alphabetical with no words. */
  keys: string[];
  /** The key typed exactly, when it matches. */
  exact: string | null;
  words: string[];
};

/**
 * Flags matching `text`: each word must be in the key or the description; a
 * key match ranks above a description match, and earlier in the key higher.
 */
export function search(state: State, text: string): Matches {
  const { words, filters } = parseQuery(text);
  const keys = Object.keys(state.flags)
    .filter((key) => filters.every((filter) => passes(state.flags[key], filter)))
    .sort();
  if (!words.length) return { keys, exact: null, words };
  const score = (key: string): number => {
    const description = (state.flags[key].description ?? '').toLowerCase();
    let total = 0;
    for (const word of words) {
      const at = key.indexOf(word);
      if (at >= 0) total += 20 - Math.min(at, 19);
      else if (description.includes(word)) total += 1;
      else return -1;
    }
    return total;
  };
  const scored = keys
    .map((key) => [key, score(key)] as const)
    .filter(([, s]) => s >= 0)
    .sort((a, b) => b[1] - a[1] || (a[0] < b[0] ? -1 : 1))
    .map(([key]) => key);
  const exact = words.length === 1 && scored.includes(words[0]) ? words[0] : null;
  return { keys: exact ? [exact, ...scored.filter((key) => key !== exact)] : scored, exact, words };
}

/** Where the keyboard is: `picked` once the arrows (or a click) chose a row. */
export type Cursor = { picked: boolean; index: number };

/** The flag Enter flips: the one picked, else the exact or only match. */
export function target(matches: Matches, cursor: Cursor): string | null {
  if (cursor.picked) return matches.keys[cursor.index] ?? null;
  if (matches.exact) return matches.exact;
  return matches.keys.length === 1 ? matches.keys[0] : null;
}

/** The cursor after an arrow key: the first press picks the exact match (or the top row). */
export function move(matches: Matches, cursor: Cursor, delta: 1 | -1): Cursor {
  if (!matches.keys.length) return { picked: false, index: 0 };
  if (!cursor.picked) return { picked: true, index: matches.exact ? matches.keys.indexOf(matches.exact) : 0 };
  return { picked: true, index: Math.max(0, Math.min(matches.keys.length - 1, cursor.index + delta)) };
}

export type Request = { method: 'PUT' | 'POST'; path: string; body?: { enabled: boolean } };

const flagPath = (key: string) => `api/flags/${encodeURIComponent(key)}`;

/** Serve `key` as `enabled`: its default drops the override, anything else overrides it. */
export function setRequest(state: State, key: string, enabled: boolean): Request {
  return enabled === state.flags[key].local
    ? { method: 'POST', path: `${flagPath(key)}/reset` }
    : { method: 'PUT', path: flagPath(key), body: { enabled } };
}

/** Flip `key`. */
export const flipRequest = (state: State, key: string): Request =>
  setRequest(state, key, !state.flags[key].enabled);

/** Put `key` back the way it is in `before` (undo a flip). */
export function restoreRequest(before: State, key: string): Request {
  const flag = before.flags[key];
  return isChanged(flag)
    ? { method: 'PUT', path: flagPath(key), body: { enabled: flag.enabled } }
    : { method: 'POST', path: `${flagPath(key)}/reset` };
}

/** Undo "Reset to default": override again every flag that was changed in `before`. */
export const restoreAllRequests = (before: State): Request[] =>
  Object.keys(before.flags)
    .filter((key) => isChanged(before.flags[key]))
    .map((key) => restoreRequest(before, key));

export const SAVE: Request = { method: 'POST', path: 'api/overrides/save' };
export const RESET_ALL: Request = { method: 'POST', path: 'api/overrides/clear' };

/** The served overrides: what a save would write. */
export const overrideCount = (state: State): number => Object.values(state.flags).filter(isChanged).length;
