import { constants } from 'node:fs';
import { open, writeFile } from 'node:fs/promises';
import { join } from 'node:path';

const { O_RDONLY, O_WRONLY, O_TRUNC, O_NOFOLLOW, O_NONBLOCK } = constants;

const replacements: readonly (readonly [string, string])[] = [
  [
    "| `calls`     | Join, place and leave Macro calls with a voice, and change that voice mid-call; post in a call's chat | nothing (speech is Macro's gateway) |",
    "| `calls`     | Join, place and leave Macro calls with a voice, and change that voice mid-call (fetched live over the agent git relay so changes take effect immediately); post in a call's chat | nothing (speech is Macro's gateway) |",
  ],
  [
    '| `browser`   | Its own browser on its screen: open, read, click, type, fill a vault secret directly (`fillSecret`), paste from the clipboard, save a token a page shows to the vault (`saveToVault`), screenshot | `chromium` on the computer, `DISPLAY` |',
    '| `browser`   | Its own browser on its screen: open, read, click, type, fill a vault secret directly (`fillSecret`), paste from the clipboard, save a token a page shows to the vault (`saveToVault`), screenshot; fast input settle and auto-accepted terms | `chromium` on the computer, `DISPLAY` |',
  ],
];

const errnoCode = (error: unknown): string | undefined =>
  typeof error === 'object' &&
  error !== null &&
  'code' in error &&
  typeof error.code === 'string'
    ? error.code
    : undefined;

/** A regular file's text; none for a missing file, a symlink or anything else that isn't one. */
const regular = async (file: string): Promise<string | undefined> => {
  try {
    await using opened = await open(file, O_RDONLY | O_NOFOLLOW | O_NONBLOCK);
    if (!(await opened.stat()).isFile()) return undefined;
    return await opened.readFile('utf8');
  } catch (error) {
    const code = errnoCode(error);
    if (code === 'ENOENT' || code === 'ELOOP' || code === 'ENOTDIR')
      return undefined;
    throw error;
  }
};

/** Updates seeded `calls` and `browser` table rows in `README.md`, leaving edited or already-updated files alone. */
export const apply = async (repo: string): Promise<boolean> => {
  const path = join(repo, 'README.md');
  const before = await regular(path);
  if (before === undefined) return false;
  let after = before;
  for (const [from, to] of replacements) after = after.replace(from, to);
  if (after === before) return false;
  await writeFile(path, after, {
    flag: O_WRONLY | O_TRUNC | O_NOFOLLOW | O_NONBLOCK,
  });
  return true;
};
