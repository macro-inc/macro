import { execFileSync } from 'node:child_process';
import { fileURLToPath } from 'node:url';
import { FUSIONAUTH_THEME_IDS } from './theme-ids';

// FusionAuth's built-in theme, the source of every key a theme must define.
const DEFAULT_THEME_ID = '75a068fd-e94b-451a-9aeb-3ddb9a3b5987';

export type Theme = {
  defaultMessages: string;
  templates?: Record<string, string | null>;
};

export type JsonPatchOperation = {
  op: 'test' | 'replace' | 'add';
  path: string;
  value: string | Record<string, string | null>;
};

/** Reads `<dev|prod> [--apply]` from the command line. */
export const parseArgs = (script: string) => {
  const [stack, mode, ...extra] = process.argv.slice(2);
  if (
    (stack !== 'dev' && stack !== 'prod') ||
    (mode !== undefined && mode !== '--apply') ||
    extra.length > 0
  ) {
    throw new Error(`Usage: bun ${script} <dev|prod> [--apply]`);
  }
  return { stack, apply: mode === '--apply' } as const;
};

/** The stack's Macro theme, read with the stack's Pulumi host and API key. */
export const themeApi = (stack: 'dev' | 'prod') => {
  const config = (key: string) =>
    execFileSync(
      'pulumi',
      ['config', 'get', `fusionauth:${key}`, '--stack', `macro-inc/${stack}`],
      {
        cwd: fileURLToPath(new URL('.', import.meta.url)),
        encoding: 'utf8',
        stdio: ['ignore', 'pipe', 'pipe'],
      }
    ).trim();

  const host = config('host');
  const url = new URL(`/api/theme/${FUSIONAUTH_THEME_IDS[stack]}`, host);
  const headers = { Authorization: config('apiKey') };

  const readTheme = async (themeUrl: URL): Promise<Theme> => {
    const response = await fetch(themeUrl, { headers, redirect: 'error' });
    if (!response.ok) {
      throw new Error(`Theme read failed: HTTP ${response.status}`);
    }
    return JSON.parse(await response.text()).theme;
  };

  return {
    read: () => readTheme(url),
    readDefault: () =>
      readTheme(new URL(`/api/theme/${DEFAULT_THEME_ID}`, host)),
    patch: async (operations: JsonPatchOperation[]) => {
      const response = await fetch(url, {
        method: 'PATCH',
        redirect: 'error',
        headers: { ...headers, 'Content-Type': 'application/json-patch+json' },
        body: JSON.stringify(operations),
      });
      if (!response.ok) {
        throw new Error(
          `Theme patch failed: HTTP ${response.status}; preview again before retrying`
        );
      }
    },
  };
};

// A Java properties key ends at the first unescaped `=`, `:` or whitespace.
const messageKey = (line: string) => {
  const trimmed = line.trimStart();
  if (trimmed === '' || trimmed.startsWith('#') || trimmed.startsWith('!')) {
    return undefined;
  }
  let key = '';
  for (let index = 0; index < trimmed.length; index += 1) {
    const char = trimmed[index];
    if (char === '\\' && index + 1 < trimmed.length) {
      index += 1;
      key += trimmed[index];
    } else if (char === '=' || char === ':' || /\s/.test(char)) {
      break;
    } else {
      key += char;
    }
  }
  return key === '' ? undefined : key;
};

export const withEnd = (text: string) =>
  text.endsWith('\n') ? text : `${text}\n`;

/**
 * FusionAuth rejects any save of a theme that lacks a message key or page
 * template its version requires, which happens to a theme copied before an
 * upgrade. Returns the theme's messages with the missing keys appended, and the
 * missing templates, both unchanged from the built-in theme, which is what
 * FusionAuth already serves for them.
 */
export const fillMissing = (theme: Theme, defaultTheme: Theme) => {
  const defaults = defaultTheme.defaultMessages;
  if (/\\\r?$/m.test(defaults)) {
    throw new Error('Default theme has multi-line messages; fill keys by hand');
  }
  const present = new Set(theme.defaultMessages.split(/\r?\n/).map(messageKey));
  const missingKeys = defaults.split(/\r?\n/).filter((line) => {
    const key = messageKey(line);
    return key !== undefined && !present.has(key);
  });
  const messages =
    missingKeys.length === 0
      ? theme.defaultMessages
      : `${withEnd(theme.defaultMessages)}${missingKeys.join('\n')}\n`;
  const missingTemplates = Object.entries(defaultTheme.templates ?? {}).filter(
    (entry): entry is [string, string] =>
      !!entry[1] && !theme.templates?.[entry[0]]?.trim()
  );
  return {
    messages,
    missingKeys: missingKeys.map(messageKey),
    missingTemplates,
  };
};
