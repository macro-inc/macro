// A test fixture shaped like a real migration: renames a key, idempotently.
import { readFile, writeFile } from 'node:fs/promises';

export const apply = async (repo: string): Promise<boolean> => {
  const path = `${repo}/config/greeting.json`;
  const text = await readFile(path, 'utf8').catch(() => undefined);
  if (text === undefined) return false;
  const parsed: unknown = JSON.parse(text);
  if (typeof parsed !== 'object' || parsed === null || !('hello' in parsed))
    return false;
  const { hello, ...rest } = parsed;
  await writeFile(
    path,
    `${JSON.stringify({ ...rest, greeting: hello }, null, 2)}\n`
  );
  return true;
};
