import { constants } from 'node:fs';
import { open, writeFile } from 'node:fs/promises';
import { join } from 'node:path';

export const apply = async (repo: string): Promise<boolean> => {
  const path = join(repo, 'agent.json');
  const { O_RDONLY, O_WRONLY, O_NOFOLLOW, O_NONBLOCK, O_TRUNC } = constants;
  await using file = await open(path, O_RDONLY | O_NOFOLLOW | O_NONBLOCK);
  if (!(await file.stat()).isFile())
    throw new Error('agent.json must be a regular file');

  const settings: unknown = JSON.parse(await file.readFile('utf8'));
  if (
    typeof settings !== 'object' ||
    settings === null ||
    Array.isArray(settings)
  )
    throw new Error('agent.json must contain a JSON object');

  if (!('model' in settings) && !('thinking' in settings)) return false;
  Reflect.deleteProperty(settings, 'model');
  Reflect.deleteProperty(settings, 'thinking');
  await writeFile(path, `${JSON.stringify(settings, null, 2)}\n`, {
    flag: O_WRONLY | O_TRUNC | O_NOFOLLOW | O_NONBLOCK,
  });
  return true;
};
