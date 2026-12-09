import { createHash } from 'node:crypto';
import { createReadStream } from 'node:fs';
import { readdir, readFile } from 'node:fs/promises';
import { join } from 'node:path';
import type { LocalFile, LocalFiles } from '../core/types.ts';

async function inspectFile(path: string, name: string): Promise<LocalFile> {
  const hash = createHash('sha256');
  if (/\.(?:sig|sha256|release\.json)$/.test(name)) {
    const data = await readFile(path);
    return {
      name,
      path,
      size: data.length,
      sha256: hash.update(data).digest('hex'),
      text: data.toString('utf8'),
    };
  }

  let size = 0;
  for await (const chunk of createReadStream(path)) {
    size += chunk.length;
    hash.update(chunk);
  }
  return { name, path, size, sha256: hash.digest('hex') };
}

export async function readLocalFiles(
  directory: string,
  include: (name: string) => boolean
): Promise<LocalFiles> {
  const entries = await readdir(directory, { withFileTypes: true });
  const files = new Map<string, LocalFile>();
  const names = entries
    .filter((entry) => entry.isFile() && include(entry.name))
    .map(({ name }) => name)
    .sort();
  for (const name of names)
    files.set(name, await inspectFile(join(directory, name), name));
  return files;
}

export function readText(path: string): Promise<string> {
  return readFile(path, 'utf8');
}
